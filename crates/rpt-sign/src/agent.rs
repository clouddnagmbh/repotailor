// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! The two requests of the SSH agent protocol signing needs (draft-miller-ssh-agent): list the
//! keys (11 → 12) and sign data with one of them (13 → 14). The private key stays in the agent.
//! Unix: the socket of `SSH_AUTH_SOCK`; Windows: the pipe of the OpenSSH agent.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use ssh_encoding::{Decode, Encode};
use ssh_key::public::KeyData;
use ssh_key::{Algorithm, Signature};

const REQUEST_IDENTITIES: u8 = 11;
const IDENTITIES_ANSWER: u8 = 12;
const SIGN_REQUEST: u8 = 13;
const SIGN_RESPONSE: u8 = 14;
/// `rsa-sha2-512` for RSA keys (SSHSIG uses it, as `ssh-keygen -Y sign` does).
const RSA_SHA2_512: u32 = 4;
/// The largest answer accepted from an agent.
const MAX_MESSAGE: usize = 256 * 1024;

/// Where the agent listens by default.
pub(crate) fn default_path() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        Some(PathBuf::from(r"\\.\pipe\openssh-ssh-agent"))
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("SSH_AUTH_SOCK")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    }
}

trait Stream: Read + Write {}
impl<T: Read + Write> Stream for T {}

fn connect(path: &Path) -> std::io::Result<Box<dyn Stream>> {
    #[cfg(unix)]
    {
        Ok(Box::new(std::os::unix::net::UnixStream::connect(path)?))
    }
    #[cfg(not(unix))]
    {
        Ok(Box::new(
            std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(path)?,
        ))
    }
}

fn put_string(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
    out.extend_from_slice(bytes);
}

fn take_u32(input: &mut &[u8]) -> Option<u32> {
    let (head, rest) = input.split_first_chunk::<4>()?;
    *input = rest;
    Some(u32::from_be_bytes(*head))
}

fn take_string<'a>(input: &mut &'a [u8]) -> Option<&'a [u8]> {
    let len = take_u32(input)? as usize;
    if input.len() < len {
        return None;
    }
    let (s, rest) = input.split_at(len);
    *input = rest;
    Some(s)
}

/// One request, one answer (type byte and body).
fn roundtrip(path: &Path, request: &[u8]) -> Result<(u8, Vec<u8>), String> {
    let mut stream = connect(path).map_err(|e| format!("cannot reach the SSH agent: {e}"))?;
    let mut frame = Vec::with_capacity(request.len() + 4);
    put_string(&mut frame, request);
    stream
        .write_all(&frame)
        .and_then(|()| stream.flush())
        .map_err(|e| format!("cannot talk to the SSH agent: {e}"))?;
    let mut len = [0u8; 4];
    stream
        .read_exact(&mut len)
        .map_err(|e| format!("the SSH agent did not answer: {e}"))?;
    let len = u32::from_be_bytes(len) as usize;
    if len == 0 || len > MAX_MESSAGE {
        return Err("the SSH agent sent an answer that is not valid".into());
    }
    let mut body = vec![0u8; len];
    stream
        .read_exact(&mut body)
        .map_err(|e| format!("the SSH agent did not answer: {e}"))?;
    let kind = body[0];
    body.remove(0);
    Ok((kind, body))
}

/// The public keys the agent holds (keys it lists but this crate cannot read are skipped).
pub(crate) fn identities(path: &Path) -> Result<Vec<KeyData>, String> {
    let (kind, body) = roundtrip(path, &[REQUEST_IDENTITIES])?;
    if kind != IDENTITIES_ANSWER {
        return Err("the SSH agent refused to list its keys".into());
    }
    let mut input = body.as_slice();
    let count = take_u32(&mut input).ok_or("the SSH agent sent a list that is not valid")?;
    let mut keys = Vec::new();
    for _ in 0..count {
        let blob = take_string(&mut input).ok_or("the SSH agent sent a list that is not valid")?;
        let _comment =
            take_string(&mut input).ok_or("the SSH agent sent a list that is not valid")?;
        if let Ok(key) = KeyData::decode(&mut &blob[..]) {
            keys.push(key);
        }
    }
    Ok(keys)
}

/// The agent's signature of `data` with `key`.
pub(crate) fn sign(path: &Path, key: &KeyData, data: &[u8]) -> Result<Signature, String> {
    let mut blob = Vec::new();
    key.encode(&mut blob)
        .map_err(|e| format!("cannot encode the public key: {e}"))?;
    let flags = if matches!(key.algorithm(), Algorithm::Rsa { .. }) {
        RSA_SHA2_512
    } else {
        0
    };
    let mut request = vec![SIGN_REQUEST];
    put_string(&mut request, &blob);
    put_string(&mut request, data);
    request.extend_from_slice(&flags.to_be_bytes());
    let (kind, body) = roundtrip(path, &request)?;
    if kind != SIGN_RESPONSE {
        return Err("the SSH agent refused to sign (is the key still unlocked?)".into());
    }
    let mut input = body.as_slice();
    let sig = take_string(&mut input).ok_or("the SSH agent sent a signature that is not valid")?;
    Signature::decode(&mut &sig[..])
        .map_err(|e| format!("the SSH agent sent a signature that is not valid: {e}"))
}
