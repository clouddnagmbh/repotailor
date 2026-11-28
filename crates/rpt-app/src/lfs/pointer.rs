// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 The RepoTailor Authors

//! Pointer files, Git LFS specification v1 (`docs/spec.md` of git-lfs): what Git stores in
//! place of the content.
//!
//! ```text
//! version https://git-lfs.github.com/spec/v1
//! oid sha256:4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393
//! size 12345
//! ```
//!
//! Every line is `key value\n`, `version` first, the other keys sorted; a pointer is smaller
//! than [`MAX_POINTER`] bytes. The empty file is its own pointer (git-lfs leaves it empty).
//! Pointers with extension lines (`ext-0-…`) are not ours to smudge: they stay as they are.

use super::LfsPointer;
use super::POINTER_VERSION;

/// git-lfs reads nothing bigger as a pointer.
pub const MAX_POINTER: usize = 1024;
/// The version of the pre-release spec, still accepted when reading.
const LEGACY_VERSION: &str = "version https://hawser.github.com/spec/v1";

/// The pointer `data` holds, `None` if it is no (complete, v1) pointer.
pub fn parse(data: &[u8]) -> Option<LfsPointer> {
    if data.is_empty() || data.len() >= MAX_POINTER {
        return None;
    }
    let text = std::str::from_utf8(data).ok()?;
    let mut lines = text.strip_suffix('\n').unwrap_or(text).split('\n');
    let first = lines.next()?;
    if first != POINTER_VERSION && first != LEGACY_VERSION {
        return None;
    }
    let (mut oid, mut size) = (None, None);
    let mut previous = String::new();
    for line in lines {
        let (key, value) = line.split_once(' ')?;
        let valid_key = !key.is_empty()
            && key
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-');
        if !valid_key || value.is_empty() || key <= previous.as_str() {
            return None;
        }
        previous = key.to_owned();
        match key {
            "oid" => {
                let hex = value.strip_prefix("sha256:")?;
                let ok = hex.len() == 64
                    && hex
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
                if !ok {
                    return None;
                }
                oid = Some(hex.to_owned());
            }
            "size" => {
                if !value.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                size = Some(value.parse::<u64>().ok()?);
            }
            k if k.starts_with("ext-") => return None,
            _ => {}
        }
    }
    Some(LfsPointer {
        oid: oid?,
        size: size?,
    })
}

/// The pointer file of `pointer`, byte for byte as git-lfs writes it.
pub fn encode(pointer: &LfsPointer) -> Vec<u8> {
    format!(
        "{POINTER_VERSION}\noid sha256:{}\nsize {}\n",
        pointer.oid, pointer.size
    )
    .into_bytes()
}

/// The pointer of `content`: its SHA-256 and size.
pub fn of(content: &[u8]) -> LfsPointer {
    use sha2::Digest as _;
    let digest = sha2::Sha256::digest(content);
    LfsPointer {
        oid: hex(&digest),
        size: content.len() as u64,
    }
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The example of the specification.
    const SPEC: &str = "version https://git-lfs.github.com/spec/v1\noid sha256:4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393\nsize 12345\n";

    #[test]
    fn the_spec_example_reads_and_writes_byte_for_byte() {
        let p = parse(SPEC.as_bytes()).unwrap();
        assert_eq!(
            p.oid,
            "4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393"
        );
        assert_eq!(p.size, 12345);
        assert_eq!(encode(&p), SPEC.as_bytes());
    }

    #[test]
    fn anything_else_is_no_pointer() {
        let swap = SPEC.replace("oid", "zid");
        let unsorted = "version https://git-lfs.github.com/spec/v1\nsize 1\noid sha256:4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393\n";
        for bad in [
            "",
            "hello\n",
            &SPEC.replace("sha256:4d", "sha256:4D"),
            &SPEC.replace("12345", "12a45"),
            &SPEC.replace("v1\n", "v2\n"),
            &swap,
            unsorted,
            &format!("{SPEC}ext-0-foo sha256:{}\n", "0".repeat(64)),
        ] {
            assert_eq!(parse(bad.as_bytes()), None, "{bad:?}");
        }
        assert_eq!(parse(&vec![b'a'; 2000]), None);
    }

    #[test]
    fn hashes_are_sha256() {
        let p = of(b"abc");
        assert_eq!(
            p.oid,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(p.size, 3);
    }
}
