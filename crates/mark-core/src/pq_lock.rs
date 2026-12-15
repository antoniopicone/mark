//! Post-Quantum Protected Notes (`%MARK-PQ-NOTE v2`) with backward compatibility
//! for legacy v1 locked notes (`%MARK-LOCKED-NOTE v1`).
//!
//! ## Cryptographic Design (v2)
//! - **Payload AEAD**: `AES-256-GCM` with a fresh random 256-bit DEK per note and a fresh random
//!   96-bit nonce on every save. The canonical serialized JSON header is authenticated as AAD.
//! - **Hybrid Post-Quantum Key Encapsulation (Vault slot)**:
//!   `ML-KEM-1024` (NIST FIPS 203, Category 5) + `X25519` combined via `HKDF-SHA3-512` bound to
//!   both ciphertexts and public keys (`MARK-PQ-HYBRID-KEM-V2`).
//!   The vault's PQ identity seed is only 96 bytes (`d || z || x25519_sk`), ideal for macOS/iOS
//!   Keychain + Touch ID / Face ID and printable recovery keys.
//! - **Passphrase KDF (Passphrase slot)**:
//!   `Argon2id` (`m=64 MiB`, `t=3`, `p=4`, 16-byte random salt) wrapping the same per-note DEK.
//! - **Dual-slot unlock**: A note can carry both a `vault_slot` (Touch ID / Face ID) and a
//!   `pass_slot` (standalone password). Either slot unwraps the note's 256-bit DEK.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use argon2::{Algorithm, Argon2, Params, Version};
use base64::Engine;
use hkdf::Hkdf;
use ml_kem::kem::{Decapsulate, Encapsulate};
use ml_kem::{B32, Ciphertext, EncodedSizeUser, KemCore, MlKem1024};
use rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use sha3::{Digest, Sha3_256, Sha3_512};
use x25519_dalek::{EphemeralSecret, PublicKey as X25519Public, StaticSecret as X25519Static};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

pub const MAGIC_V2: &str = "%MARK-PQ-NOTE";
pub const MAGIC_V1: &str = "%MARK-LOCKED-NOTE";
const NOTICE_V2: &str = "This note is protected with post-quantum encryption (ML-KEM-1024 + X25519 + Argon2id + AES-256-GCM). Open it in Mark to read it.";
const NOTICE_V1: &str = "This note is locked with a password. Open it in Mark to read it.";

const HEADER_BEGIN: &str = "-----BEGIN MARK PQ HEADER-----";
const HEADER_END: &str = "-----END MARK PQ HEADER-----";
const PAYLOAD_BEGIN: &str = "-----BEGIN MARK PQ PAYLOAD-----";
const PAYLOAD_END: &str = "-----END MARK PQ PAYLOAD-----";

const HYBRID_KEM_INFO: &[u8] = b"MARK-PQ-HYBRID-KEM-V2";
const AAD_VAULT_SLOT: &[u8] = b"MARK-PQ-SLOT-VAULT-V2";
const AAD_PASS_SLOT: &[u8] = b"MARK-PQ-SLOT-PASS-V2";

/// Minimum accepted passphrase length (in Unicode scalar values).
pub const MIN_PASSWORD: usize = 8;

/// Default Argon2id parameters: 64 MiB memory, 3 iterations, 4 lanes.
pub const DEFAULT_ARGON2_M_KIB: u32 = 65_536;
pub const DEFAULT_ARGON2_T: u32 = 3;
pub const DEFAULT_ARGON2_P: u32 = 4;

/// Safe bounds for untrusted Argon2id headers (prevents DoS).
const MIN_ARGON2_M_KIB: u32 = 4_096;
const MAX_ARGON2_M_KIB: u32 = 262_144;
const MIN_ARGON2_T: u32 = 1;
const MAX_ARGON2_T: u32 = 10;
const MIN_ARGON2_P: u32 = 1;
const MAX_ARGON2_P: u32 = 8;

/// Legacy v1 PBKDF2 constants.
const V1_MAGIC_BYTES: &[u8] = b"MARK1";
const V1_ITERATIONS_MIN: u32 = 1_000;
const V1_ITERATIONS_MAX: u32 = 10_000_000;

fn b64() -> base64::engine::GeneralPurpose {
    base64::engine::general_purpose::STANDARD
}

/// Compact 96-byte seed for a Vault Post-Quantum Identity (`ML-KEM-1024` + `X25519`).
/// Designed for storage in macOS/iOS Keychain (Touch ID / Face ID) and Recovery Kits.
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct VaultIdentity {
    d: [u8; 32],
    z: [u8; 32],
    x25519_sk: [u8; 32],
}

impl std::fmt::Debug for VaultIdentity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VaultIdentity").field("key_id", &self.key_id()).finish()
    }
}

impl VaultIdentity {
    /// Generates a fresh random Post-Quantum Vault Identity.
    pub fn generate() -> Self {
        let mut d = [0u8; 32];
        let mut z = [0u8; 32];
        let mut x25519_sk = [0u8; 32];
        OsRng.fill_bytes(&mut d);
        OsRng.fill_bytes(&mut z);
        OsRng.fill_bytes(&mut x25519_sk);
        Self { d, z, x25519_sk }
    }

    /// Exports the 96-byte secret seed (e.g., for Apple Keychain storage).
    pub fn to_bytes(&self) -> Zeroizing<[u8; 96]> {
        let mut out = Zeroizing::new([0u8; 96]);
        out[..32].copy_from_slice(&self.d);
        out[32..64].copy_from_slice(&self.z);
        out[64..96].copy_from_slice(&self.x25519_sk);
        out
    }

    /// Reconstructs a `VaultIdentity` from its 96-byte secret seed.
    pub fn from_bytes(raw: &[u8]) -> Result<Self, String> {
        if raw.len() != 96 {
            return Err("Invalid vault identity seed length.".into());
        }
        let mut d = [0u8; 32];
        let mut z = [0u8; 32];
        let mut x25519_sk = [0u8; 32];
        d.copy_from_slice(&raw[..32]);
        z.copy_from_slice(&raw[32..64]);
        x25519_sk.copy_from_slice(&raw[64..96]);
        Ok(Self { d, z, x25519_sk })
    }

    /// Encodes the identity as a portable Base64 recovery string (`MARK-PQ-KEY-...`).
    pub fn to_recovery_string(&self) -> Zeroizing<String> {
        let bytes = self.to_bytes();
        Zeroizing::new(format!("MARK-PQ-KEY-{}", b64().encode(&*bytes)))
    }

    /// Restores an identity from a recovery string (`MARK-PQ-KEY-...`).
    pub fn from_recovery_string(s: &str) -> Result<Self, String> {
        let body = s.trim().strip_prefix("MARK-PQ-KEY-").ok_or_else(|| "Invalid recovery key prefix.".to_string())?;
        let raw = Zeroizing::new(b64().decode(body.trim()).map_err(|_| "Invalid recovery key encoding.".to_string())?);
        Self::from_bytes(&raw)
    }

    /// Derives the public ML-KEM-1024 + X25519 bundle.
    pub fn public_bundle(&self) -> VaultPublicKey {
        let d = B32::from(self.d);
        let z = B32::from(self.z);
        let (_, ek) = MlKem1024::generate_deterministic(&d, &z);
        let ml_kem_ek = ek.as_bytes().to_vec();
        let x_static = X25519Static::from(self.x25519_sk);
        let x25519_pk = *X25519Public::from(&x_static).as_bytes();
        let key_id = compute_key_id(&ml_kem_ek, &x25519_pk);
        VaultPublicKey { key_id, ml_kem_ek, x25519_pk }
    }

    /// Stable 16-hex-character fingerprint of this vault identity's public keys.
    pub fn key_id(&self) -> String {
        self.public_bundle().key_id
    }

    fn decapsulate_hybrid(&self, ml_kem_ct_bytes: &[u8], eph_x25519_pk: &[u8; 32]) -> Result<Zeroizing<[u8; 32]>, String> {
        let d = B32::from(self.d);
        let z = B32::from(self.z);
        let (dk, ek) = MlKem1024::generate_deterministic(&d, &z);
        let ct = Ciphertext::<MlKem1024>::try_from(ml_kem_ct_bytes)
            .map_err(|_| "Invalid ML-KEM-1024 ciphertext length.".to_string())?;
        let ml_kem_ss = dk.decapsulate(&ct).map_err(|_| "ML-KEM-1024 decapsulation failed.".to_string())?;

        let x_static = X25519Static::from(self.x25519_sk);
        let vault_x_pk = *X25519Public::from(&x_static).as_bytes();
        let x_ss = x_static.diffie_hellman(&X25519Public::from(*eph_x25519_pk));

        let _ = ek;
        Ok(combine_hybrid_secrets(ml_kem_ss.as_slice(), x_ss.as_bytes(), eph_x25519_pk, &vault_x_pk, ml_kem_ct_bytes))
    }
}

/// Public keys for encapsulating a note DEK to a vault identity without touching secret keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VaultPublicKey {
    pub key_id: String,
    pub ml_kem_ek: Vec<u8>,
    pub x25519_pk: [u8; 32],
}

impl VaultPublicKey {
    fn encapsulate_hybrid(&self) -> Result<(Vec<u8>, [u8; 32], Zeroizing<[u8; 32]>), String> {
        let encoded_ek = ml_kem::Encoded::<ml_kem::kem::EncapsulationKey<ml_kem::MlKem1024Params>>::try_from(self.ml_kem_ek.as_slice())
            .map_err(|_| "Invalid ML-KEM-1024 public key length.".to_string())?;
        let ek = ml_kem::kem::EncapsulationKey::<ml_kem::MlKem1024Params>::from_bytes(&encoded_ek);
        let (ml_kem_ct, ml_kem_ss) = ek.encapsulate(&mut OsRng).map_err(|_| "ML-KEM-1024 encapsulation failed.".to_string())?;

        let eph_sk = EphemeralSecret::random_from_rng(OsRng);
        let eph_pk = *X25519Public::from(&eph_sk).as_bytes();
        let x_ss = eph_sk.diffie_hellman(&X25519Public::from(self.x25519_pk));

        let ct_vec = ml_kem_ct.to_vec();
        let kek = combine_hybrid_secrets(ml_kem_ss.as_slice(), x_ss.as_bytes(), &eph_pk, &self.x25519_pk, &ct_vec);
        Ok((ct_vec, eph_pk, kek))
    }
}

fn compute_key_id(ml_kem_ek: &[u8], x25519_pk: &[u8; 32]) -> String {
    let mut h = Sha3_256::new();
    h.update(b"MARK-PQ-KEYID-V2");
    h.update(ml_kem_ek);
    h.update(x25519_pk);
    let digest = h.finalize();
    let mut hex = String::with_capacity(16);
    for b in &digest[..8] {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

fn combine_hybrid_secrets(
    ml_kem_ss: &[u8],
    x25519_ss: &[u8; 32],
    eph_pk: &[u8; 32],
    vault_pk: &[u8; 32],
    ml_kem_ct: &[u8],
) -> Zeroizing<[u8; 32]> {
    let mut ikm = Zeroizing::new(Vec::with_capacity(ml_kem_ss.len() + 32));
    ikm.extend_from_slice(ml_kem_ss);
    ikm.extend_from_slice(x25519_ss);

    let ct_hash = Sha3_256::digest(ml_kem_ct);
    let mut salt = Vec::with_capacity(32 + 32 + 32);
    salt.extend_from_slice(eph_pk);
    salt.extend_from_slice(vault_pk);
    salt.extend_from_slice(&ct_hash);

    let hk = Hkdf::<Sha3_512>::new(Some(&salt), &ikm);
    let mut kek = Zeroizing::new([0u8; 32]);
    hk.expand(HYBRID_KEM_INFO, &mut *kek).expect("32-byte HKDF output");
    kek
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VaultSlot {
    pub key_id: String,
    pub ml_kem_ct: String,
    pub x25519_eph_pk: String,
    pub wrap_nonce: String,
    pub wrapped_dek: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PassphraseSlot {
    pub m_kib: u32,
    pub t_cost: u32,
    pub p_cost: u32,
    pub salt: String,
    pub wrap_nonce: String,
    pub wrapped_dek: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PqHeader {
    pub v: u32,
    pub cipher: String,
    pub kem: String,
    pub kdf: String,
    pub nonce: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vault_slot: Option<VaultSlot>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pass_slot: Option<PassphraseSlot>,
}

/// Information about a locked note inspected without decrypting it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteLockInfo {
    pub format_version: u8,
    pub is_post_quantum: bool,
    pub has_passphrase_slot: bool,
    pub vault_key_id: Option<String>,
}

/// Session key held in memory while a locked note is open for reading and editing.
/// All key material is wiped on drop.
#[derive(Clone)]
pub enum SessionKey {
    V2(PqSessionKey),
    V1(V1SessionKey),
}

impl std::fmt::Debug for SessionKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SessionKey::V2(_) => f.write_str("SessionKey::V2 { .. }"),
            SessionKey::V1(_) => f.write_str("SessionKey::V1 { .. }"),
        }
    }
}

impl SessionKey {
    pub fn is_post_quantum(&self) -> bool {
        matches!(self, SessionKey::V2(_))
    }
}

#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct PqSessionKey {
    dek: [u8; 32],
    #[zeroize(skip)]
    vault_slot: Option<VaultSlot>,
    #[zeroize(skip)]
    pass_slot: Option<PassphraseSlot>,
}

#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct V1SessionKey {
    enc: [u8; 32],
    #[zeroize(skip)]
    salt: Vec<u8>,
    #[zeroize(skip)]
    iterations: u32,
}

/// Argon2id tuning parameters.
#[derive(Clone, Copy, Debug)]
pub struct KdfParams {
    pub m_kib: u32,
    pub t_cost: u32,
    pub p_cost: u32,
}

impl Default for KdfParams {
    fn default() -> Self {
        Self {
            m_kib: DEFAULT_ARGON2_M_KIB,
            t_cost: DEFAULT_ARGON2_T,
            p_cost: DEFAULT_ARGON2_P,
        }
    }
}

/// Returns true if `text` is a locked note (either v2 Post-Quantum or legacy v1).
pub fn is_locked(text: &str) -> bool {
    text.starts_with(MAGIC_V2) || text.starts_with(MAGIC_V1)
}

/// Returns true if `text` uses the v2 Post-Quantum format.
pub fn is_post_quantum(text: &str) -> bool {
    text.starts_with(MAGIC_V2)
}

/// Inspects a locked note's header without decrypting its payload.
pub fn inspect(text: &str) -> Option<NoteLockInfo> {
    if text.starts_with(MAGIC_V2) {
        let (_, header, _) = parse_v2(text).ok()?;
        Some(NoteLockInfo {
            format_version: 2,
            is_post_quantum: true,
            has_passphrase_slot: header.pass_slot.is_some(),
            vault_key_id: header.vault_slot.map(|s| s.key_id),
        })
    } else if text.starts_with(MAGIC_V1) {
        Some(NoteLockInfo {
            format_version: 1,
            is_post_quantum: false,
            has_passphrase_slot: true,
            vault_key_id: None,
        })
    } else {
        None
    }
}

/// Creates a new v2 Post-Quantum session key with a fresh 256-bit DEK wrapped by:
/// - `passphrase` via Argon2id (optional if `vault_pk` is provided)
/// - `vault_pk` via hybrid `ML-KEM-1024 + X25519` (optional if `passphrase` is provided)
pub fn new_pq_session(
    passphrase: Option<&str>,
    vault_pk: Option<&VaultPublicKey>,
    kdf: KdfParams,
) -> Result<SessionKey, String> {
    if passphrase.is_none() && vault_pk.is_none() {
        return Err("At least a passphrase or a vault post-quantum key is required.".into());
    }
    let mut dek = Zeroizing::new([0u8; 32]);
    OsRng.fill_bytes(&mut *dek);

    let vault_slot = match vault_pk {
        Some(pk) => Some(build_vault_slot(&dek, pk)?),
        None => None,
    };
    let pass_slot = match passphrase {
        Some(pass) => Some(build_pass_slot(&dek, pass, kdf)?),
        None => None,
    };

    Ok(SessionKey::V2(PqSessionKey {
        dek: *dek,
        vault_slot,
        pass_slot,
    }))
}

fn build_vault_slot(dek: &[u8; 32], pk: &VaultPublicKey) -> Result<VaultSlot, String> {
    let (ml_kem_ct, eph_pk, kek) = pk.encapsulate_hybrid()?;
    let (wrap_nonce, wrapped_dek) = wrap_dek(&kek, dek, AAD_VAULT_SLOT)?;
    Ok(VaultSlot {
        key_id: pk.key_id.clone(),
        ml_kem_ct: b64().encode(ml_kem_ct),
        x25519_eph_pk: b64().encode(eph_pk),
        wrap_nonce: b64().encode(wrap_nonce),
        wrapped_dek: b64().encode(wrapped_dek),
    })
}

fn build_pass_slot(dek: &[u8; 32], passphrase: &str, kdf: KdfParams) -> Result<PassphraseSlot, String> {
    let mut salt = [0u8; 16];
    OsRng.fill_bytes(&mut salt);
    let kek = derive_argon2id(passphrase, &salt, kdf)?;
    let (wrap_nonce, wrapped_dek) = wrap_dek(&kek, dek, AAD_PASS_SLOT)?;
    Ok(PassphraseSlot {
        m_kib: kdf.m_kib,
        t_cost: kdf.t_cost,
        p_cost: kdf.p_cost,
        salt: b64().encode(salt),
        wrap_nonce: b64().encode(wrap_nonce),
        wrapped_dek: b64().encode(wrapped_dek),
    })
}

fn derive_argon2id(passphrase: &str, salt: &[u8], kdf: KdfParams) -> Result<Zeroizing<[u8; 32]>, String> {
    if !(MIN_ARGON2_M_KIB..=MAX_ARGON2_M_KIB).contains(&kdf.m_kib)
        || !(MIN_ARGON2_T..=MAX_ARGON2_T).contains(&kdf.t_cost)
        || !(MIN_ARGON2_P..=MAX_ARGON2_P).contains(&kdf.p_cost)
    {
        return Err("Unsupported Argon2id parameters in note header.".into());
    }
    let params = Params::new(kdf.m_kib, kdf.t_cost, kdf.p_cost, Some(32))
        .map_err(|_| "Invalid Argon2id parameters.".to_string())?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut kek = Zeroizing::new([0u8; 32]);
    argon2
        .hash_password_into(passphrase.as_bytes(), salt, &mut *kek)
        .map_err(|_| "Argon2id key derivation failed.".to_string())?;
    Ok(kek)
}

fn wrap_dek(kek: &[u8; 32], dek: &[u8; 32], aad: &[u8]) -> Result<([u8; 12], Vec<u8>), String> {
    let cipher = Aes256Gcm::new_from_slice(kek).map_err(|_| "Invalid KEK length.".to_string())?;
    let mut nonce = [0u8; 12];
    OsRng.fill_bytes(&mut nonce);
    let wrapped = cipher
        .encrypt(Nonce::from_slice(&nonce), Payload { msg: dek, aad })
        .map_err(|_| "DEK wrapping failed.".to_string())?;
    Ok((nonce, wrapped))
}

fn unwrap_dek(kek: &[u8; 32], nonce_b64: &str, wrapped_b64: &str, aad: &[u8]) -> Result<Zeroizing<[u8; 32]>, String> {
    let nonce_bytes = b64().decode(nonce_b64).map_err(|_| "Invalid wrap nonce.".to_string())?;
    if nonce_bytes.len() != 12 {
        return Err("Invalid wrap nonce length.".into());
    }
    let wrapped = b64().decode(wrapped_b64).map_err(|_| "Invalid wrapped DEK.".to_string())?;
    let cipher = Aes256Gcm::new_from_slice(kek).map_err(|_| "Invalid KEK length.".to_string())?;
    let raw = Zeroizing::new(
        cipher
            .decrypt(Nonce::from_slice(&nonce_bytes), Payload { msg: &wrapped, aad })
            .map_err(|_| "The password does not open this note.".to_string())?,
    );
    if raw.len() != 32 {
        return Err("Invalid unwrapped DEK length.".into());
    }
    let mut dek = Zeroizing::new([0u8; 32]);
    dek.copy_from_slice(&raw);
    Ok(dek)
}

fn wrap_lines(b64_text: &str) -> String {
    let mut out = String::with_capacity(b64_text.len() + b64_text.len() / 76 + 2);
    for (i, chunk) in b64_text.as_bytes().chunks(76).enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(std::str::from_utf8(chunk).unwrap_or(""));
    }
    out
}

/// Seals `plain` into a locked `.md` note using `key`.
pub fn seal(key: &SessionKey, plain: &str) -> String {
    match key {
        SessionKey::V2(k) => seal_v2(k, plain),
        SessionKey::V1(k) => seal_v1(k, plain),
    }
}

fn seal_v2(key: &PqSessionKey, plain: &str) -> String {
    let mut nonce = [0u8; 12];
    OsRng.fill_bytes(&mut nonce);

    let header = PqHeader {
        v: 2,
        cipher: "aes-256-gcm".into(),
        kem: "x25519-mlkem1024".into(),
        kdf: "argon2id".into(),
        nonce: b64().encode(nonce),
        vault_slot: key.vault_slot.clone(),
        pass_slot: key.pass_slot.clone(),
    };
    let header_bytes = serde_json::to_vec(&header).expect("PqHeader always serializes");

    let cipher = Aes256Gcm::new_from_slice(&key.dek).expect("32-byte DEK");
    let ct = cipher
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: plain.as_bytes(),
                aad: &header_bytes,
            },
        )
        .expect("AES-256-GCM encrypts any UTF-8 text");

    let h_b64 = wrap_lines(&b64().encode(&header_bytes));
    let p_b64 = wrap_lines(&b64().encode(&ct));

    format!(
        "{MAGIC_V2} v2\n\n{NOTICE_V2}\n\n{HEADER_BEGIN}\n{h_b64}\n{HEADER_END}\n\n{PAYLOAD_BEGIN}\n{p_b64}\n{PAYLOAD_END}\n"
    )
}

fn parse_v2(text: &str) -> Result<(Vec<u8>, PqHeader, Vec<u8>), String> {
    let bad = || "This note is not in the locked note format.".to_string();
    let first = text.lines().next().ok_or_else(bad)?;
    let head_parts: Vec<&str> = first.split_whitespace().collect();
    match head_parts.as_slice() {
        [m, "v2"] if *m == MAGIC_V2 => {}
        [m, version, ..] if *m == MAGIC_V2 => {
            return Err(format!("This note is locked with a newer format ({version}). Update Mark to open it."));
        }
        _ => return Err(bad()),
    }

    let h_b64 = extract_block(text, HEADER_BEGIN, HEADER_END).ok_or_else(bad)?;
    let p_b64 = extract_block(text, PAYLOAD_BEGIN, PAYLOAD_END).ok_or_else(bad)?;
    let header_bytes = b64().decode(h_b64).map_err(|_| bad())?;
    let header: PqHeader = serde_json::from_slice(&header_bytes).map_err(|_| bad())?;
    if header.v != 2 || header.cipher != "aes-256-gcm" {
        return Err(format!("This note is locked with a newer format (v{}). Update Mark to open it.", header.v));
    }
    let payload = b64().decode(p_b64).map_err(|_| bad())?;
    Ok((header_bytes, header, payload))
}

fn extract_block(text: &str, begin: &str, end: &str) -> Option<String> {
    let mut inside = false;
    let mut out = String::new();
    for line in text.lines() {
        let t = line.trim();
        if t == begin {
            inside = true;
            continue;
        }
        if t == end {
            return if inside { Some(out) } else { None };
        }
        if inside && !t.is_empty() {
            out.push_str(t);
        }
    }
    None
}

fn decrypt_v2_payload(dek: &[u8; 32], header_bytes: &[u8], header: &PqHeader, payload: &[u8]) -> Result<String, String> {
    let nonce_bytes = b64().decode(&header.nonce).map_err(|_| "Invalid payload nonce.".to_string())?;
    if nonce_bytes.len() != 12 {
        return Err("Invalid payload nonce length.".into());
    }
    let cipher = Aes256Gcm::new_from_slice(dek).map_err(|_| "Invalid DEK length.".to_string())?;
    let plain = cipher
        .decrypt(
            Nonce::from_slice(&nonce_bytes),
            Payload {
                msg: payload,
                aad: header_bytes,
            },
        )
        .map_err(|_| "The note failed integrity verification or the key is wrong.".to_string())?;
    String::from_utf8(plain).map_err(|_| "The note is not text.".to_string())
}

/// Opens a locked note (v2 Post-Quantum or legacy v1) with a passphrase.
pub fn open_with_password(text: &str, password: &str) -> Result<(String, SessionKey), String> {
    if text.starts_with(MAGIC_V2) {
        let (header_bytes, header, payload) = parse_v2(text)?;
        let slot = header
            .pass_slot
            .as_ref()
            .ok_or_else(|| "This note uses a hardware key only and has no password slot.".to_string())?;
        let salt = b64().decode(&slot.salt).map_err(|_| "Invalid salt.".to_string())?;
        let kdf = KdfParams {
            m_kib: slot.m_kib,
            t_cost: slot.t_cost,
            p_cost: slot.p_cost,
        };
        let kek = derive_argon2id(password, &salt, kdf)?;
        let dek = unwrap_dek(&kek, &slot.wrap_nonce, &slot.wrapped_dek, AAD_PASS_SLOT)?;
        let plain = decrypt_v2_payload(&dek, &header_bytes, &header, &payload)?;
        let session = SessionKey::V2(PqSessionKey {
            dek: *dek,
            vault_slot: header.vault_slot,
            pass_slot: header.pass_slot,
        });
        Ok((plain, session))
    } else if text.starts_with(MAGIC_V1) {
        open_v1(text, password)
    } else {
        Err("This note is not in the locked note format.".into())
    }
}

/// Opens a v2 Post-Quantum note using the Vault PQ Identity (ML-KEM-1024 + X25519),
/// e.g. retrieved from macOS/iOS Keychain after Touch ID / Face ID authentication.
pub fn open_with_identity(text: &str, identity: &VaultIdentity) -> Result<(String, SessionKey), String> {
    if !text.starts_with(MAGIC_V2) {
        return Err("This note does not use the post-quantum vault key format.".into());
    }
    let (header_bytes, header, payload) = parse_v2(text)?;
    let slot = header
        .vault_slot
        .as_ref()
        .ok_or_else(|| "This note does not have a vault post-quantum key slot.".to_string())?;
    let ct_bytes = b64().decode(&slot.ml_kem_ct).map_err(|_| "Invalid ML-KEM ciphertext.".to_string())?;
    let eph_bytes = b64().decode(&slot.x25519_eph_pk).map_err(|_| "Invalid X25519 ephemeral key.".to_string())?;
    let eph_pk: [u8; 32] = eph_bytes.try_into().map_err(|_| "Invalid X25519 key length.".to_string())?;

    let kek = identity.decapsulate_hybrid(&ct_bytes, &eph_pk)?;
    let dek = unwrap_dek(&kek, &slot.wrap_nonce, &slot.wrapped_dek, AAD_VAULT_SLOT)
        .map_err(|_| "This device's vault key cannot open this note.".to_string())?;
    let plain = decrypt_v2_payload(&dek, &header_bytes, &header, &payload)?;
    let session = SessionKey::V2(PqSessionKey {
        dek: *dek,
        vault_slot: header.vault_slot,
        pass_slot: header.pass_slot,
    });
    Ok((plain, session))
}

/// Opens a note that changed on disk while already unlocked in memory.
pub fn open_with_session(key: &SessionKey, text: &str) -> Result<String, String> {
    match key {
        SessionKey::V2(k) => {
            if !text.starts_with(MAGIC_V2) {
                return Err("The note has another password now.".into());
            }
            let (header_bytes, header, payload) = parse_v2(text)?;
            decrypt_v2_payload(&k.dek, &header_bytes, &header, &payload)
                .map_err(|_| "The note has another password now.".to_string())
        }
        SessionKey::V1(k) => open_v1_with(k, text),
    }
}

// ---------- Legacy v1 compatibility (%MARK-LOCKED-NOTE v1) ----------

fn derive_v1(password: &str, salt: &[u8], iterations: u32) -> [u8; 32] {
    let mut out = Zeroizing::new([0u8; 64]);
    pbkdf2::pbkdf2_hmac::<sha2::Sha256>(password.as_bytes(), salt, iterations, &mut *out);
    let mut enc = [0u8; 32];
    enc.copy_from_slice(&out[..32]);
    enc
}

fn seal_v1(key: &V1SessionKey, plain: &str) -> String {
    let cipher = Aes256Gcm::new_from_slice(&key.enc).expect("32-byte key");
    let mut nonce = [0u8; 12];
    OsRng.fill_bytes(&mut nonce);
    let ct = cipher.encrypt(Nonce::from_slice(&nonce), plain.as_bytes()).expect("AES-GCM");
    let mut sealed = Vec::with_capacity(V1_MAGIC_BYTES.len() + 12 + ct.len());
    sealed.extend_from_slice(V1_MAGIC_BYTES);
    sealed.extend_from_slice(&nonce);
    sealed.extend_from_slice(&ct);
    let body = wrap_lines(&b64().encode(sealed));
    format!("{MAGIC_V1} v1 pbkdf2-sha256 {} {}\n\n{NOTICE_V1}\n\n{body}\n", key.iterations, b64().encode(&key.salt))
}

fn parse_v1(text: &str) -> Result<(Vec<u8>, u32, Vec<u8>), String> {
    let bad = || "This note is not in the locked note format.".to_string();
    let mut lines = text.lines();
    let head: Vec<&str> = lines.next().ok_or_else(bad)?.split_whitespace().collect();
    match head.as_slice() {
        [m, "v1", "pbkdf2-sha256", iterations, salt] if *m == MAGIC_V1 => {
            let iterations: u32 = iterations
                .parse()
                .ok()
                .filter(|n| (V1_ITERATIONS_MIN..=V1_ITERATIONS_MAX).contains(n))
                .ok_or_else(bad)?;
            let salt = b64().decode(salt).map_err(|_| bad())?;
            let body: String = lines.filter(|l| !l.trim().is_empty() && *l != NOTICE_V1).map(str::trim).collect();
            let sealed = b64().decode(body).map_err(|_| bad())?;
            Ok((salt, iterations, sealed))
        }
        [m, version, ..] if *m == MAGIC_V1 => {
            Err(format!("This note is locked with a newer format ({version}). Update Mark to open it."))
        }
        _ => Err(bad()),
    }
}

fn decrypt_v1(enc: &[u8; 32], sealed: &[u8]) -> Result<String, String> {
    if sealed.len() < V1_MAGIC_BYTES.len() + 12 + 16 || &sealed[..V1_MAGIC_BYTES.len()] != V1_MAGIC_BYTES {
        return Err("This note is not in the locked note format.".into());
    }
    let (nonce, ct) = sealed[V1_MAGIC_BYTES.len()..].split_at(12);
    let cipher = Aes256Gcm::new_from_slice(enc).expect("32-byte key");
    let plain = cipher
        .decrypt(Nonce::from_slice(nonce), ct)
        .map_err(|_| "The password does not open this note.".to_string())?;
    String::from_utf8(plain).map_err(|_| "The note is not text.".to_string())
}

fn open_v1(text: &str, password: &str) -> Result<(String, SessionKey), String> {
    let (salt, iterations, sealed) = parse_v1(text)?;
    let enc = derive_v1(password, &salt, iterations);
    let plain = decrypt_v1(&enc, &sealed)?;
    Ok((plain, SessionKey::V1(V1SessionKey { enc, salt, iterations })))
}

fn open_v1_with(key: &V1SessionKey, text: &str) -> Result<String, String> {
    let (salt, _, sealed) = parse_v1(text)?;
    if salt != key.salt {
        return Err("The note has another password now.".into());
    }
    decrypt_v1(&key.enc, &sealed).map_err(|_| "The note has another password now.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAST_KDF: KdfParams = KdfParams { m_kib: 4_096, t_cost: 1, p_cost: 1 };

    #[test]
    fn hybrid_pq_dual_slot_seals_and_opens_via_identity_or_password() {
        let id = VaultIdentity::generate();
        let pub_key = id.public_bundle();
        let session = new_pq_session(Some("tiger lily"), Some(&pub_key), FAST_KDF).unwrap();
        let plain = "# Diario segreto\n\nFormula $E = mc^2$ e [[link]] #privato\n";
        let sealed = seal(&session, plain);

        assert!(is_locked(&sealed));
        assert!(is_post_quantum(&sealed));
        assert!(!sealed.contains("Diario"));
        assert!(!sealed.contains("#privato"));

        let info = inspect(&sealed).unwrap();
        assert_eq!(info.format_version, 2);
        assert!(info.is_post_quantum);
        assert!(info.has_passphrase_slot);
        assert_eq!(info.vault_key_id.as_deref(), Some(pub_key.key_id.as_str()));

        // Opens via password (Argon2id slot).
        let (p1, s1) = open_with_password(&sealed, "tiger lily").unwrap();
        assert_eq!(p1, plain);
        assert!(open_with_password(&sealed, "wrong pass").is_err());

        // Opens via Vault Post-Quantum Identity (ML-KEM-1024 + X25519 slot).
        let (p2, _) = open_with_identity(&sealed, &id).unwrap();
        assert_eq!(p2, plain);

        // Another Vault Identity cannot open it.
        let other = VaultIdentity::generate();
        assert!(open_with_identity(&sealed, &other).is_err());

        // Re-sealing an edit uses a new nonce and opens with the existing session.
        let updated = seal(&s1, "edited text");
        assert_ne!(updated, sealed);
        assert_eq!(open_with_session(&s1, &updated).unwrap(), "edited text");
        assert_eq!(open_with_identity(&updated, &id).unwrap().0, "edited text");
    }

    #[test]
    fn recovery_string_roundtrips_identity() {
        let id = VaultIdentity::generate();
        let rec = id.to_recovery_string();
        assert!(rec.starts_with("MARK-PQ-KEY-"));
        let restored = VaultIdentity::from_recovery_string(&rec).unwrap();
        assert_eq!(id.key_id(), restored.key_id());
        assert_eq!(id.public_bundle(), restored.public_bundle());
    }

    #[test]
    fn header_tampering_breaks_aead_authentication() {
        let id = VaultIdentity::generate();
        let session = new_pq_session(Some("tiger lily"), Some(&id.public_bundle()), FAST_KDF).unwrap();
        let sealed = seal(&session, "secret");

        // Replace header JSON with modified valid JSON (e.g., stripping pass_slot) -> AAD mismatch!
        let (_, mut hdr, payload) = parse_v2(&sealed).unwrap();
        hdr.pass_slot = None;
        let bad_hdr_bytes = serde_json::to_vec(&hdr).unwrap();
        let tampered = format!(
            "{MAGIC_V2} v2\n\n{NOTICE_V2}\n\n{HEADER_BEGIN}\n{}\n{HEADER_END}\n\n{PAYLOAD_BEGIN}\n{}\n{PAYLOAD_END}\n",
            wrap_lines(&b64().encode(bad_hdr_bytes)),
            wrap_lines(&b64().encode(payload)),
        );
        assert!(open_with_identity(&tampered, &id).is_err());
    }

    #[test]
    fn legacy_v1_notes_still_open() {
        let key = SessionKey::V1(V1SessionKey {
            enc: derive_v1("tiger lily", b"0123456789abcdef", 1000),
            salt: b"0123456789abcdef".to_vec(),
            iterations: 1000,
        });
        let legacy = seal(&key, "# Legacy note\n");
        assert!(is_locked(&legacy));
        assert!(!is_post_quantum(&legacy));
        let (plain, k2) = open_with_password(&legacy, "tiger lily").unwrap();
        assert_eq!(plain, "# Legacy note\n");
        assert_eq!(open_with_session(&k2, &seal(&k2, "edited")).unwrap(), "edited");
    }
}
