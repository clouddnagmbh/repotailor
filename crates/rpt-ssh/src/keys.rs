// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Key files in `~/.ssh`: OpenSSH's own format (the armour `BEGIN OPENSSH PRIVATE KEY`, what
//! `ssh-keygen` writes) and the older PEM formats (`BEGIN RSA PRIVATE KEY` …), each
//! with its `.pub` file. Listing reads the public half only (the OpenSSH format keeps it
//! unencrypted; PEM keys need their `.pub`). The private half is decoded only to authenticate,
//! in memory, and never written anywhere else.

use std::path::{Path, PathBuf};

use rpt_app::AppError;
use rpt_app::ssh::{SshKey, SshKeyKind};
use russh::keys::ssh_key::LineEnding;
use russh::keys::{Algorithm, EcdsaCurve, HashAlg, PrivateKey, PublicKey};
use tk_secrets::SecretSlot;
use zeroize::Zeroizing;

/// `SHA256:…`, as `ssh-keygen -l` prints it.
pub fn fingerprint(key: &PublicKey) -> String {
    key.fingerprint(HashAlg::Sha256).to_string()
}

/// Where the passphrase of the key with this fingerprint lives: `repotailor/ssh/<fingerprint>`.
pub fn passphrase_slot(fingerprint: &str) -> SecretSlot {
    SecretSlot {
        space: "repotailor".into(),
        group: "ssh".into(),
        name: fingerprint.into(),
    }
}

/// Files in `~/.ssh` that are never keys.
fn not_a_key(name: &str) -> bool {
    name.starts_with('.')
        || name.ends_with(".pub")
        || name.starts_with("known_hosts")
        || name.starts_with("authorized_keys")
        || name == "config"
        || name == "environment"
        || name == "allowed_signers"
}

/// The largest key file read (an RSA-16384 key is about 13 KiB).
const MAX_KEY_FILE: u64 = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    OpenSsh,
    Pem,
}

/// A private key file and its public half.
#[derive(Debug, Clone)]
pub struct KeyFile {
    pub path: PathBuf,
    pub public: PublicKey,
    pub encrypted: bool,
    format: Format,
}

pub(crate) fn kind(algorithm: &Algorithm) -> Option<SshKeyKind> {
    match algorithm {
        Algorithm::Ed25519 => Some(SshKeyKind::Ed25519),
        Algorithm::Rsa { .. } => Some(SshKeyKind::Rsa),
        Algorithm::Ecdsa { .. } => Some(SshKeyKind::Ecdsa),
        _ => None,
    }
}

fn read_small(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_KEY_FILE {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

fn pub_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".pub");
    PathBuf::from(name)
}

fn read_pub(path: &Path) -> Option<PublicKey> {
    PublicKey::from_openssh(read_small(&pub_path(path))?.trim()).ok()
}

/// The first line of an OpenSSH private key file. Built from parts so that a secret scanner does
/// not take the marker for key material (it is only the armour line, nothing secret).
const OPENSSH_ARMOUR: &str = concat!("-----BEGIN OPENSSH ", "PRIVATE KEY", "-----");

impl KeyFile {
    /// The key at `path`, `None` if it is not a private key RepoTailor can use.
    pub fn read(path: &Path) -> Option<Self> {
        let text = read_small(path)?;
        let text = text.trim_start();
        if text.starts_with(OPENSSH_ARMOUR) {
            let key = PrivateKey::from_openssh(text).ok()?;
            kind(&key.algorithm())?;
            return Some(Self {
                path: path.to_path_buf(),
                public: key.public_key().clone(),
                encrypted: key.is_encrypted(),
                format: Format::OpenSsh,
            });
        }
        if !(text.starts_with("-----BEGIN ") && text.contains(" PRIVATE KEY-----")) {
            return None;
        }
        let encrypted = text.contains("ENCRYPTED");
        let public = match read_pub(path) {
            Some(p) => p,
            None if !encrypted => russh::keys::decode_secret_key(text, None)
                .ok()?
                .public_key()
                .clone(),
            None => return None,
        };
        kind(&public.algorithm())?;
        Some(Self {
            path: path.to_path_buf(),
            public,
            encrypted,
            format: Format::Pem,
        })
    }

    /// The public half only, from the `.pub` file when there is one (the private file is not
    /// read then): what the connector compares with the agent's keys.
    pub fn public_only(path: &Path) -> Option<PublicKey> {
        read_pub(path).or_else(|| Self::read(path).map(|k| k.public))
    }

    pub fn id(&self) -> String {
        fingerprint(&self.public)
    }

    pub fn name(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// The private key, decrypted with `passphrase` when it is encrypted. `Err` with `true`: the
    /// passphrase is missing or wrong.
    pub fn load(&self, passphrase: Option<&str>) -> Result<PrivateKey, bool> {
        let text = std::fs::read_to_string(&self.path).map_err(|_| false)?;
        match self.format {
            Format::OpenSsh => {
                let key = PrivateKey::from_openssh(text.trim_start()).map_err(|_| false)?;
                if !key.is_encrypted() {
                    return Ok(key);
                }
                let passphrase = passphrase.ok_or(true)?;
                key.decrypt(passphrase).map_err(|_| true)
            }
            Format::Pem => {
                if self.encrypted && passphrase.is_none() {
                    return Err(true);
                }
                russh::keys::decode_secret_key(&text, passphrase).map_err(|_| self.encrypted)
            }
        }
    }

    /// The wire form for the settings page.
    pub fn to_wire(&self, in_agent: bool, passphrase_saved: bool) -> SshKey {
        SshKey {
            id: self.id(),
            name: self.name(),
            path: self.path.to_string_lossy().into_owned(),
            kind: kind(&self.public.algorithm()).unwrap_or(SshKeyKind::Ed25519),
            comment: self.public.comment().to_string(),
            public_key: self.public.to_openssh().unwrap_or_default(),
            encrypted: self.encrypted,
            in_agent,
            passphrase_saved,
        }
    }
}

/// Every usable private key in `dir`, by file name.
pub fn scan(dir: &Path) -> Vec<KeyFile> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut keys: Vec<KeyFile> = entries
        .flatten()
        .filter(|e| !not_a_key(&e.file_name().to_string_lossy()))
        .filter_map(|e| KeyFile::read(&e.path()))
        .collect();
    keys.sort_by_key(KeyFile::name);
    keys
}

/// The key with fingerprint `id` in `dir`.
pub fn find(dir: &Path, id: &str) -> Result<KeyFile, AppError> {
    scan(dir).into_iter().find(|k| k.id() == id).ok_or_else(|| {
        AppError::not_found(format!("no key with fingerprint {id} in {}", dir.display()))
    })
}

/// `~/.ssh` with the permissions OpenSSH wants (0700 on Unix).
pub(crate) fn create_ssh_dir(dir: &Path) -> Result<(), AppError> {
    if dir.is_dir() {
        return Ok(());
    }
    std::fs::create_dir_all(dir)?;
    restrict(dir, true)?;
    Ok(())
}

/// 0600 for private files, 0700 for folders (Unix; Windows keeps the folder's ACL).
pub(crate) fn restrict(path: &Path, folder: bool) -> Result<(), AppError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = if folder { 0o700 } else { 0o600 };
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))?;
    }
    #[cfg(not(unix))]
    let _ = (path, folder);
    Ok(())
}

/// A file name for a key in `~/.ssh`: one plain name, not a file OpenSSH uses for other things.
pub(crate) fn check_name(name: &str) -> Result<(), AppError> {
    let plain = !name.is_empty()
        && name.len() <= 128
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '@'));
    if !plain || not_a_key(name) {
        return Err(AppError::invalid(format!(
            "{name:?} cannot be the name of a key file: use letters, digits, '-', '_' or '.', \
             not starting with '.' and not ending in .pub"
        )));
    }
    Ok(())
}

/// Writes a private key and its `.pub` as new files (refused when either exists).
pub(crate) fn write_new(
    dir: &Path,
    name: &str,
    private: &str,
    public: &str,
) -> Result<PathBuf, AppError> {
    create_ssh_dir(dir)?;
    let path = dir.join(name);
    let pub_file = pub_path(&path);
    if path.exists() || pub_file.exists() {
        return Err(AppError::invalid(format!(
            "{} already exists: choose another name",
            path.display()
        )));
    }
    write_private(&path, private.as_bytes())?;
    if let Err(e) = std::fs::write(&pub_file, public) {
        let _ = std::fs::remove_file(&path);
        return Err(e.into());
    }
    Ok(path)
}

/// Creates `path` with 0600 before anything is written to it.
fn write_private(path: &Path, bytes: &[u8]) -> Result<(), AppError> {
    use std::io::Write as _;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

/// A new key pair (Ed25519, ECDSA P-256 or RSA 3072), encrypted when `passphrase` is given.
pub(crate) fn generate(
    kind: SshKeyKind,
    comment: &str,
    passphrase: Option<&str>,
) -> Result<(Zeroizing<String>, String), AppError> {
    let algorithm = match kind {
        SshKeyKind::Ed25519 => Algorithm::Ed25519,
        SshKeyKind::Ecdsa => Algorithm::Ecdsa {
            curve: EcdsaCurve::NistP256,
        },
        SshKeyKind::Rsa => Algorithm::Rsa { hash: None },
    };
    let failed =
        |e: russh::keys::ssh_key::Error| AppError::invalid(format!("cannot create the key: {e}"));
    let mut rng = rand::rng();
    let mut key = match kind {
        SshKeyKind::Rsa => {
            let pair = russh::keys::ssh_key::private::RsaKeypair::random(&mut rng, 3072)
                .map_err(failed)?;
            PrivateKey::from(pair)
        }
        _ => PrivateKey::random(&mut rng, algorithm).map_err(failed)?,
    };
    key.set_comment(comment);
    let public = key.public_key().to_openssh().map_err(failed)?;
    let key = match passphrase.filter(|p| !p.is_empty()) {
        Some(p) => key.encrypt(&mut rng, p).map_err(failed)?,
        None => key,
    };
    let private = key.to_openssh(LineEnding::LF).map_err(failed)?;
    Ok((private, format!("{public}\n")))
}

/// The files of a key: the private file and, if present, its `.pub`.
pub(crate) fn files_of(key: &KeyFile) -> Vec<PathBuf> {
    let mut files = vec![key.path.clone()];
    let public = pub_path(&key.path);
    if public.exists() {
        files.push(public);
    }
    files
}
