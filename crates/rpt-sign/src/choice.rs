// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Whether a commit is signed, and with what: the profile first, then the Git configuration.

use std::path::Path;

use rpt_app::profiles::ProfileLookup;
use rpt_app::signing::SigningFormat;
use tk_git_types::GitError;

/// How the next commit is signed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Choice {
    pub format: SigningFormat,
    /// Profile: SSH fingerprint or GPG key id; configuration: `user.signingkey` as written.
    /// `None`: GPG signs as the committer, SSH has no key (an error when signing).
    pub key: Option<String>,
}

/// Git's booleans (`true`, `yes`, `on`, `1`; a key without value is true).
pub(crate) fn truthy(value: Option<String>) -> bool {
    matches!(
        value
            .as_deref()
            .map(|v| v.trim().to_ascii_lowercase())
            .as_deref(),
        Some("true" | "yes" | "on" | "1" | "")
    )
}

/// The format `gpg.format` names (default OpenPGP).
pub(crate) fn config_format(
    config: &dyn Fn(&str) -> Option<String>,
) -> Result<SigningFormat, GitError> {
    match config("gpg.format").map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        None | Some("" | "openpgp") => Ok(SigningFormat::Gpg),
        Some("ssh") => Ok(SigningFormat::Ssh),
        Some("x509") => Err(GitError::Unsupported(
            "This repository asks for X.509 signatures (gpg.format = x509), which RepoTailor does not \
             make. Sign with SSH or GPG instead."
                .into(),
        )),
        Some(other) => Err(GitError::failed(format!(
            "Unknown signature format in gpg.format: {other} (expected openpgp, ssh or x509)."
        ))),
    }
}

/// The profile's signing when it has one (signing every commit, or when `commit.gpgsign` says
/// so), else what the Git configuration says. `None`: the commit stays unsigned.
pub(crate) fn choose(
    profiles: Option<&dyn ProfileLookup>,
    workdir: &Path,
    config: &dyn Fn(&str) -> Option<String>,
) -> Result<Option<Choice>, GitError> {
    let gpgsign = truthy(config("commit.gpgsign"));
    if let Some(lookup) = profiles {
        let resolved = lookup
            .resolve(workdir)
            .map_err(|e| GitError::failed(format!("Cannot tell which profile signs: {e}")))?;
        if let Some(signing) = resolved.profile.and_then(|p| p.signing) {
            if !(signing.sign_commits || gpgsign) {
                return Ok(None);
            }
            let key = signing.key.trim();
            return Ok(Some(Choice {
                format: signing.format,
                key: (!key.is_empty()).then(|| key.to_owned()),
            }));
        }
    }
    if !gpgsign {
        return Ok(None);
    }
    let format = config_format(config)?;
    let key = config("user.signingkey")
        .map(|k| k.trim().to_owned())
        .filter(|k| !k.is_empty());
    Ok(Some(Choice { format, key }))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn cfg(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        move |k: &str| map.get(k).cloned()
    }

    #[test]
    fn the_configuration_decides_without_a_profile() {
        let dir = Path::new("/w");
        assert_eq!(choose(None, dir, &cfg(&[])).unwrap(), None);
        assert_eq!(
            choose(
                None,
                dir,
                &cfg(&[("commit.gpgsign", "false"), ("gpg.format", "ssh")])
            )
            .unwrap(),
            None
        );
        assert_eq!(
            choose(
                None,
                dir,
                &cfg(&[
                    ("commit.gpgsign", "yes"),
                    ("gpg.format", "ssh"),
                    ("user.signingkey", "~/.ssh/id")
                ])
            )
            .unwrap(),
            Some(Choice {
                format: SigningFormat::Ssh,
                key: Some("~/.ssh/id".into())
            })
        );
        assert_eq!(
            choose(None, dir, &cfg(&[("commit.gpgsign", "true")])).unwrap(),
            Some(Choice {
                format: SigningFormat::Gpg,
                key: None
            })
        );
        let err = choose(
            None,
            dir,
            &cfg(&[("commit.gpgsign", "true"), ("gpg.format", "x509")]),
        )
        .unwrap_err();
        assert!(matches!(err, GitError::Unsupported(_)), "{err}");
    }
}
