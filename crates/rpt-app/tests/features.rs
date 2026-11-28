// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! W5-1: the feature switch. The gate is process-global, so the whole story is one test.

use std::sync::Arc;

use rpt_app::features::{FeatureGate, enabled, install_gate};

struct Only(&'static str);

impl FeatureGate for Only {
    fn enabled(&self, feature: &str) -> bool {
        feature == self.0 || feature.is_empty() || feature.contains('A') || feature.len() > 64
    }
}

#[test]
fn the_gate_answers_false_until_installed_then_with_its_own_answer() {
    assert!(!enabled("alpha"), "no gate: false");
    assert!(!enabled(""));

    install_gate(Arc::new(Only("alpha"))).unwrap();
    assert!(enabled("alpha"));
    assert!(!enabled("beta"));

    // A second gate is an error and changes nothing.
    assert!(install_gate(Arc::new(Only("beta"))).is_err());
    assert!(!enabled("beta"));
    assert!(enabled("alpha"));

    // Invalid ids are false even if the gate would say yes.
    assert!(!enabled(""));
    assert!(!enabled("Alpha"));
    assert!(!enabled("a_b"));
    assert!(!enabled("a b"));
    assert!(!enabled(&"a".repeat(65)));
    assert!(!enabled("ä"));
}
