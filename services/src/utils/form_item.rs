// Copyright (C) 2023 Huawei Device Co., Ltd.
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

//! Form data structures for upload requests.
//!
//! Defines `FileSpec` for describing uploaded files (with optional file
//! descriptor) and `FormItem` for key-value text fields submitted alongside
//! file uploads.

use std::fs::File;

/// Specifies details about a file for upload operations.
///
/// Contains metadata about a file including its name, path, MIME type, and
/// whether it's a user-provided file with an associated file descriptor.
///
/// `fd` owns its descriptor: dropping a `FileSpec` closes it, so a rejected
/// task config never leaks the descriptors the caller attached (they were
/// duplicated into this process by the IPC layer). Code that only needs the
/// descriptor number (serialization, FFI structs) borrows it via `as_raw_fd`
/// or clones a new descriptor with `try_clone`.
#[derive(Debug)]
pub struct FileSpec {
    /// The form field name associated with this file.
    pub name: String,
    /// The full path to the file on disk.
    pub path: String,
    /// The name of the file without directory information.
    pub file_name: String,
    /// The MIME type of the file (e.g., "image/jpeg").
    pub mime_type: String,
    /// Flag indicating whether this is a user-provided file.
    pub is_user_file: bool,
    /// Owned file for the user-provided file, only valid when
    /// `is_user_file` is true.
    pub fd: Option<File>,
}

impl Clone for FileSpec {
    /// Clones the metadata; the descriptor stays with the original.
    ///
    /// Every existing `file_specs.clone()` site (e.g. building `TaskInfo`
    /// from a live task) wants a metadata view: the FFI structs and the stub
    /// serializers never carried the fd across, and a kernel-level `dup`
    /// here would create a second owner whose drop closes the fd while the
    /// task still uses it. Needing the descriptor on both sides is
    /// `File::try_clone`'s job, done explicitly at the call site.
    fn clone(&self) -> Self {
        Self {
            name: self.name.clone(),
            path: self.path.clone(),
            file_name: self.file_name.clone(),
            mime_type: self.mime_type.clone(),
            is_user_file: self.is_user_file,
            fd: None,
        }
    }
}

impl FileSpec {
    /// Creates a new file specification for a user-provided file.
    ///
    /// # Arguments
    /// * `file` - The user-provided `File` object to be uploaded.
    ///
    /// # Returns
    /// A new `FileSpec` with `is_user_file` set to `true`, taking over the
    /// provided file. Its descriptor closes when the spec (or its clones of
    /// the string fields) is dropped.
    ///
    /// # Examples
    /// ```
    /// use std::fs::File;
    ///
    /// use request_services::utils::form_item::FileSpec;
    ///
    /// // Open a file
    /// let file = File::open("example.txt").expect("Failed to open file");
    ///
    /// // Create a file specification for upload
    /// let mut file_spec = FileSpec::user_file(file);
    ///
    /// // Set additional metadata
    /// file_spec.name = "upload_file".to_string();
    /// file_spec.file_name = "example.txt".to_string();
    /// file_spec.mime_type = "text/plain".to_string();
    /// ```
    pub fn user_file(file: File) -> Self {
        // Create a file spec with empty metadata strings but set is_user_file flag
        // and take over the File object as-is (same type, no conversion)
        Self {
            name: "".to_string(),
            path: "".to_string(),
            file_name: "".to_string(),
            mime_type: "".to_string(),
            is_user_file: true,
            fd: Some(file),
        }
    }
}

/// Represents a key-value pair in a form submission.
///
/// Used for including text-based form data in requests alongside file uploads.
#[derive(Clone, Debug)]
pub(crate) struct FormItem {
    /// The name of the form field.
    pub(crate) name: String,
    /// The value associated with the form field.
    pub(crate) value: String,
}
