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

use super::*;
use crate::task::http_error_registry::{
    set_http_status_code, set_others_message, take_http_status_code, take_others_message,
};
use crate::task::reason::Reason;
use crate::utils::form_item::FileSpec;

// @tc.name: ut_enum_state
// @tc.desc: Test the repr values of State enum
// @tc.precon: NA
// @tc.step: 1. Check the repr value of each State enum variant
// @tc.expect: Each State variant has the correct repr value
// @tc.type: FUNC
// @tc.require: issues#ICN16H
#[test]
fn ut_enum_state() {
    assert_eq!(State::Initialized.repr, 0);
    assert_eq!(State::Waiting.repr, 16);
    assert_eq!(State::Running.repr, 32);
    assert_eq!(State::Retrying.repr, 33);
    assert_eq!(State::Paused.repr, 48);
    assert_eq!(State::Stopped.repr, 49);
    assert_eq!(State::Completed.repr, 64);
    assert_eq!(State::Failed.repr, 65);
    assert_eq!(State::Removed.repr, 80);
    assert_eq!(State::Any.repr, 97);
}

// @tc.name: ut_build_each_file_status_protocol_error_with_http_code
// @tc.desc: Test build_each_file_status enriches message with HTTP code for ProtocolError
// @tc.precon: NA
// @tc.step: 1. Create TaskInfo with ProtocolError reason
//           2. Set http_status_code via global map
//           3. Call build_each_file_status
// @tc.expect: message contains "Http protocol error: 404 Not Found"
// @tc.type: FUNC
// @tc.require: issue#ICOHJ2
// @tc.level: Level 1
#[test]
fn ut_build_each_file_status_protocol_error_with_http_code() {
    let mut info = TaskInfo::new();
    info.common_data.task_id = 888001;
    info.common_data.reason = 17; // Reason::ProtocolError
    info.progress.common_data.index = 0;
    info.file_specs = vec![FileSpec {
        name: "f".to_string(),
        path: "/tmp/f".to_string(),
        file_name: "f".to_string(),
        mime_type: "text/plain".to_string(),
        is_user_file: false,
        fd: None,
    }];
    set_http_status_code(888001, 404);
    let result = info.build_each_file_status();
    assert_eq!(result[0].message, "Http protocol error: 404 Not Found");
}

// @tc.name: ut_build_each_file_status_protocol_error_without_http_code
// @tc.desc: Test build_each_file_status with ProtocolError but no HTTP code recorded
// @tc.precon: NA
// @tc.step: 1. Create TaskInfo with ProtocolError reason
//           2. Do NOT set http_status_code
//           3. Call build_each_file_status
// @tc.expect: message is the default "Http protocol error"
// @tc.type: FUNC
// @tc.require: issue#ICOHJ2
// @tc.level: Level 1
#[test]
fn ut_build_each_file_status_protocol_error_without_http_code() {
    let mut info = TaskInfo::new();
    info.common_data.task_id = 888002;
    info.common_data.reason = 17; // Reason::ProtocolError
    info.progress.common_data.index = 0;
    info.file_specs = vec![FileSpec {
        name: "f".to_string(),
        path: "/tmp/f".to_string(),
        file_name: "f".to_string(),
        mime_type: "text/plain".to_string(),
        is_user_file: false,
        fd: None,
    }];
    // Ensure no leftover code from other tests
    take_http_status_code(888002);
    let result = info.build_each_file_status();
    assert_eq!(result[0].message, "Http protocol error");
}

// @tc.name: ut_build_each_file_status_non_protocol_error
// @tc.desc: Test build_each_file_status does not modify message for non-ProtocolError reasons
// @tc.precon: NA
// @tc.step: 1. Create TaskInfo with IoError reason
//           2. Call build_each_file_status
// @tc.expect: message is the default IoError message
// @tc.type: FUNC
// @tc.require: issue#ICOHJ2
// @tc.level: Level 1
#[test]
fn ut_build_each_file_status_non_protocol_error() {
    let mut info = TaskInfo::new();
    info.common_data.task_id = 888003;
    info.common_data.reason = 18; // Reason::IoError
    info.progress.common_data.index = 0;
    info.file_specs = vec![FileSpec {
        name: "f".to_string(),
        path: "/tmp/f".to_string(),
        file_name: "f".to_string(),
        mime_type: "text/plain".to_string(),
        is_user_file: false,
        fd: None,
    }];
    let result = info.build_each_file_status();
    assert_eq!(result[0].message, Reason::IoError.to_str());
}

// @tc.name: ut_build_each_file_status_others_error_with_cause
// @tc.desc: Test build_each_file_status enriches message with recorded cause for OthersError
// @tc.precon: NA
// @tc.step: 1. Create TaskInfo with OthersError reason
//           2. Record a sanitized cause via the others message registry
//           3. Call build_each_file_status
// @tc.expect: message is "Some other error occured: response body incomplete"
// @tc.type: FUNC
// @tc.require: issues#1205
// @tc.level: Level 1
#[test]
fn ut_build_each_file_status_others_error_with_cause() {
    let mut info = TaskInfo::new();
    info.common_data.task_id = 888004;
    info.common_data.reason = 20; // Reason::OthersError
    info.progress.common_data.index = 0;
    info.file_specs = vec![FileSpec {
        name: "f".to_string(),
        path: "/tmp/f".to_string(),
        file_name: "f".to_string(),
        mime_type: "text/plain".to_string(),
        is_user_file: false,
        fd: None,
    }];
    set_others_message(
        888004,
        &ylong_http_client::HttpClientError::other("Response body incomplete"),
    );
    let result = info.build_each_file_status();
    assert_eq!(result[0].message, "Some other error occured: response body incomplete");
}

// @tc.name: ut_build_each_file_status_others_error_without_cause
// @tc.desc: Test build_each_file_status with OthersError but no cause recorded falls back to generic message
// @tc.precon: NA
// @tc.step: 1. Create TaskInfo with OthersError reason
//           2. Do NOT record any cause
//           3. Call build_each_file_status
// @tc.expect: message is the default "Some other error occured"
// @tc.type: FUNC
// @tc.require: issues#1205
// @tc.level: Level 1
#[test]
fn ut_build_each_file_status_others_error_without_cause() {
    let mut info = TaskInfo::new();
    info.common_data.task_id = 888005;
    info.common_data.reason = 20; // Reason::OthersError
    info.progress.common_data.index = 0;
    info.file_specs = vec![FileSpec {
        name: "f".to_string(),
        path: "/tmp/f".to_string(),
        file_name: "f".to_string(),
        mime_type: "text/plain".to_string(),
        is_user_file: false,
        fd: None,
    }];
    // Ensure no leftover message from other tests
    take_others_message(888005);
    let result = info.build_each_file_status();
    assert_eq!(result[0].message, "Some other error occured");
}

// @tc.name: ut_build_each_file_status_others_error_once_only
// @tc.desc: Test the recorded cause is consumed exactly once; the second call falls back to generic message
// @tc.precon: NA
// @tc.step: 1. Create TaskInfo with OthersError reason and record a cause
//           2. Call build_each_file_status twice
// @tc.expect: first call returns enriched message, second call returns generic message
// @tc.type: FUNC
// @tc.require: issues#1205
// @tc.level: Level 1
#[test]
fn ut_build_each_file_status_others_error_once_only() {
    let mut info = TaskInfo::new();
    info.common_data.task_id = 888006;
    info.common_data.reason = 20; // Reason::OthersError
    info.progress.common_data.index = 0;
    info.file_specs = vec![FileSpec {
        name: "f".to_string(),
        path: "/tmp/f".to_string(),
        file_name: "f".to_string(),
        mime_type: "text/plain".to_string(),
        is_user_file: false,
        fd: None,
    }];
    set_others_message(
        888006,
        &ylong_http_client::HttpClientError::other("UploadOperator failed"),
    );
    let first = info.build_each_file_status();
    assert_eq!(first[0].message, "Some other error occured: upload operator failed");
    let second = info.build_each_file_status();
    assert_eq!(second[0].message, "Some other error occured");
}

// @tc.name: ut_set_others_message_unknown_cause_not_stored
// @tc.desc: Test set_others_message stores nothing when the error matches no known cause, preventing detail leaks
// @tc.precon: NA
// @tc.step: 1. Build an error whose Display matches no whitelist marker
//           2. Call set_others_message, then take_others_message
// @tc.expect: take returns None so the generic message is kept
// @tc.type: FUNC
// @tc.require: issues#1205
// @tc.level: Level 1
#[test]
fn ut_set_others_message_unknown_cause_not_stored() {
    let err =
        ylong_http_client::HttpClientError::other("secret internal path /data/xxx");
    set_others_message(888007, &err);
    assert!(take_others_message(888007).is_none());
}

// @tc.name: ut_build_each_file_status_others_error_keeps_default_reason_untouched
// @tc.desc: Test OTHERS enrichment only applies to OthersError entries, leaving Reason::Default entries untouched
// @tc.precon: NA
// @tc.step: 1. Create TaskInfo with OthersError reason, index 1, two file specs
//           2. Record a cause and call build_each_file_status
// @tc.expect: entry with Reason::Default keeps empty message, entry with OthersError is enriched
// @tc.type: FUNC
// @tc.require: issues#1205
// @tc.level: Level 1
#[test]
fn ut_build_each_file_status_others_error_keeps_default_reason_untouched() {
    let mut info = TaskInfo::new();
    info.common_data.task_id = 888008;
    info.common_data.reason = 20; // Reason::OthersError
    info.progress.common_data.index = 1;
    let file_spec = FileSpec {
        name: "f".to_string(),
        path: "/tmp/f".to_string(),
        file_name: "f".to_string(),
        mime_type: "text/plain".to_string(),
        is_user_file: false,
        fd: None,
    };
    info.file_specs = vec![file_spec.clone(), file_spec];
    set_others_message(
        888008,
        &ylong_http_client::HttpClientError::other("Response body incomplete"),
    );
    let result = info.build_each_file_status();
    assert_eq!(result[0].reason, Reason::Default);
    assert_eq!(result[0].message, Reason::Default.to_str());
    assert_eq!(result[1].reason, Reason::OthersError);
    assert_eq!(result[1].message, "Some other error occured: response body incomplete");
}
