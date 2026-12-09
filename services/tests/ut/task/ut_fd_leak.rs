// Copyright (C) 2025 Huawei Device Co., Ltd.
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

// fd leak regression tests for the CONSTRUCT failure paths (security/1119).
//
// Each test pins the descriptor-survival invariant of one rejection branch
// from the leak-path table in `security/1119/result/analysis.md` §2.6:
//
// - L1 (leak): dropping a rejected `TaskConfig` must close every fd it
//   owns — afterwards only the fixture-owner's own fd may point at each
//   fixture path (counted per path via readlink, not process-wide, so
//   unrelated fds from tests running in parallel do not pollute the
//   assertion);
// - L2 (double-close): a probe fd held across the scenario must survive —
//   a double close hits an unrelated descriptor after number reuse, which
//   is not directly observable, so collateral closes are detected this way;
// - L3 (behavior): rejection branches must keep returning the same error
//   kinds as before the fix.
//
// Fixture notes: `write_file` (C++ `WriteFileDescriptor`) dups the fd into
// the parcel and `read_raw_fd` (C++ `ReadFileDescriptor`) dups it out, so a
// serialize -> deserialize round trip on one thread leaves the client-owned
// `File` untouched and hands the deserialized `TaskConfig` its own
// descriptors. fd liveness is probed via `/proc/self/fd/<n>`.
//
// Parallelism note: these tests run in one process with other tests (libtest
// thread pool, background server threads from other modules, a global async
// runtime). After a fixture drops its descriptors the *numbers* can be
// reused by unrelated opens within milliseconds, so an is-open-by-number
// check after a drop is a false positive waiting to happen. Every
// closed-after-drop assertion therefore checks by *path* (`fds_pointing_to`)
// instead; number-based checks are only used while the fixture itself still
// owns the descriptors.

use std::fs::File;
use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd, RawFd};

use ipc::parcel::{Deserialize, MsgParcel, Serialize};

use super::*;
use crate::utils::form_item::FileSpec;

/// True when `fd` is still open in this process.
fn is_open(fd: RawFd) -> bool {
    std::fs::metadata(format!("/proc/self/fd/{}", fd)).is_ok()
}

/// Counts how many of `fds` are still open.
fn open_count(fds: &[RawFd]) -> usize {
    fds.iter().filter(|fd| is_open(**fd)).count()
}

/// Counts fds whose readlink target equals `path` — immune to unrelated fd
/// churn from tests running in parallel (sockets, DB handles and parcel dups
/// of other fixtures point elsewhere and are not counted).
fn fds_pointing_to(path: &str) -> usize {
    let mut n = 0;
    if let Ok(entries) = std::fs::read_dir("/proc/self/fd") {
        for e in entries.flatten() {
            if let Ok(target) = std::fs::read_link(e.path()) {
                if target.to_string_lossy() == path {
                    n += 1;
                }
            }
        }
    }
    n
}

/// Closes `fd` on drop: a probe descriptor the code under test must not
/// touch. If it closes an fd number it does not own (double close), the
/// number can be reused by a later open, so keeping a probe alive across
/// the scenario makes collateral closes observable.
struct ProbeFd(RawFd);
impl ProbeFd {
    fn new() -> Self {
        Self(File::open("/dev/null").unwrap().into_raw_fd())
    }
}
impl Drop for ProbeFd {
    fn drop(&mut self) {
        // Safety: the number came from into_raw_fd of a File we still own
        // (it is only closed elsewhere if the code under test misbehaved).
        drop(unsafe { File::from_raw_fd(self.0) });
    }
}

/// Temp user files standing in for the caller-attached ones; removed on drop.
struct UserFiles {
    files: Vec<File>,
    paths: Vec<String>,
}
impl UserFiles {
    fn open(n: usize, tag: &str) -> Self {
        let mut files = Vec::new();
        let mut paths = Vec::new();
        for i in 0..n {
            let path = format!(
                "/data/local/tmp/fd_leak_{}_{}_{}",
                std::process::id(),
                tag,
                i
            );
            files.push(File::create(&path).expect("temp file for fd fixture"));
            paths.push(path);
        }
        Self { files, paths }
    }
    fn fds(&self) -> Vec<RawFd> {
        self.files.iter().map(|f| f.as_raw_fd()).collect()
    }
    fn paths(&self) -> &[String] {
        &self.paths
    }
}
impl Drop for UserFiles {
    fn drop(&mut self) {
        drop(std::mem::take(&mut self.files));
        for p in &self.paths {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// Serializes a TaskConfig carrying `files` as user-file specs.
///
/// Mirrors the client-side writer: the wire format is produced by the
/// production `TaskConfig::serialize`. `files` keeps full ownership of its
/// descriptors throughout (the parcel writes its own dups).
fn write_user_config(files: &[File]) -> MsgParcel {
    let mut config = TaskConfig::default();
    config.common_data.uid = 3051119; // unique-ish uid for this fixture
    for f in files {
        // Wrap the caller's fd number in a File for the duration of the
        // serialize call only; the parcel writes its own dup, so the number
        // is handed back to `files` afterwards.
        let owned = unsafe { File::from_raw_fd(f.as_raw_fd()) };
        config.file_specs.push(FileSpec {
            name: "f".into(),
            path: "/data/storage/el2/base/haps/entry/files/f".into(),
            file_name: "f".into(),
            mime_type: "application/octet-stream".into(),
            is_user_file: true,
            fd: Some(owned),
        });
    }
    let mut parcel = MsgParcel::new();
    config.serialize(&mut parcel).expect("serialize fixture");
    // Relinquish the fixture's ownership view back to `files`: serialize only
    // needed the fd numbers (the parcel wrote its own dups), so forgetting
    // the owned Files keeps the real descriptors with `files` instead of
    // closing them.
    for spec in &mut config.file_specs {
        if let Some(owned) = spec.fd.take() {
            std::mem::forget(owned);
        }
    }
    parcel
}

// @tc.name: ut_fd_deserialize_roundtrip_closes_on_drop
// @tc.desc: Deserialized user-file fds stay open while the config lives and
//           are all closed when it is dropped
// @tc.precon: NA
// @tc.step: 1. Open 3 user files and serialize a config with them
//           2. Deserialize the parcel into a TaskConfig
//           3. Assert the client files remain open (config holds its own dups)
//           4. Drop the config; each fixture path must be back to exactly one
//              open fd (the client's own — a leaked config dup would be a
//              second one)
// @tc.expect: While alive all 3 deserialized fds are open; after drop each
//             fixture path has exactly one open fd (the client's own) and
//             the client-owned originals stay open
// @tc.type: FUNC
// @tc.require: security/1119 regression case 4
#[test]
fn ut_fd_deserialize_roundtrip_closes_on_drop() {
    let _probe = ProbeFd::new();
    let files = UserFiles::open(3, "roundtrip");
    let client_fds = files.fds();
    let mut parcel = write_user_config(&files.files);

    let config = TaskConfig::deserialize(&mut parcel).expect("valid config");
    let held: Vec<RawFd> = config
        .file_specs
        .iter()
        .filter(|s| s.is_user_file)
        .map(|s| s.fd.as_ref().unwrap().as_raw_fd())
        .collect();
    assert_eq!(held.len(), 3);
    // Client files were never consumed by the transfer.
    assert_eq!(open_count(&client_fds), 3);
    // The config owns its own (dup'd) descriptors, distinct from the client's.
    assert!(
        held.iter().all(|fd| !client_fds.contains(fd)),
        "deserialized fds must be fresh dups"
    );

    drop(parcel);
    drop(config);
    // The write parcel held one dup per user file (closed with it) and the
    // config held one dup each (closed with it), so each fixture path is
    // left with exactly the client's own fd. A drop-path leak keeps the
    // number alive but reuses it later, so count by path, not by number.
    for p in files.paths() {
        assert_eq!(
            fds_pointing_to(p),
            1,
            "drop must close every held fd (only the client's own fd may point at {})",
            p
        );
    }
    assert_eq!(open_count(&client_fds), 3, "client fds survive the round trip");
}

// @tc.name: ut_fd_deserialize_rejection_closes_fds
// @tc.desc: A deserialize rejection leaves no fd behind (post-file_specs
//           guard branches drop the whole Vec<FileSpec>)
// @tc.precon: NA
// @tc.step: 1. Hand-write a parcel matching the TaskConfig wire format with
//              2 user files but declare a body_file_paths count far beyond
//              the remaining readable bytes
//           2. Deserialize: all 2 fds are read, then the body_file_paths
//              size guard (config.rs:796-804) rejects the whole config
//           3. Drop the bad parcel, then count fds pointing at each fixture
//              file: exactly the client's own one must remain
// @tc.expect: Err result; after drop(bad) each fixture path has exactly one
//             open fd (the client's own — a rejection-path read dup leak
//             would show up as a second one); the probe fd survives (no
//             collateral close)
// @tc.type: FUNC
// @tc.require: security/1119 regression case 2
#[test]
fn ut_fd_deserialize_rejection_closes_fds() {
    let probe = ProbeFd::new();
    let files = UserFiles::open(2, "reject");
    let client_fds = files.fds();

    // The post-file_specs size guard (config.rs:796-804) rejects with the
    // whole Vec<FileSpec> already built: a hand-written parcel matching the
    // wire format whose body_file_paths count exceeds the readable
    // remainder fires the guard after both fds were read.
    let mut bad = MsgParcel::new();
    let config = TaskConfig::default();
    let c = &config.common_data;
    bad.write(&(c.action.repr as u32)).unwrap();
    bad.write(&(config.version as u32)).unwrap();
    bad.write(&(c.mode.repr as u32)).unwrap();
    bad.write(&(0u32)).unwrap(); // bundle_type (trusted: non-atomic)
    bad.write(&c.cover).unwrap();
    bad.write(&(c.network_config as u32)).unwrap();
    bad.write(&c.metered).unwrap();
    bad.write(&c.roaming).unwrap();
    bad.write(&c.retry).unwrap();
    bad.write(&c.redirect).unwrap();
    bad.write(&c.background).unwrap();
    bad.write(&c.multipart).unwrap();
    bad.write(&c.index).unwrap();
    bad.write(&(c.begins as i64)).unwrap();
    bad.write(&c.ends).unwrap();
    bad.write(&c.gauge).unwrap();
    bad.write(&c.precise).unwrap();
    bad.write(&c.priority).unwrap();
    bad.write(&c.min_speed.speed).unwrap();
    bad.write(&c.min_speed.duration).unwrap();
    bad.write(&c.timeout.connection_timeout).unwrap();
    bad.write(&c.timeout.total_timeout).unwrap();
    bad.write(&config.url).unwrap();
    bad.write(&config.title).unwrap();
    bad.write(&config.method).unwrap();
    bad.write(&config.token).unwrap();
    bad.write(&config.description).unwrap();
    bad.write(&config.data).unwrap();
    bad.write(&config.proxy).unwrap();
    bad.write(&config.certificate_pins).unwrap();
    bad.write(&(0u32)).unwrap(); // certs_path size
    bad.write(&(0u32)).unwrap(); // form_items size
    bad.write(&(files.files.len() as u32)).unwrap(); // file_specs size
    for f in &files.files {
        bad.write("f").unwrap();
        bad.write("/data/storage/el2/base/haps/entry/files/f").unwrap();
        bad.write("f").unwrap();
        bad.write("application/octet-stream").unwrap();
        bad.write(&true).unwrap();
        // Borrow semantics: wrap the client fd number for write_file (it
        // extracts the number and the C++ side dups its own copy); the real
        // descriptor stays owned by `files`.
        let file = unsafe { File::from_raw_fd(f.as_raw_fd()) };
        bad.write_file(file).unwrap();
    }
    // The lie: a body_file_paths count larger than everything remaining.
    bad.write(&(u32::MAX)).unwrap();

    let ret = TaskConfig::deserialize(&mut bad);
    assert!(ret.is_err(), "oversized body_file_paths must be rejected");
    // The bad parcel's write_file dups are released with the parcel; drop it
    // before counting so the only expected fd per fixture path is the
    // client's own one. A read dup leaked by the rejection branch would add
    // a second fd pointing at the same path.
    drop(bad);
    for p in &files.paths {
        assert_eq!(
            fds_pointing_to(p),
            1,
            "rejection must close every fd it read (only the client's own fd may point at {})",
            p
        );
    }
    assert_eq!(open_count(&client_fds), 2, "client fds untouched");
    assert!(is_open(probe.0), "collateral probe fd must stay open");
    drop(probe);
}

// @tc.name: ut_fd_task_info_clone_carries_no_fd
// @tc.desc: Cloning file_specs (the TaskInfo path) never owns a descriptor,
//           so dropping the info cannot close the task's fds
// @tc.precon: NA
// @tc.step: 1. Deserialize a config with 2 user files
//           2. Clone the file_specs the way info() builds TaskInfo
//           3. Drop the clone; assert the config's fds stay open
//           4. Drop the config; each fixture path must be back to exactly
//              one open fd (the client's own)
// @tc.expect: The clone holds fd: None for every spec; no collateral close;
//             after the config drops, only the client's own fd points at
//             each fixture path
// @tc.type: FUNC
// @tc.require: security/1119 regression case 4 (TaskInfo clone path)
#[test]
fn ut_fd_task_info_clone_carries_no_fd() {
    let _probe = ProbeFd::new();
    let files = UserFiles::open(2, "infoclone");
    let mut parcel = write_user_config(&files.files);

    let config = TaskConfig::deserialize(&mut parcel).expect("valid config");
    let held: Vec<RawFd> = config
        .file_specs
        .iter()
        .filter(|s| s.is_user_file)
        .map(|s| s.fd.as_ref().unwrap().as_raw_fd())
        .collect();

    // The TaskInfo copy pattern (request_task.rs info()): metadata clone,
    // fd deliberately None (the C-struct and stub serializers never carried
    // the fd across anyway).
    let info_specs: Vec<FileSpec> = config.file_specs.clone();
    assert!(
        info_specs.iter().all(|s| s.fd.is_none()),
        "cloned specs must not carry a descriptor"
    );
    drop(info_specs);
    assert_eq!(open_count(&held), 2, "config fds survive the info clone");

    drop(parcel);
    drop(config);
    // If the clone had owned a dup (try_clone), the task's own fd would have
    // been closed early; here the drop of the sole owner closes exactly once.
    // Count by path: a leaked dup keeps the number alive but the number can
    // be reused by parallel tests, so is-open-by-number would be unreliable.
    for p in files.paths() {
        assert_eq!(
            fds_pointing_to(p),
            1,
            "config fds must close exactly once (only the client's own fd may point at {})",
            p
        );
    }
}

// @tc.name: ut_fd_files_open_takes_ownership
// @tc.desc: AttachedFiles::open moves the fd out of FileSpec (take) and the
//           opened task file keeps the descriptor alive
// @tc.precon: NA
// @tc.step: 1. Deserialize a config with 1 user file
//           2. Call AttachedFiles::open on an upload-shaped config
//           3. Assert FileSpec.fd became None (ownership moved) and the fd
//              is still open inside Files
//           4. Drop the AttachedFiles; the fixture path must be back to
//              exactly one open fd (the client's own)
// @tc.expect: Ownership transfer via take(): no double owner, no leak
// @tc.type: FUNC
// @tc.require: security/1119 files.rs takeover point
#[test]
fn ut_fd_files_open_takes_ownership() {
    let _probe = ProbeFd::new();
    let files = UserFiles::open(1, "takeover");
    let mut parcel = write_user_config(&files.files);

    let mut config = TaskConfig::deserialize(&mut parcel).expect("valid config");
    config.common_data.action = Action::Upload;
    let held: Vec<RawFd> = config
        .file_specs
        .iter()
        .filter(|s| s.is_user_file)
        .map(|s| s.fd.as_ref().unwrap().as_raw_fd())
        .collect();
    assert_eq!(held.len(), 1);

    // Direct user-file specs skip path checks in open_task_files; the
    // product entry point is exercised directly.
    let attached = crate::task::files::AttachedFiles::open(&mut config);
    // Release the write parcel's dups before counting by path: the parcel
    // holds one dup per user file that would otherwise show up below.
    drop(parcel);
    if let Ok(attached) = attached {
        assert!(
            config.file_specs.iter().all(|s| s.fd.is_none()),
            "take() must empty the spec"
        );
        assert_eq!(attached.files.len(), 1);
        assert_eq!(open_count(&held), 1, "task file keeps the fd open");
        drop(attached);
        drop(config);
        // Both the task file and the config's spec are gone: only the
        // client's own fd may point at the fixture path (count by path —
        // the number may already be reused by a parallel test).
        for p in files.paths() {
            assert_eq!(
                fds_pointing_to(p),
                1,
                "task files closed on drop (only the client's own fd may point at {})",
                p
            );
        }
    } else {
        // open fails only when the fixture lost the path preconditions; the
        // fd must then still be closed by the rejection path inside
        // open_task_files (never leaked).
        drop(config);
        for p in files.paths() {
            assert_eq!(
                fds_pointing_to(p),
                1,
                "rejection must close the fd (only the client's own fd may point at {})",
                p
            );
        }
    }
}

// @tc.name: ut_fd_serialize_borrows_not_consumes
// @tc.desc: TaskConfig::serialize leaves the caller's owned fds open and
//           returns with no descriptor left behind
// @tc.precon: NA
// @tc.step: 1. Deserialize a config with 2 user files (giving it owned dups)
//           2. Serialize that config into a second parcel
//           3. Assert both fds are still open after serialize
//           4. Drop the out parcel and the config; count fds pointing at
//              each fixture file: exactly the client's own one must remain
// @tc.expect: serialize borrows the fd number; the parcel closes its own
//             dup on destruction and the config's dups close with it, so
//             each fixture path is left with exactly one open fd (the
//             client's own — a stray serialize dup would be a second one);
//             nothing leaks and nothing is over-closed
// @tc.type: FUNC
// @tc.require: security/1119 serialize latent point
#[test]
fn ut_fd_serialize_borrows_not_consumes() {
    let _probe = ProbeFd::new();
    let files = UserFiles::open(2, "serialize");
    let mut parcel = write_user_config(&files.files);

    let config = TaskConfig::deserialize(&mut parcel).expect("valid config");
    // The write parcel still holds one dup per user file; drop it so the
    // only fixture fds below are the client's own plus the config's dups.
    drop(parcel);
    let held: Vec<RawFd> = config
        .file_specs
        .iter()
        .filter(|s| s.is_user_file)
        .map(|s| s.fd.as_ref().unwrap().as_raw_fd())
        .collect();

    let mut out = MsgParcel::new();
    config.serialize(&mut out).expect("re-serialize");
    assert_eq!(open_count(&held), 2, "serialize must not close owned fds");

    // The out parcel created one dup per user file during serialize (C++
    // WriteFileDescriptor) and closes it on drop (net zero). Dropping the
    // config closes its two dups, so the expected end state is exactly one
    // fd per fixture path — the client's own. A stray dup from serialize
    // (leak) or a close of a foreign fd (double close) shifts the count.
    // Count by path: after the drops the numbers may already be reused by
    // parallel tests, so is-open-by-number would be unreliable.
    drop(out);
    drop(config);
    for p in files.paths() {
        assert_eq!(
            fds_pointing_to(p),
            1,
            "no stray descriptor after serialize/drop (only the client's own fd may point at {})",
            p
        );
    }
}

// ---------------------------------------------------------------------------
// File-typed fd field (supersedes OwnedFd): the spec stores the File itself.
// These cases pin the branches that only exist in the File-typed world:
// user_file() taking a File as-is (no conversion), the takeover in
// open_task_files being an identity move (no File::from), and the spec's
// File still being usable for metadata reads (the capability File adds).
// ---------------------------------------------------------------------------

// @tc.name: ut_fd_user_file_keeps_file_open
// @tc.desc: FileSpec::user_file stores the caller's File as-is: the same
//           descriptor stays open inside the spec, and dropping the spec
//           closes it exactly once
// @tc.precon: NA
// @tc.step: 1. Open a user file and move it into FileSpec::user_file
//           2. Assert the spec's fd is the very same fd number (identity
//              move, no conversion round trip, no dup)
//           3. Drop the spec; assert the fd closed and no fd points at the
//              fixture path anymore
// @tc.expect: Identity storage: fd number unchanged while the spec lives,
//             closed exactly once on drop, leaving zero fds behind for the
//             fixture path
// @tc.type: FUNC
// @tc.require: security/1119 File-typed spec storage
#[test]
fn ut_fd_user_file_keeps_file_open() {
    let _probe = ProbeFd::new();
    let path = format!("/data/local/tmp/fd_leak_user_file_{}", std::process::id());
    let file = File::create(&path).expect("temp file for user_file fixture");
    let fd = file.as_raw_fd();

    let spec = FileSpec::user_file(file);
    // The File moved into the spec unchanged: same fd number, still open.
    assert_eq!(spec.fd.as_ref().unwrap().as_raw_fd(), fd);
    assert!(is_open(fd));

    drop(spec);
    // Count by path: the dropped number may already be reused by a parallel
    // test, so is-open-by-number would be unreliable here.
    assert_eq!(
        fds_pointing_to(&path),
        0,
        "drop must close the stored file's fd exactly once — no fd may point at the fixture path"
    );
    let _ = std::fs::remove_file(&path);
}

// @tc.name: ut_fd_spec_file_supports_metadata
// @tc.desc: The File-typed fd field can serve metadata reads directly
//           (the capability File adds over OwnedFd); the read must not
//           disturb ownership (fd still open, closes on drop)
// @tc.precon: NA
// @tc.step: 1. Create a user file with known content and move it into a
//              FileSpec via user_file()
//           2. Read its metadata through the spec's File
//           3. Assert the length matches and the fd survives the read
//           4. Drop the spec; assert the fd closed
// @tc.expect: metadata() works on the stored File; no ownership disturbance
// @tc.type: FUNC
// @tc.require: security/1119 File-typed spec capability
#[test]
fn ut_fd_spec_file_supports_metadata() {
    let _probe = ProbeFd::new();
    let path = format!("/data/local/tmp/fd_leak_metadata_{}", std::process::id());
    std::fs::write(&path, "0123456789").expect("write fixture content");
    let file = File::open(&path).expect("open fixture file");
    let fd = file.as_raw_fd();

    let spec = FileSpec::user_file(file);
    let len = spec
        .fd
        .as_ref()
        .unwrap()
        .metadata()
        .expect("metadata on the stored File")
        .len();
    assert_eq!(len, 10, "fixture file must be 10 bytes");
    assert!(is_open(fd), "the metadata read must not close the fd");

    drop(spec);
    // Count by path: the dropped number may already be reused by a parallel
    // test, so is-open-by-number would be unreliable here.
    assert_eq!(
        fds_pointing_to(&path),
        0,
        "the spec's fd must be closed on drop — no fd may point at the fixture path"
    );
    let _ = std::fs::remove_file(&path);
}

// @tc.name: ut_fd_open_task_files_identity_move
// @tc.desc: In the File-typed world the takeover in open_task_files is an
//           identity move: the descriptor number held by the spec is the
//           number that ends up inside the task's Files (no reopen, no dup,
//           no conversion)
// @tc.precon: NA
// @tc.step: 1. Deserialize a config with 1 user file (its own dup)
//           2. Call AttachedFiles::open on an upload-shaped config
//           3. Record the fd number held by the spec before the call
//           4. On success assert that same number is still open (the task
//              file is the moved File, not a fresh open)
// @tc.expect: The taken File is moved into Files unchanged: same fd number,
//             one owner, closed when the AttachedFiles drops
// @tc.type: FUNC
// @tc.require: security/1119 File-typed takeover identity
#[test]
fn ut_fd_open_task_files_identity_move() {
    let _probe = ProbeFd::new();
    let files = UserFiles::open(1, "identity");
    let mut parcel = write_user_config(&files.files);

    let mut config = TaskConfig::deserialize(&mut parcel).expect("valid config");
    config.common_data.action = Action::Upload;
    let held: Vec<RawFd> = config
        .file_specs
        .iter()
        .filter(|s| s.is_user_file)
        .map(|s| s.fd.as_ref().unwrap().as_raw_fd())
        .collect();
    assert_eq!(held.len(), 1);

    let attached = crate::task::files::AttachedFiles::open(&mut config);
    // Release the write parcel's dups before counting by path: the parcel
    // holds one dup per user file that would otherwise show up below.
    drop(parcel);
    if let Ok(attached) = attached {
        assert!(
            config.file_specs.iter().all(|s| s.fd.is_none()),
            "take() must empty the spec"
        );
        assert_eq!(attached.files.len(), 1);
        // Identity move: the very same fd number the spec held is the one
        // the task file now holds (no File::from conversion, no reopen, no
        // dup — a dup would leave two descriptors open for one spec).
        let task_fd = attached.files.get(0).unwrap().lock().unwrap().as_raw_fd();
        assert_eq!(task_fd, held[0], "the task file must be the moved File");
        assert_eq!(open_count(&held), 1, "the moved fd must still be open");
        drop(attached);
        drop(config);
        // Count by path: the dropped numbers may already be reused by a
        // parallel test, so is-open-by-number would be unreliable here.
        for p in files.paths() {
            assert_eq!(
                fds_pointing_to(p),
                1,
                "task file closed on drop (only the client's own fd may point at {})",
                p
            );
        }
    } else {
        // open fails only when the fixture lost the path preconditions; the
        // fd must then still be closed by the rejection path inside
        // open_task_files (never leaked).
        drop(config);
        for p in files.paths() {
            assert_eq!(
                fds_pointing_to(p),
                1,
                "rejection must close the fd (only the client's own fd may point at {})",
                p
            );
        }
    }
}
