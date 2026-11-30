//! Encryption before upload: AES-256-GCM, with keys from the passphrase by PBKDF2-HMAC-SHA256.

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};

use super::sign::{hex, hmac};

pub const ITERATIONS: u32 = 600_000;
/// The iteration counts a file may ask for. A count read from a locked note or a remote
/// format file comes from outside, and a huge one would hang the app in the key derivation.
pub const ITERATIONS_RANGE: std::ops::RangeInclusive<u32> = 1_000..=10_000_000;
const MAGIC: &[u8] = b"MARK1";

#[derive(Clone)]
pub struct Keys {
    enc: [u8; 32],
    names: [u8; 32],
}

/// Wipes the key bytes, so a freed key does not stay readable in memory.
impl Drop for Keys {
    fn drop(&mut self) {
        wipe(&mut self.enc);
        wipe(&mut self.names);
    }
}

/// Zeroes `b` with volatile writes, which the compiler cannot drop as dead stores.
fn wipe(b: &mut [u8]) {
    for x in b.iter_mut() {
        // SAFETY: `x` is a valid, aligned, exclusive reference to a byte.
        unsafe { std::ptr::write_volatile(x, 0) };
    }
    std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
}

/// 64 bytes from the passphrase: the first 32 encrypt, the last 32 name the objects.
pub fn derive(pass: &str, salt: &[u8], iterations: u32) -> Keys {
    let mut out = [0u8; 64];
    pbkdf2::pbkdf2_hmac::<sha2::Sha256>(pass.as_bytes(), salt, iterations, &mut out);
    let mut enc = [0u8; 32];
    let mut names = [0u8; 32];
    enc.copy_from_slice(&out[..32]);
    names.copy_from_slice(&out[32..]);
    wipe(&mut out);
    Keys { enc, names }
}

pub fn random(n: usize) -> Vec<u8> {
    let mut b = vec![0u8; n];
    getrandom::getrandom(&mut b).expect("the system has a random source");
    b
}

/// `MARK1`, a 12-byte nonce, then the ciphertext with its tag.
pub fn seal(k: &Keys, plain: &[u8]) -> Vec<u8> {
    let cipher = Aes256Gcm::new_from_slice(&k.enc).expect("32-byte key");
    let nonce = random(12);
    let n = Nonce::try_from(nonce.as_slice()).expect("12-byte nonce");
    let ct = cipher.encrypt(&n, plain).expect("AES-GCM encrypts any length");
    let mut out = Vec::with_capacity(MAGIC.len() + 12 + ct.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ct);
    out
}

pub fn open(k: &Keys, data: &[u8]) -> Result<Vec<u8>, String> {
    if data.len() < MAGIC.len() + 12 + 16 || &data[..MAGIC.len()] != MAGIC {
        return Err("A remote file is not in Mark's encrypted format.".into());
    }
    let cipher = Aes256Gcm::new_from_slice(&k.enc).expect("32-byte key");
    let (nonce, ct) = data[MAGIC.len()..].split_at(12);
    let nonce = Nonce::try_from(nonce).expect("12-byte nonce");
    cipher.decrypt(&nonce, ct).map_err(|_| "The passphrase does not open the remote notes.".to_string())
}

/// The object name of a note, so the store never sees the note's path.
pub fn object_name(k: &Keys, path: &str) -> String {
    format!("objects/{}.bin", &hex(&hmac(&k.names, path.as_bytes()))[..40])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seals_and_opens() {
        let k = derive("correct horse battery", b"salt-salt-salt-s", 1000);
        let c = seal(&k, b"# Note");
        assert_eq!(open(&k, &c).unwrap(), b"# Note");
        let wrong = derive("another pass phrase", b"salt-salt-salt-s", 1000);
        assert!(open(&wrong, &c).is_err());
        assert_eq!(object_name(&k, "A.md"), object_name(&k, "A.md"));
        assert_ne!(object_name(&k, "A.md"), object_name(&k, "B.md"));
    }
}

#[cfg(test)]
mod vectors {
    use super::*;
    use base64::Engine;

    /// Prints values for other implementations: `cargo test print_vectors -- --nocapture`.
    #[test]
    fn print_vectors() {
        let salt = b"0123456789abcdef";
        let k = derive("correct horse battery staple", salt, 1000);
        let b = base64::engine::general_purpose::STANDARD;
        println!("salt_b64={}", b.encode(salt));
        println!("enc_key_hex={}", hex(&k.enc));
        println!("name_key_hex={}", hex(&k.names));
        println!("object_name(Drafts/Plan.md)={}", object_name(&k, "Drafts/Plan.md"));
        println!("sealed(# Blåbær)_b64={}", b.encode(seal(&k, "# Blåbær".as_bytes())));
        println!("check_b64={}", b.encode(seal(&k, b"mark")));
        println!("sha256(# Plan)={}", super::super::sign::sha256_hex(b"# Plan"));
    }
}
