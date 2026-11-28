// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Wave 4, strand D: team rules from `.repotailor.yml` (`rpt_app::team::TeamRulesService`).
//! Interface stubs: every command answers `unsupported` ("wave 4, strand D") from `rpt-app` until
//! the strand fills the bodies; names, argument names and types stay.

use rpt_app::AppError;
use rpt_app::oplog::OperationResult;
use rpt_app::team::{RuleViolation, Team, TeamRules, TeamRulesService as _, TeamRulesState};
use tauri::State;

use crate::tabs::Tabs;

#[tauri::command]
pub fn team_rules(tabs: State<'_, Tabs>) -> Result<TeamRulesState, AppError> {
    Team.rules(&tabs.active_path()?)
}

#[tauri::command]
pub fn team_check_commit(
    message: String,
    branch: Option<String>,
    tabs: State<'_, Tabs>,
) -> Result<Vec<RuleViolation>, AppError> {
    Team.check_commit(&tabs.active_path()?, &message, branch.as_deref())
}

#[tauri::command]
pub fn team_trust_hooks(hash: String, tabs: State<'_, Tabs>) -> Result<TeamRulesState, AppError> {
    Team.trust_hooks(&tabs.active_path()?, &hash)
}

#[tauri::command]
pub fn team_init(rules: TeamRules, tabs: State<'_, Tabs>) -> Result<OperationResult, AppError> {
    Team.init(&tabs.active_path()?, &rules)
}
