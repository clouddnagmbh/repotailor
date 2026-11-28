// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Masking of everything the MCP server sends: the masker lives in `rpt_app::mask` (the operation
//! log uses it too).

pub use rpt_app::mask::{MASK, Masker};
