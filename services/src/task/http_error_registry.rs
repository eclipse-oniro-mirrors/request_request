// Copyright (C) 2026 Huawei Device Co., Ltd.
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

//! HTTP error status code registry for failed tasks.
//!
//! Records the HTTP status code when a task fails with a protocol error and
//! consumes it once when building the first failure notification, so the
//! detailed HTTP message is delivered exactly once via the `onFail` callback.
//! Also records a sanitized brief cause for tasks that fail with
//! `Reason::OthersError`, delivered through the same once-only mechanism.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use ylong_http_client::StatusCode;

/// Registry that stores HTTP status codes for tasks that failed with
/// `ProtocolError`. The code is recorded when the task fails and consumed
/// (removed) when the first failure notification is built, ensuring the
/// detailed HTTP error message is delivered exactly once via the onFail
/// callback. Subsequent queries (e.g. getTask) will see the generic
/// "Http protocol error" message, keeping error information consistent.
pub(crate) struct HttpErrorRegistry {
    codes: Mutex<HashMap<u32, u16>>,
}

impl HttpErrorRegistry {
    /// Records the HTTP status code for a task that encountered a protocol error.
    pub(crate) fn set(&self, task_id: u32, code: u16) {
        self.codes.lock().unwrap().insert(task_id, code);
    }

    /// Takes (removes) and returns the HTTP status code recorded for a task.
    /// Returns 0 if no code was recorded.
    pub(crate) fn take(&self, task_id: u32) -> u16 {
        self.codes.lock().unwrap().remove(&task_id).unwrap_or(0)
    }
}

static HTTP_ERROR_REGISTRY: LazyLock<HttpErrorRegistry> =
    LazyLock::new(|| HttpErrorRegistry {
        codes: Mutex::new(HashMap::new()),
    });

/// Records the HTTP status code for a task that encountered a protocol error.
pub(crate) fn set_http_status_code(task_id: u32, code: u16) {
    HTTP_ERROR_REGISTRY.set(task_id, code);
}

/// Takes (removes) and returns the HTTP status code recorded for a task.
/// Returns 0 if no code was recorded. The code is consumed so that only
/// the first caller (the onFail notification) gets the detailed message.
pub(crate) fn take_http_status_code(task_id: u32) -> u16 {
    HTTP_ERROR_REGISTRY.take(task_id)
}

/// Returns the canonical HTTP reason phrase for a given status code.
/// Uses `ylong_http::StatusCode` to avoid duplicating the status code table.
pub(crate) fn http_status_reason_phrase(code: u16) -> &'static str {
    StatusCode::from_u16(code)
        .ok()
        .and_then(|s| s.reason())
        .unwrap_or("Unknown")
}

/// Registry that stores a sanitized cause message for tasks that failed with
/// `Reason::OthersError`. The message is recorded when the task finally fails
/// and consumed (removed) when the first failure notification is built, so the
/// detailed cause is delivered exactly once via the onFail callback, mirroring
/// the `ProtocolError` status-code registry above.
struct OthersErrorRegistry {
    messages: Mutex<HashMap<u32, String>>,
}

impl OthersErrorRegistry {
    /// Records the sanitized cause message for a task that failed with
    /// `Reason::OthersError`.
    fn set(&self, task_id: u32, message: String) {
        self.messages.lock().unwrap().insert(task_id, message);
    }

    /// Takes (removes) and returns the cause message recorded for a task.
    /// Returns `None` if no message was recorded.
    fn take(&self, task_id: u32) -> Option<String> {
        self.messages.lock().unwrap().remove(&task_id)
    }
}

static OTHERS_ERROR_REGISTRY: LazyLock<OthersErrorRegistry> =
    LazyLock::new(|| OthersErrorRegistry {
        messages: Mutex::new(HashMap::new()),
    });

/// Maximum length of the sanitized cause message appended to the generic
/// OTHERS message, keeping the final message well within message-size limits.
const OTHERS_MESSAGE_MAX_LEN: usize = 128;

/// Whitelist of known cause phrases from `ylong_http_client` errors that map
/// to `Reason::OthersError`. Only these controlled phrases are exposed to
/// applications; unknown causes fall back to a generic phrase so internal
/// details (paths, URLs) cannot leak to third-party apps.
const KNOWN_OTHERS_CAUSES: &[(&str, &str)] = &[
    // (marker matched inside the error Display, exposed phrase)
    ("Response body incomplete", "response body incomplete"),
    ("Not eof", "response body incomplete"),
    ("Not Eof", "response body incomplete"),
    ("Get trailer failed", "response body incomplete"),
    ("Below low speed limit", "below low speed limit"),
    ("UploadOperator failed", "upload operator failed"),
];

/// Extracts a sanitized, application-safe phrase from an HTTP client error.
/// Returns `None` when the error does not match any known cause, in which case
/// the generic OTHERS message is kept unchanged.
fn sanitize_others_cause(err_display: &str) -> Option<String> {
    for (marker, phrase) in KNOWN_OTHERS_CAUSES {
        if err_display.contains(marker) {
            return Some(phrase.to_string());
        }
    }
    None
}

/// Records a sanitized cause for a task that failed with `Reason::OthersError`.
/// The raw error Display is filtered through a whitelist and truncated, then
/// stored so the first failure notification can append it to the generic
/// "Some other error occured" message. Raw details are never stored.
pub(crate) fn set_others_message(task_id: u32, err: &ylong_http_client::HttpClientError) {
    if let Some(mut message) = sanitize_others_cause(&format!("{}", err)) {
        message.truncate(OTHERS_MESSAGE_MAX_LEN);
        OTHERS_ERROR_REGISTRY.set(task_id, message);
    }
}

/// Takes (removes) and returns the sanitized cause message recorded for a
/// task that failed with `Reason::OthersError`. The message is consumed so
/// that only the first caller (the onFail notification) gets the detailed
/// message; subsequent queries (e.g. getTask) see the generic message.
pub(crate) fn take_others_message(task_id: u32) -> Option<String> {
    OTHERS_ERROR_REGISTRY.take(task_id)
}
