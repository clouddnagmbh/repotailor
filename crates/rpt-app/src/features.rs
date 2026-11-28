// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The feature switch: "is this feature available, yes or no". The core never asks it itself; it
//! exists for add-ons that hook into the app. One gate per process; without an installed gate
//! every question is answered `false`.

use std::sync::{Arc, OnceLock};

use crate::AppError;

/// Answers whether a feature is available. Feature ids are `[a-z0-9-]{1,64}`.
pub trait FeatureGate: Send + Sync {
    fn enabled(&self, feature: &str) -> bool;
}

static GATE: OnceLock<Arc<dyn FeatureGate>> = OnceLock::new();

/// Installs the process-wide gate. Only the first call succeeds.
pub fn install_gate(gate: Arc<dyn FeatureGate>) -> Result<(), AppError> {
    GATE.set(gate).map_err(|_| AppError::Invalid {
        message: "a feature gate is already installed".into(),
    })
}

/// Whether `feature` is available: `false` without a gate and for an invalid id.
pub fn enabled(feature: &str) -> bool {
    valid_id(feature) && GATE.get().is_some_and(|g| g.enabled(feature))
}

fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
