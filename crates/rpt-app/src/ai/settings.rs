// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The two files of the AI basics: `<config>/ai.json` (`tk_ai::AiSettings`, never a key) and the
//! `[ai]` section of `.git/repotailor/config` (off for one repository on this device). Both are
//! written atomically; a damaged or unreadable file is an error and is never overwritten.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use tk_ai::AiSettings;

use crate::AppError;

fn io(path: &Path, e: std::io::Error) -> AppError {
    AppError::Io {
        message: format!("{}: {e}", path.display()),
    }
}

/// Reads `ai.json`: missing is `None`; damaged is an error (and the file stays).
pub fn load(path: &Path) -> Result<Option<AiSettings>, AppError> {
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io(path, e)),
    };
    AiSettings::parse(&bytes).map(Some).ok_or_else(|| {
        AppError::invalid(format!(
            "{} is not readable. Move it away to set AI up again.",
            path.display()
        ))
    })
}

/// Writes `ai.json` (temporary file, then rename; the previous one stays as `.bak`); `None`
/// removes it (it stays as `.bak`).
pub fn save(path: &Path, settings: Option<&AiSettings>) -> Result<(), AppError> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| io(dir, e))?;
    }
    if path.exists() {
        let mut bak = path.as_os_str().to_owned();
        bak.push(".bak");
        fs::copy(path, PathBuf::from(bak)).map_err(|e| io(path, e))?;
    }
    let Some(settings) = settings else {
        return match fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(io(path, e)),
            _ => Ok(()),
        };
    };
    let json =
        serde_json::to_string_pretty(settings).map_err(|e| AppError::invalid(e.to_string()))?;
    let tmp = path.with_extension("json.tmp");
    {
        let mut f = fs::File::create(&tmp).map_err(|e| io(&tmp, e))?;
        f.write_all(json.as_bytes()).map_err(|e| io(&tmp, e))?;
        f.sync_all().map_err(|e| io(&tmp, e))?;
    }
    fs::rename(&tmp, path).map_err(|e| io(path, e))
}

fn config_path(worktree: &Path) -> Result<PathBuf, AppError> {
    Ok(crate::git::open(worktree)?
        .own_common_dir()
        .join(crate::oplog::SETTINGS_FILE))
}

fn damaged(e: impl std::fmt::Display) -> AppError {
    AppError::invalid(format!("cannot read .git/repotailor/config: {e}"))
}

fn parse(text: &str) -> Result<gix::config::File, AppError> {
    gix::config::File::from_bytes_no_includes(
        text.as_bytes(),
        gix::config::file::Metadata::from(gix::config::Source::Local),
        Default::default(),
    )
    .map_err(damaged)
}

/// `[ai] off = true` in `.git/repotailor/config`.
pub fn device_off(worktree: &Path) -> Result<bool, AppError> {
    let path = config_path(worktree)?;
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(io(&path, e)),
    };
    parse(&text)?
        .boolean(super::DEVICE_OFF_KEY)
        .map_err(damaged)
        .map(|b| b.unwrap_or(false))
}

/// The lines of `text` without the `[ai]` section.
fn without_ai(text: &str) -> Vec<String> {
    let (mut inside, mut rest) = (false, Vec::new());
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            let name = t
                .trim_start_matches('[')
                .split(']')
                .next()
                .unwrap_or("")
                .trim();
            inside = name.eq_ignore_ascii_case("ai");
            if inside {
                continue;
            }
        }
        if !inside {
            rest.push(line.to_owned());
        }
    }
    rest
}

/// Turns AI off (`[ai] off = true`) or on again (the section goes) for this repository on this
/// device. The other sections stay; a file Git could not read is never overwritten.
pub fn set_device_off(worktree: &Path, off: bool) -> Result<(), AppError> {
    let path = config_path(worktree)?;
    let old = match fs::read_to_string(&path) {
        Ok(t) => {
            parse(&t)?;
            t
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(io(&path, e)),
    };
    let mut lines = without_ai(&old);
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    if off {
        lines.push("[ai]".to_owned());
        lines.push("\toff = true".to_owned());
    }
    let mut text = lines.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    if text == old {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| io(dir, e))?;
    }
    let tmp = path.with_extension("tmp");
    {
        let mut f = fs::File::create(&tmp).map_err(|e| io(&tmp, e))?;
        f.write_all(text.as_bytes()).map_err(|e| io(&tmp, e))?;
        f.sync_all().map_err(|e| io(&tmp, e))?;
    }
    fs::rename(&tmp, &path).map_err(|e| io(&path, e))
}
