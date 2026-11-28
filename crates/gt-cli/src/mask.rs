// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The GitTailor Authors

//! Masking of everything the MCP server sends: the masker lives in `gt_app::mask` (the operation
//! log uses it too).

pub use gt_app::mask::{MASK, Masker};
