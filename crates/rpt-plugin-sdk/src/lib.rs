// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! RepoTailor plugin API v1 (wave 3, strand G): the types the host and the plugins share, and
//! the glue a plugin crate uses to export the ABI. The rules are in `crates/rpt-plugins/API.md`.
//!
//! A plugin is a WebAssembly module (target `wasm32-unknown-unknown`) with
//!
//! - a manifest (JSON, [`Manifest`]) in the custom section [`MANIFEST_SECTION`];
//! - the exports `memory`, `rpt_alloc`, `rpt_dealloc` and `rpt_call` (see [`export!`]);
//! - no imports: in v1 a plugin has no network, no files and no storage.
//!
//! The host sends one JSON [`Call`] per `rpt_call` and gets one JSON [`Reply`] back.

use serde::{Deserialize, Serialize};

/// The plugin API version of this SDK.
pub const API_VERSION: u32 = 1;
/// The custom section that carries a plugin's manifest (JSON).
pub const MANIFEST_SECTION: &str = "rpt-plugin";

/// What a plugin says about itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    /// `[a-z0-9][a-z0-9-]*`, at most 64 characters.
    pub id: String,
    pub name: String,
    pub version: String,
    pub api: u32,
    #[serde(default)]
    pub description: String,
    /// SPDX expression.
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub permissions: Permissions,
    #[serde(default)]
    pub contributes: Contributions,
}

/// v1 grants nothing: a plugin that asks for network hosts is refused.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Permissions {
    #[serde(default)]
    pub network: Vec<String>,
}

/// A `differ` or `merger` contribution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contribution {
    /// Unique within the plugin.
    pub id: String,
    pub title: String,
    /// Path globs (`*.json`, `**/package-lock.json`).
    pub patterns: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Contributions {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub differ: Vec<Contribution>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub merger: Vec<Contribution>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StructureChange {
    Unchanged,
    Added,
    Removed,
    Changed,
    Moved,
    /// Only whitespace or layout changed.
    Reformatted,
}

/// 1-based, inclusive line range.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineRange {
    pub start: u32,
    pub end: u32,
}

/// One node of a structure diff (a key, an element, a row, a function).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructureNode {
    pub change: StructureChange,
    /// What the user reads (`dependencies.serde`, `fn parse`, `row 12`).
    pub label: String,
    /// The node's address in the document (JSON pointer, XPath, symbol path).
    pub address: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub old: Option<LineRange>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new: Option<LineRange>,
    /// Short values before and after (leaves only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<StructureNode>,
    /// Detail the view hides until the user asks for it (a notebook's outputs). Optional on the
    /// wire (absent = `false`), so plugins built before it keep working.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
}

/// What the host asks of a plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "hook", rename_all = "snake_case")]
pub enum Call {
    /// Compare two versions of a file (`None`: the file does not exist on that side).
    Diff {
        differ: String,
        /// Repository-relative, leading `/`.
        path: String,
        old: Option<String>,
        new: Option<String>,
    },
    /// Merge one file (`None` base: added on both sides).
    Merge {
        merger: String,
        path: String,
        base: Option<String>,
        ours: String,
        theirs: String,
    },
}

/// What a plugin answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Answer {
    Diff(DiffReply),
    Merge(MergeReply),
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DiffReply {
    pub nodes: Vec<StructureNode>,
}

/// The result of a merge. `merged: None` leaves the file to the line merge.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MergeReply {
    pub merged: Option<String>,
    /// Plain words, one per conflicted part. With conflicts `merged` holds ours in each of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conflicts: Vec<String>,
    /// A hint for the user ("run `npm install` to regenerate the lock file").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

/// The envelope of every reply: `{"ok": …}` or `{"error": "…"}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reply<T> {
    #[serde(default = "none", skip_serializing_if = "Option::is_none")]
    pub ok: Option<T>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

fn none<T>() -> Option<T> {
    None
}

/// Runs `handler` on the raw call and builds the raw reply: what `rpt_call` does between the
/// buffers. A malformed call is an `error` reply, never a panic.
pub fn dispatch(input: &[u8], handler: fn(Call) -> Result<Answer, String>) -> Vec<u8> {
    let reply: Reply<Answer> = match serde_json::from_slice::<Call>(input) {
        Err(e) => Reply {
            ok: None,
            error: Some(format!("invalid call: {e}")),
        },
        Ok(call) => match handler(call) {
            Ok(a) => Reply {
                ok: Some(a),
                error: None,
            },
            Err(e) => Reply {
                ok: None,
                error: Some(e),
            },
        },
    };
    serde_json::to_vec(&reply)
        .unwrap_or_else(|_| br#"{"error":"cannot encode the reply"}"#.to_vec())
}

/// Allocates `len` bytes for the host (`rpt_alloc`).
pub fn alloc(len: usize) -> *mut u8 {
    let mut buffer = vec![0u8; len].into_boxed_slice();
    let ptr = buffer.as_mut_ptr();
    std::mem::forget(buffer);
    ptr
}

/// Frees a buffer from [`alloc`] or [`pack`] (`rpt_dealloc`).
///
/// # Safety
/// `ptr` and `len` must be exactly what [`alloc`] or [`pack`] handed out, freed once.
#[allow(unsafe_code)] // The one place that turns a pointer back into its box.
pub unsafe fn dealloc(ptr: *mut u8, len: usize) {
    // SAFETY: by the contract above the pointer came from a boxed slice of `len` bytes.
    drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)) });
}

/// Hands `bytes` to the host as `(ptr << 32) | len` (the host frees it with `rpt_dealloc`).
pub fn pack(bytes: Vec<u8>) -> i64 {
    let boxed = bytes.into_boxed_slice();
    let len = boxed.len() as u32;
    let ptr = Box::into_raw(boxed) as *mut u8 as usize as u32;
    (i64::from(ptr) << 32) | i64::from(len)
}

/// Exports the ABI of a plugin crate: the manifest section, `rpt_alloc`, `rpt_dealloc` and
/// `rpt_call`. `manifest` is the path of the manifest JSON (relative to the plugin's
/// `Cargo.toml`), `handler` a `fn(Call) -> Result<Answer, String>`.
#[macro_export]
macro_rules! export {
    (manifest = $manifest:literal, handler = $handler:path) => {
        const _: () = {
            const MANIFEST: &[u8] =
                include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/", $manifest));

            #[allow(unsafe_code)] // Required to put the manifest in its own custom section.
            #[used]
            #[cfg_attr(target_arch = "wasm32", unsafe(link_section = "rpt-plugin"))]
            static MANIFEST_BYTES: [u8; MANIFEST.len()] = {
                let mut out = [0u8; MANIFEST.len()];
                let mut i = 0;
                while i < MANIFEST.len() {
                    out[i] = MANIFEST[i];
                    i += 1;
                }
                out
            };

            #[allow(unsafe_code)] // The ABI exports must not be mangled.
            #[unsafe(no_mangle)]
            pub extern "C" fn rpt_alloc(len: i32) -> i32 {
                $crate::alloc(len as u32 as usize) as usize as i32
            }

            #[allow(unsafe_code)]
            #[unsafe(no_mangle)]
            pub extern "C" fn rpt_dealloc(ptr: i32, len: i32) {
                // SAFETY: the host passes back exactly what `rpt_alloc` and `rpt_call` gave it.
                unsafe { $crate::dealloc(ptr as u32 as usize as *mut u8, len as u32 as usize) }
            }

            #[allow(unsafe_code)]
            #[unsafe(no_mangle)]
            pub extern "C" fn rpt_call(ptr: i32, len: i32) -> i64 {
                // SAFETY: the host wrote `len` bytes at `ptr` with `rpt_alloc`.
                let input = unsafe {
                    std::slice::from_raw_parts(
                        ptr as u32 as usize as *const u8,
                        len as u32 as usize,
                    )
                };
                $crate::pack($crate::dispatch(input, $handler))
            }
        };
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calls_and_replies_are_tagged_snake_case_json() {
        let call = Call::Diff {
            differ: "json".into(),
            path: "/a.json".into(),
            old: None,
            new: Some("{}".into()),
        };
        assert_eq!(
            serde_json::to_value(&call).unwrap(),
            serde_json::json!({"hook": "diff", "differ": "json", "path": "/a.json", "old": null, "new": "{}"})
        );
        let m: Call = serde_json::from_str(
            r#"{"hook":"merge","merger":"x","path":"/p","base":null,"ours":"a","theirs":"b"}"#,
        )
        .unwrap();
        assert!(matches!(m, Call::Merge { base: None, .. }));
    }

    #[test]
    fn dispatch_wraps_answers_and_errors() {
        fn handler(call: Call) -> Result<Answer, String> {
            match call {
                Call::Diff { .. } => Ok(Answer::Diff(DiffReply::default())),
                Call::Merge { .. } => Err("no".into()),
            }
        }
        let ok = dispatch(
            br#"{"hook":"diff","differ":"d","path":"/p","old":null,"new":null}"#,
            handler,
        );
        assert_eq!(ok, br#"{"ok":{"nodes":[]}}"#);
        let err = dispatch(
            br#"{"hook":"merge","merger":"m","path":"/p","base":null,"ours":"","theirs":""}"#,
            handler,
        );
        assert_eq!(err, br#"{"error":"no"}"#);
        let bad = String::from_utf8(dispatch(b"junk", handler)).unwrap();
        assert!(bad.contains("invalid call"), "{bad}");
    }

    #[test]
    fn pack_and_free_round_trip() {
        let packed = pack(b"hello".to_vec());
        let (ptr, len) = (
            (packed >> 32) as u32 as usize as *mut u8,
            packed as u32 as usize,
        );
        assert_eq!(len, 5);
        // The pointer is a 64-bit address on the host, so this only checks the wasm32 layout.
        if usize::BITS == 32 {
            #[allow(unsafe_code)]
            unsafe {
                dealloc(ptr, len)
            }
        }
    }
}
