//! SHA-256 and the P-256 signature check for macOS and Linux, in Rust. Windows uses its own parts (here.rs). The same list,
//! signed with the same key, counts on every system. The tests run on every system too.

use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{self, Read};

pub struct Sum(Sha256);

impl Sum {
    pub fn new() -> Option<Sum> {
        Some(Sum(Sha256::new()))
    }
    pub fn add(&mut self, bytes: &[u8]) {
        self.0.update(bytes);
    }
    pub fn done(self) -> Option<[u8; 32]> {
        let mut out = [0; 32];
        out.copy_from_slice(&self.0.finalize());
        Some(out)
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let mut out = [0; N];
    if text.len() != 2 * N || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

pub fn sum_of(file: &mut File) -> io::Result<String> {
    let mut sum = Sum(Sha256::new());
    let mut part = vec![0; 1 << 16];
    loop {
        match file.read(&mut part)? {
            0 => break,
            n => sum.add(&part[..n]),
        }
    }
    Ok(hex(&sum.0.finalize()))
}

/// ECDSA with P-256 and SHA-256, as on Windows. `key` is the point, x and then y. `signature` is r and then s. All in hex.
/// The point must lie on the curve, and r and s between 1 and the order. Both values of s count, as on Windows.
pub fn signed(key: &str, message: &[u8], signature: &str) -> bool {
    use p256::ecdsa::signature::Verifier;
    use p256::ecdsa::{Signature, VerifyingKey};
    let (Some(point), Some(signature)) = (unhex::<64>(key), unhex::<64>(signature)) else {
        return false;
    };
    let mut sec1 = [4u8; 65];
    sec1[1..].copy_from_slice(&point);
    let (Ok(key), Ok(signature)) = (
        VerifyingKey::from_sec1_bytes(&sec1),
        Signature::from_slice(&signature),
    ) else {
        return false;
    };
    key.verify(message, &signature).is_ok()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use p256::ecdsa::signature::Signer;
    use p256::ecdsa::{Signature, SigningKey};

    /// A key made here, for this test only: never the key of a release.
    pub fn test_key() -> (SigningKey, String) {
        use std::hash::{BuildHasher, Hasher};
        let mut secret = [0u8; 32];
        // Random keys of the standard library, and the time: new for every key.
        for (i, part) in secret.chunks_mut(8).enumerate() {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_usize(i);
            h.write_u128(
                std::time::UNIX_EPOCH
                    .elapsed()
                    .unwrap_or_default()
                    .as_nanos(),
            );
            part.copy_from_slice(&h.finish().to_le_bytes());
        }
        let key = SigningKey::from_slice(&secret).expect("a random scalar");
        let point = key.verifying_key().to_sec1_point(false);
        (key, hex(&point.as_bytes()[1..]))
    }

    pub fn sign(key: &SigningKey, message: &[u8]) -> String {
        let s: Signature = key.sign(message);
        hex(&s.to_bytes())
    }

    /// Made once with Node, as packaging/release.mjs does, and checked by Windows in here.rs. The other half is nowhere.
    const NODE_KEY: &str = "dcf14bc075d7a28c74a74b04f3a0426a4b11edcfb8ec5c20d43ed7f5e209f318f6a1777688b5960dbd51f135e9cf88644819407d032b1c5b5687005f9a304085";
    const NODE_SIGNATURE: &str = "5b13ce4af9e9c52d9854a9e5498262f86c888524ffaf72c2e745fb07ea1584bab3b1927e7162f2a65f84000c98fa37d822a9421dfaa48f1706ffd1f849b057a1";

    #[test]
    fn a_signature_of_node_counts_here_too() {
        assert!(signed(NODE_KEY, b"Savrion 0.2.0", NODE_SIGNATURE));
        assert!(!signed(NODE_KEY, b"Savrion 0.2.1", NODE_SIGNATURE));
    }

    #[test]
    fn only_the_signing_key_and_the_same_bytes_count() {
        let (key, public) = test_key();
        let (_, other) = test_key();
        assert_ne!(public, other);
        let message = br#"{"what":"savrion macos-arm64","version":"0.2.0"}"#;
        let signature = sign(&key, message);
        assert!(signed(&public, message, &signature));
        assert!(!signed(&other, message, &signature), "another key");
        assert!(!signed(
            &public,
            b"{\"what\":\"savrion macos-x64\"}",
            &signature
        ));
        let mut flipped = signature.clone().into_bytes();
        flipped[10] = if flipped[10] == b'0' { b'1' } else { b'0' };
        assert!(!signed(
            &public,
            message,
            std::str::from_utf8(&flipped).unwrap()
        ));
        for bad in [
            "",
            "00",
            &"0".repeat(128),
            &"f".repeat(128),
            &"zz".repeat(64),
        ] {
            assert!(!signed(&public, message, bad), "signature {bad}");
            assert!(!signed(bad, message, &signature), "key {bad}");
        }
        // A point that isn't on the curve.
        let off = format!("{}{}", &public[..64], "1".repeat(64));
        assert!(!signed(&off, message, &signature));
    }

    #[test]
    fn the_other_value_of_s_counts_as_on_windows() {
        // Node doesn't make s small, and Windows takes both. So does this.
        let (key, public) = test_key();
        let message = b"Savrion 0.3.0";
        let s: Signature = key.sign(message);
        let (r, s_) = s.split_scalars();
        let high = Signature::from_scalars(r.to_bytes(), (-*s_).to_bytes()).unwrap();
        assert_ne!(high, s);
        assert!(signed(&public, message, &hex(&high.to_bytes())));
    }

    #[test]
    fn sums_are_sha256() {
        let mut sum = Sum::new().unwrap();
        sum.add(b"ab");
        sum.add(b"c");
        assert_eq!(
            hex(&sum.done().unwrap()),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("f");
        std::fs::write(&file, b"abc").unwrap();
        assert_eq!(
            sum_of(&mut File::open(&file).unwrap()).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
