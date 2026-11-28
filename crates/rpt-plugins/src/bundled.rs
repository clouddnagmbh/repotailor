// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The plugins that ship with RepoTailor: `sap`, `structure` and `lockfile`, built from `plugins/` by
//! `scripts/build-plugins.mjs` and checked in (`plugins/dist`), so building the app needs no
//! wasm32 toolchain. They are on by default; the user can switch them off but not remove them.

/// The modules, in the order they load. `sap` comes first: its patterns are the more specific
/// ones (`*.view.xml` before the `*.xml` of `structure`), and the first differ of a file is the
/// default the app offers.
pub fn modules() -> Vec<Vec<u8>> {
    vec![
        include_bytes!("../../../plugins/dist/sap.wasm").to_vec(),
        include_bytes!("../../../plugins/dist/structure.wasm").to_vec(),
        include_bytes!("../../../plugins/dist/lockfile.wasm").to_vec(),
    ]
}
