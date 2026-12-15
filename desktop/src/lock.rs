//! Post-Quantum Protected Notes (`%MARK-PQ-NOTE v2`) backed by `mark_core::pq_lock`,
//! with full backward compatibility for legacy v1 locked notes (`%MARK-LOCKED-NOTE v1`).
//!
//! New locked notes are sealed with:
//! - `AES-256-GCM` payload AEAD with canonical header bound as AAD
//! - `ML-KEM-1024` (FIPS 203) + `X25519` hybrid KEM vault slot (Touch ID / Face ID via Keychain)
//! - `Argon2id` passphrase slot (standalone password unlock on any device)

pub use mark_core::pq_lock::{
    KdfParams, MIN_PASSWORD, SessionKey as Key, inspect, is_locked, open_with_identity, open_with_password as open,
    open_with_session as open_with, seal,
};
#[cfg(test)]
pub use mark_core::pq_lock::is_post_quantum;

/// Creates a new Post-Quantum v2 session key for `password`, automatically adding the
/// hybrid `ML-KEM-1024 + X25519` vault slot from the macOS Keychain when available.
pub fn new_key(password: &str) -> Key {
    let vault_pk = crate::keychain::vault_public_key();
    let kdf = if cfg!(test) {
        KdfParams { m_kib: 4_096, t_cost: 1, p_cost: 1 }
    } else {
        KdfParams::default()
    };
    mark_core::pq_lock::new_pq_session(Some(password), vault_pk.as_ref(), kdf)
        .expect("passphrase is always present")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locked_note_opens_with_its_password_only() {
        let key = new_key("tiger lily");
        let text = "# Diary\n\nBlåbær and [[links]] #private\n";
        let locked = seal(&key, text);
        assert!(is_locked(&locked));
        assert!(is_post_quantum(&locked));
        assert!(!locked.contains("Diary") && !locked.contains("#private") && !locked.contains("[["));
        let (plain, k2) = open(&locked, "tiger lily").unwrap();
        assert_eq!(plain, text);
        assert_eq!(open_with(&k2, &seal(&k2, "edited")).unwrap(), "edited");
        assert!(open(&locked, "wrong pass").is_err());
        let other = new_key("other pass");
        assert!(open_with(&key, &seal(&other, "x")).is_err());
        assert!(!is_locked("# A note"));
    }
}
