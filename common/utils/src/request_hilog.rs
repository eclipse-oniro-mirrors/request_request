// Copyright (C) 2024 Huawei Device Co., Ltd.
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

//! HarmonyOS logging macros for request operations.
//!
//! This module provides convenient logging macros that wrap the `hilog_rust` crate,
//! offering a simplified interface for logging at different severity levels
//! (debug, info, and error) with consistent formatting and label usage.
//!
//! # NUL-safety
//!
//! `hilog_rust` hands the formatted message to the C logging layer as a C string,
//! so a formatted message containing an embedded NUL byte (`0x00`) triggers a
//! `NulError` panic inside `hilog_rust`. In `panic=abort` builds this terminates
//! the whole `download_server` process (`SIGABRT`), which is remotely reachable
//! with a single crafted IPC request carrying a NUL in a caller-controlled string
//! (see `IPC_DDOS`). Every argument is therefore passed through [`sanitize_log_arg`]
//! before it reaches `hilog_rust`, guaranteeing the formatted output can never
//! contain a raw NUL byte.

use core::fmt;

/// Wraps a value so its log output is guaranteed NUL-free.
///
/// Implements both `Display` and `Debug` by forwarding to the inner value and
/// escaping every NUL byte (`0x00`) as the two-character sequence `\0`, so the
/// formatted output can be handed to `hilog_rust`'s C-string conversion safely.
/// Only the traits the surrounding format string requires are instantiated, so
/// existing `{}` / `{:?}` call sites keep their exact output semantics.
pub struct Sanitized<T>(
    /// The wrapped value whose log output is sanitized.
    pub T,
);

impl<T: fmt::Display> fmt::Display for Sanitized<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.to_string().replace('\0', "\\0"))
    }
}

impl<T: fmt::Debug> fmt::Debug for Sanitized<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&format!("{:?}", self.0).replace('\0', "\\0"))
    }
}

// Numeric format traits: forwarded to the inner value with the original
// formatter (so flags such as `{:#04x}` are preserved). NUL bytes cannot
// appear in these representations, so no escaping is needed.
macro_rules! forward_fmt_trait {
    ($trait:ident, $fn:ident) => {
        impl<T: fmt::$trait> fmt::$trait for Sanitized<T> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::$trait::$fn(&self.0, f)
            }
        }
    };
}

forward_fmt_trait!(LowerHex, fmt);
forward_fmt_trait!(UpperHex, fmt);
forward_fmt_trait!(Octal, fmt);
forward_fmt_trait!(Binary, fmt);
forward_fmt_trait!(LowerExp, fmt);
forward_fmt_trait!(UpperExp, fmt);

/// Wraps a log argument by reference so the formatted output cannot contain a
/// NUL byte.
///
/// Borrows the argument like `format_args!` does, so a non-`Copy` value remains
/// usable after the log call. Used by the [`crate::debug`], [`crate::info`] and
/// [`crate::error`] macros.
#[inline]
pub fn sanitize_log_arg<T: ?Sized>(v: &T) -> Sanitized<&T> {
    Sanitized(v)
}

/// Logs a debug-level message using HarmonyOS logging.
///
/// Uses the crate's configured `LOG_LABEL` for consistent log identification.
/// Supports formatted strings with the same syntax as standard formatting macros.
/// All arguments are logged as public information.
///
/// # Examples
///
/// ```rust
/// use request_utils::debug;
///
/// let value = 42;
/// debug!("Debug message with value: {}", value);
///
/// // With trailing comma
/// debug!("Multiple values: {}, {}", 1, 2,);
/// ```
#[macro_export]
macro_rules! debug {
    ($fmt: literal $(, $args:expr)* $(,)?) => {{
        use std::ffi::{CString, c_char};
        use hilog_rust::{debug, hilog};
        use crate::LOG_LABEL;
        use $crate::request_hilog::sanitize_log_arg;

        // Log debug message with public visibility
        hilog_rust::debug!(LOG_LABEL, $fmt $(, @public(sanitize_log_arg(&$args)))*);
    }}
}

/// Logs an info-level message using HarmonyOS logging.
///
/// Uses the crate's configured `LOG_LABEL` for consistent log identification.
/// Supports formatted strings with the same syntax as standard formatting macros.
/// All arguments are logged as public information.
///
/// # Examples
///
/// ```rust
/// use request_utils::info;
///
/// let operation = "initialize";
/// info!("Operation completed: {}", operation);
///
/// // With trailing comma
/// info!("Status: {}, ID: {}", "active", "123",);
/// ```
#[macro_export]
macro_rules! info {
    ($fmt: literal $(, $args:expr)* $(,)?) => {{
        use std::ffi::{CString, c_char};
        use hilog_rust::{info, hilog};
        use crate::LOG_LABEL;
        use $crate::request_hilog::sanitize_log_arg;

        // Log info message with public visibility
        hilog_rust::info!(LOG_LABEL, $fmt $(, @public(sanitize_log_arg(&$args)))*);
    }}
}

/// Logs an error-level message using HarmonyOS logging.
///
/// Uses the crate's configured `LOG_LABEL` for consistent log identification.
/// Supports formatted strings with the same syntax as standard formatting macros.
/// All arguments are logged as public information.
///
/// # Examples
///
/// ```rust
/// use request_utils::error;
///
/// let error_code = 404;
/// error!("Request failed with error code: {}", error_code);
///
/// // With trailing comma
/// error!("Critical failure: {}, Details: {}", "connection lost", "timeout",);
/// ```
#[macro_export]
macro_rules! error {
    ($fmt: literal $(, $args:expr)* $(,)?) => {{
        use std::ffi::{CString, c_char};
        use hilog_rust::{error, hilog};
        use crate::LOG_LABEL;
        use $crate::request_hilog::sanitize_log_arg;

        // Log error message with public visibility
        hilog_rust::error!(LOG_LABEL, $fmt $(, @public(sanitize_log_arg(&$args)))*);
    }}
}

#[cfg(test)]
mod tests {
    use super::{sanitize_log_arg, Sanitized};

    #[test]
    fn sanitize_log_arg_strips_embedded_nul() {
        let s = sanitize_log_arg("a\0b");
        assert_eq!(s.to_string(), "a\\0b");
        assert!(!s.to_string().contains('\0'));
    }

    #[test]
    fn sanitize_log_arg_keeps_normal_strings_unchanged() {
        assert_eq!(sanitize_log_arg("task 123").to_string(), "task 123");
        assert_eq!(sanitize_log_arg(&42).to_string(), "42");
    }

    #[test]
    fn sanitize_log_arg_debug_output_is_nul_free() {
        let v = Sanitized("a\0b".to_string());
        assert!(!format!("{:?}", v).contains('\0'));
        // Debug output keeps the escaped representation of the original value.
        assert_eq!(format!("{:?}", v), "\"a\\0b\"");
    }

    #[test]
    fn sanitize_log_arg_leading_nul_is_also_stripped() {
        // The exact IPC_DDOS trigger: a task_id starting with a NUL byte.
        let s = sanitize_log_arg("\0");
        assert_eq!(s.to_string(), "\\0");
        assert!(!s.to_string().contains('\0'));
    }

    #[test]
    fn sanitize_log_arg_borrows_so_value_stays_usable() {
        // Regression for the by-value move bug (E0382) hit by cache_core:
        // a non-Copy value must remain usable after the log call.
        let err = std::io::Error::new(std::io::ErrorKind::Other, "boom");
        let wrapped = sanitize_log_arg(&err);
        assert!(!wrapped.to_string().contains('\0'));
        // err is borrowed, not moved, so it can still be used:
        let back = format!("{}", err);
        assert!(back.contains("boom"));
    }

    #[test]
    fn sanitize_log_arg_forwards_numeric_format_traits() {
        // Regression for the `{:#04x}` (LowerHex) call site in the ANI bridge.
        let value: u8 = 0xff;
        let s = sanitize_log_arg(&value);
        assert_eq!(format!("{:#04x}", s), "0xff");
        assert_eq!(format!("{:b}", s), "11111111");
        assert_eq!(format!("{:o}", s), "377");
        assert_eq!(format!("{:X}", s), "FF");
    }
}
