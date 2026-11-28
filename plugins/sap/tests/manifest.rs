// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The manifest names exactly the four differs of wave 4, strand G (docs/wellen/welle-4.md,
//! decision 12), and asks for no permission (plugin API v1).

use rpt_plugin_sdk::Manifest;

#[test]
fn manifest_has_the_four_sap_differs_and_no_permissions() {
    let manifest: Manifest =
        serde_json::from_str(include_str!("../manifest.json")).expect("manifest.json parses");
    assert_eq!(manifest.id, "sap");
    assert_eq!(manifest.api, 1);
    let ids: Vec<&str> = manifest
        .contributes
        .differ
        .iter()
        .map(|d| d.id.as_str())
        .collect();
    assert_eq!(ids, repotailor_plugin_sap::DIFFERS);
    assert!(manifest.contributes.merger.is_empty());
    assert!(manifest.permissions.network.is_empty());
    for d in &manifest.contributes.differ {
        assert!(!d.patterns.is_empty(), "{}", d.id);
    }
}
