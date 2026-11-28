// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! GPG through the installed `gpg` program, run as `git` runs it (no library is linked: the
//! OpenPGP libraries are copyleft):
//!
//! - signing: `gpg --status-fd=2 -bsau <key>` with the payload on stdin; the passphrase is asked
//!   by `gpg-agent` and its Pinentry, never by RepoTailor;
//! - checking: `gpg --keyid-format=long --status-fd=1 --verify <signature file> -`, its status
//!   lines read as `git` reads them (`%G?`);
//! - the secret keys for the settings page: `gpg --list-secret-keys --with-colons`.
//!
//! Which program: `gpg.openpgp.program` or `gpg.program`, else `gpg` on the path and in the usual
//! install folders (an app started from the Finder or the Start menu has a short `PATH`).

use std::ffi::OsString;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use rpt_app::signing::GpgKey;
use tk_git_types::GitError;
use tk_git_types::signing::{GitSignatureCheck, GitSignatureKind, GitSignatureState};

use crate::SignEnv;

#[cfg(windows)]
const EXE: &str = "gpg.exe";
#[cfg(not(windows))]
const EXE: &str = "gpg";

/// `PATH` and then the folders GnuPG is usually installed in.
pub fn default_search(path: Option<OsString>) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = path
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    #[cfg(windows)]
    let extra = [
        r"C:\Program Files (x86)\GnuPG\bin",
        r"C:\Program Files\GnuPG\bin",
        r"C:\Program Files\Git\usr\bin",
    ];
    #[cfg(not(windows))]
    let extra = [
        "/opt/homebrew/bin",
        "/usr/local/bin",
        "/usr/local/MacGPG2/bin",
        "/usr/bin",
    ];
    for d in extra {
        let d = PathBuf::from(d);
        if !dirs.contains(&d) {
            dirs.push(d);
        }
    }
    dirs
}

/// The program to run, `None` when there is none.
pub fn find(env: &SignEnv, config: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let configured = config("gpg.openpgp.program")
        .or_else(|| config("gpg.program"))
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty());
    let name = configured.unwrap_or_else(|| EXE.to_owned());
    let named = env.expand(&name, Path::new("/"));
    if name.contains(['/', '\\']) || name.starts_with('~') {
        return named.is_file().then_some(named);
    }
    let candidates = |dir: &Path| {
        let mut c = vec![dir.join(&name)];
        if cfg!(windows) && Path::new(&name).extension().is_none() {
            c.push(dir.join(format!("{name}.exe")));
        }
        c
    };
    env.gpg_search
        .iter()
        .flat_map(|d| candidates(d))
        .find(|p| p.is_file())
}

fn command(env: &SignEnv, program: &Path) -> Command {
    let mut cmd = Command::new(program);
    if let Some(home) = &env.gnupg_home {
        cmd.env("GNUPGHOME", home);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Runs `cmd` with `input` on stdin: exit success, stdout, stderr.
fn run(mut cmd: Command, input: &[u8]) -> std::io::Result<(bool, Vec<u8>, Vec<u8>)> {
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut stdin = child.stdin.take().expect("stdin is piped");
    let input = input.to_vec();
    // Written from a thread: gpg may answer before it has read everything.
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&input);
    });
    let out = child.wait_with_output()?;
    let _ = writer.join();
    Ok((out.status.success(), out.stdout, out.stderr))
}

/// The version `gpg --version` reports (`2.4.5`).
pub fn version(env: &SignEnv, program: &Path) -> Option<String> {
    let mut cmd = command(env, program);
    cmd.arg("--version");
    let (ok, stdout, _) = run(cmd, b"").ok()?;
    if !ok {
        return None;
    }
    let text = String::from_utf8_lossy(&stdout);
    text.lines()
        .next()?
        .split_whitespace()
        .last()
        .map(str::to_owned)
}

/// What `gpg` wrote to stderr, without its status lines (it holds no key material).
fn said(stderr: &[u8]) -> String {
    String::from_utf8_lossy(stderr)
        .lines()
        .filter(|l| !l.starts_with("[GNUPG:]"))
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// `Name <email>` of the payload's committer: the key `git` signs with when none is set.
fn committer(payload: &[u8]) -> Option<String> {
    let header_end = payload
        .windows(2)
        .position(|w| w == b"\n\n")
        .unwrap_or(payload.len());
    let header = String::from_utf8_lossy(&payload[..header_end]).into_owned();
    let line = header
        .lines()
        .find(|l| l.starts_with("committer "))?
        .to_owned();
    let ident = line.strip_prefix("committer ")?;
    let end = ident.rfind('>')?;
    Some(ident[..=end].to_owned())
}

/// Signs `payload` with `key` (`None`: the committer's key, as `git` does).
pub fn sign(
    env: &SignEnv,
    program: &Path,
    key: Option<&str>,
    payload: &[u8],
) -> Result<String, GitError> {
    let key = match key {
        Some(k) => k.to_owned(),
        None => committer(payload).ok_or_else(|| {
            GitError::failed("The commit has no committer to find a GPG key for.")
        })?,
    };
    let mut cmd = command(env, program);
    cmd.args(["--status-fd=2", "-bsau", &key]);
    let (ok, stdout, stderr) = run(cmd, payload)
        .map_err(|e| GitError::failed(format!("Cannot run {}: {e}", program.display())))?;
    let status = String::from_utf8_lossy(&stderr);
    if !ok || !status.contains("[GNUPG:] SIG_CREATED ") {
        let why = said(&stderr);
        return Err(GitError::failed(if why.is_empty() {
            format!("gpg did not sign the commit with the key {key}.")
        } else {
            format!("gpg did not sign the commit with the key {key}: {why}")
        }));
    }
    let armor = String::from_utf8(stdout)
        .map_err(|_| GitError::failed("gpg answered with a signature that is not text."))?;
    if !armor.starts_with("-----BEGIN PGP SIGNATURE-----") {
        return Err(GitError::failed("gpg answered without a signature."));
    }
    Ok(armor)
}

/// What the status lines of `gpg --verify` say, as `git log --format=%G?` reads them.
pub fn parse_status(oid: &str, status: &str) -> GitSignatureCheck {
    let mut check = GitSignatureCheck {
        oid: oid.to_owned(),
        state: GitSignatureState::Bad,
        kind: Some(GitSignatureKind::Gpg),
        signer: None,
        key: None,
    };
    let mut result: Option<char> = None;
    let mut seen = 0;
    let mut trust_ok = false;
    for line in status.lines() {
        let Some(rest) = line.strip_prefix("[GNUPG:] ") else {
            continue;
        };
        let (word, args) = rest.split_once(' ').unwrap_or((rest, ""));
        let exclusive = match word {
            "GOODSIG" => Some('G'),
            "BADSIG" => Some('B'),
            "ERRSIG" => Some('E'),
            "EXPSIG" => Some('X'),
            "EXPKEYSIG" => Some('Y'),
            "REVKEYSIG" => Some('R'),
            _ => None,
        };
        if let Some(r) = exclusive {
            seen += 1;
            result = Some(r);
            let (id, who) = args.split_once(' ').unwrap_or((args, ""));
            if check.key.is_none() && !id.is_empty() {
                check.key = Some(id.to_owned());
            }
            if r != 'E' && !who.is_empty() {
                check.signer = Some(who.to_owned());
            }
            continue;
        }
        match word {
            "VALIDSIG" => {
                // The fingerprint of the signing (sub)key; the last field is the primary key's.
                let fields: Vec<&str> = args.split_whitespace().collect();
                if let Some(fp) = fields
                    .last()
                    .filter(|_| fields.len() >= 10)
                    .or(fields.first())
                {
                    check.key = Some((*fp).to_owned());
                }
            }
            "TRUST_MARGINAL" | "TRUST_FULLY" | "TRUST_ULTIMATE" => trust_ok = true,
            "TRUST_UNDEFINED" | "TRUST_NEVER" => trust_ok = false,
            _ => {}
        }
    }
    check.state = match (result, seen) {
        // More than one signature: `git` refuses to pick one.
        (_, n) if n > 1 => GitSignatureState::UnknownKey,
        (Some('G'), _) if trust_ok => GitSignatureState::Good,
        (Some('G'), _) => GitSignatureState::Untrusted,
        (Some('B'), _) => GitSignatureState::Bad,
        (Some('E'), _) => GitSignatureState::UnknownKey,
        (Some('X' | 'Y' | 'R'), _) => GitSignatureState::Expired,
        _ => GitSignatureState::Bad,
    };
    check
}

/// Checks a GPG signature with `gpg --verify`.
pub fn verify(
    env: &SignEnv,
    program: &Path,
    oid: &str,
    payload: &[u8],
    armor: &str,
) -> Result<GitSignatureCheck, GitError> {
    let mut file = tempfile::Builder::new()
        .prefix(".rpt-sig-")
        .tempfile()
        .map_err(|e| GitError::failed(format!("Cannot check the GPG signature: {e}")))?;
    file.write_all(armor.as_bytes())
        .and_then(|()| file.flush())
        .map_err(|e| GitError::failed(format!("Cannot check the GPG signature: {e}")))?;
    let mut cmd = command(env, program);
    cmd.args(["--keyid-format=long", "--status-fd=1", "--verify"])
        .arg(file.path())
        .arg("-");
    let (_, stdout, _) = run(cmd, payload)
        .map_err(|e| GitError::failed(format!("Cannot run {}: {e}", program.display())))?;
    Ok(parse_status(oid, &String::from_utf8_lossy(&stdout)))
}

/// `\x3a`-style escapes of `--with-colons` output.
fn unescape(field: &str) -> String {
    let bytes = field.as_bytes();
    let mut raw = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\'
            && i + 4 <= bytes.len()
            && bytes[i + 1] == b'x'
            && let Some(b) = std::str::from_utf8(&bytes[i + 2..i + 4])
                .ok()
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            raw.push(b);
            i += 4;
            continue;
        }
        raw.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&raw).into_owned()
}

/// Reads `gpg --list-secret-keys --with-colons`: one key per `sec` line, its fingerprint and
/// user ids.
pub fn parse_secret_keys(text: &str) -> Vec<GpgKey> {
    let mut keys: Vec<GpgKey> = Vec::new();
    let mut in_primary = false;
    for line in text.lines() {
        let f: Vec<&str> = line.split(':').collect();
        match f.first().copied() {
            Some("sec") => {
                in_primary = true;
                let expires = f
                    .get(6)
                    .and_then(|v| v.parse::<i64>().ok())
                    .filter(|v| *v > 0);
                keys.push(GpgKey {
                    fingerprint: String::new(),
                    user_ids: Vec::new(),
                    expires,
                });
            }
            Some("ssb") => in_primary = false,
            Some("fpr") if in_primary => {
                if let (Some(k), Some(fp)) = (keys.last_mut(), f.get(9))
                    && k.fingerprint.is_empty()
                {
                    k.fingerprint = (*fp).to_owned();
                }
            }
            Some("uid") => {
                // Revoked (`r`) and expired (`e`) user ids are not offered.
                let validity = f.get(1).copied().unwrap_or("");
                if let (Some(k), Some(uid)) = (keys.last_mut(), f.get(9))
                    && !matches!(validity, "r" | "e")
                {
                    k.user_ids.push(unescape(uid));
                }
            }
            _ => {}
        }
    }
    keys.retain(|k| !k.fingerprint.is_empty());
    keys
}

/// The secret keys `gpg` holds.
pub fn secret_keys(env: &SignEnv, program: &Path) -> Result<Vec<GpgKey>, GitError> {
    let mut cmd = command(env, program);
    cmd.args(["--list-secret-keys", "--with-colons", "--fixed-list-mode"]);
    let (ok, stdout, stderr) = run(cmd, b"")
        .map_err(|e| GitError::failed(format!("Cannot run {}: {e}", program.display())))?;
    if !ok {
        return Err(GitError::failed(format!(
            "gpg could not list its keys: {}",
            said(&stderr)
        )));
    }
    Ok(parse_secret_keys(&String::from_utf8_lossy(&stdout)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_lines_as_git_reads_them() {
        let good = "[GNUPG:] NEWSIG\n[GNUPG:] GOODSIG 0123456789ABCDEF Ada <ada@example.com>\n\
                    [GNUPG:] VALIDSIG AAAA 2026-01-01 1767225600 0 4 0 22 10 01 BBBB\n[GNUPG:] TRUST_ULTIMATE 0 pgp\n";
        let c = parse_status("o", good);
        assert_eq!(c.state, GitSignatureState::Good);
        assert_eq!(c.signer.as_deref(), Some("Ada <ada@example.com>"));
        assert_eq!(c.key.as_deref(), Some("BBBB"));
        let untrusted = good.replace("TRUST_ULTIMATE", "TRUST_UNDEFINED");
        assert_eq!(
            parse_status("o", &untrusted).state,
            GitSignatureState::Untrusted
        );
        let bad = "[GNUPG:] BADSIG 0123456789ABCDEF Ada <ada@example.com>\n";
        assert_eq!(parse_status("o", bad).state, GitSignatureState::Bad);
        let unknown = "[GNUPG:] ERRSIG 0123456789ABCDEF 22 10 00 1767225600 9 -\n[GNUPG:] NO_PUBKEY 0123456789ABCDEF\n";
        let c = parse_status("o", unknown);
        assert_eq!(c.state, GitSignatureState::UnknownKey);
        assert_eq!(c.key.as_deref(), Some("0123456789ABCDEF"));
        assert_eq!(c.signer, None);
        let expired = "[GNUPG:] EXPKEYSIG 0123456789ABCDEF Ada <a@b>\n";
        assert_eq!(parse_status("o", expired).state, GitSignatureState::Expired);
        assert_eq!(parse_status("o", "").state, GitSignatureState::Bad);
    }

    #[test]
    fn secret_keys_from_colons() {
        let text = "sec:u:255:22:0123456789ABCDEF:1767225600:1798761600::u:::scESC:::+::ed25519:::0:\n\
                    fpr:::::::::AAAABBBBCCCCDDDDEEEEFFFF0123456789ABCDEF:\n\
                    grp:::::::::X:\n\
                    uid:u::::1767225600::H::Ada Lovelace \\x3cada@example.com\\x3e::::::::::0:\n\
                    uid:r::::1767225600::H::Old <old@example.com>::::::::::0:\n\
                    ssb:u:255:18:FEDCBA9876543210:1767225600::::::e:::+::cv25519::\n\
                    fpr:::::::::1111222233334444555566667777888899990000:\n";
        let keys = parse_secret_keys(text);
        assert_eq!(keys.len(), 1);
        assert_eq!(
            keys[0].fingerprint,
            "AAAABBBBCCCCDDDDEEEEFFFF0123456789ABCDEF"
        );
        assert_eq!(
            keys[0].user_ids,
            vec!["Ada Lovelace <ada@example.com>".to_owned()]
        );
        assert_eq!(keys[0].expires, Some(1_798_761_600));
    }
}
