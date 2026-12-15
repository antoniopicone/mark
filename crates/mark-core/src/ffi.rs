//! UniFFI Swift bindings for Mark on iOS & iPadOS.

use crate::markdown;
use crate::pq_lock::{self, KdfParams, VaultIdentity};

#[derive(Debug, uniffi::Error)]
#[uniffi(flat_error)]
pub enum MarkError {
    Crypto(String),
}

impl std::fmt::Display for MarkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MarkError::Crypto(msg) => f.write_str(msg),
        }
    }
}

impl std::error::Error for MarkError {}

impl From<String> for MarkError {
    fn from(s: String) -> Self {
        Self::Crypto(s)
    }
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct FfiVaultIdentity {
    pub seed_bytes: Vec<u8>,
    pub key_id: String,
    pub recovery_key: String,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct FfiLockInfo {
    pub format_version: u8,
    pub is_post_quantum: bool,
    pub has_passphrase_slot: bool,
    pub vault_key_id: Option<String>,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct FfiHeading {
    pub level: u8,
    pub text: String,
    pub line: u32,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct FfiTagCount {
    pub tag: String,
    pub count: u32,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct FfiNoteInput {
    pub path: String,
    pub content: String,
}

#[derive(Clone, Debug, uniffi::Record)]
pub struct FfiSearchHit {
    pub path: String,
    pub line: u32,
    pub snippet: String,
}

/// Generates a new Post-Quantum Vault Identity (ML-KEM-1024 + X25519).
#[uniffi::export]
pub fn generate_vault_identity() -> FfiVaultIdentity {
    let id = VaultIdentity::generate();
    FfiVaultIdentity {
        seed_bytes: id.to_bytes().to_vec(),
        key_id: id.key_id(),
        recovery_key: id.to_recovery_string().to_string(),
    }
}

/// Restores a Vault Identity from its 96-byte Keychain seed.
#[uniffi::export]
pub fn identity_from_seed(seed_bytes: Vec<u8>) -> Result<FfiVaultIdentity, MarkError> {
    let id = VaultIdentity::from_bytes(&seed_bytes)?;
    Ok(FfiVaultIdentity {
        seed_bytes: id.to_bytes().to_vec(),
        key_id: id.key_id(),
        recovery_key: id.to_recovery_string().to_string(),
    })
}

/// Restores a Vault Identity from a Recovery Key (`MARK-PQ-KEY-...`).
#[uniffi::export]
pub fn identity_from_recovery_key(recovery_key: String) -> Result<FfiVaultIdentity, MarkError> {
    let id = VaultIdentity::from_recovery_string(&recovery_key)?;
    Ok(FfiVaultIdentity {
        seed_bytes: id.to_bytes().to_vec(),
        key_id: id.key_id(),
        recovery_key: id.to_recovery_string().to_string(),
    })
}

/// Returns true if the note content is locked (v2 PQ or v1 legacy).
#[uniffi::export]
pub fn is_note_locked(content: String) -> bool {
    pq_lock::is_locked(&content)
}

/// Inspects a locked note's header without decrypting it.
#[uniffi::export]
pub fn inspect_locked_note(content: String) -> Option<FfiLockInfo> {
    pq_lock::inspect(&content).map(|i| FfiLockInfo {
        format_version: i.format_version,
        is_post_quantum: i.is_post_quantum,
        has_passphrase_slot: i.has_passphrase_slot,
        vault_key_id: i.vault_key_id,
    })
}

/// Seals a note in `%MARK-PQ-NOTE v2` format with hybrid ML-KEM-1024 + X25519 (if `identity_seed`
/// is provided) and/or Argon2id passphrase slot (if `passphrase` is provided).
#[uniffi::export]
pub fn seal_pq_note(
    plain: String,
    passphrase: Option<String>,
    identity_seed: Option<Vec<u8>>,
) -> Result<String, MarkError> {
    let id = match identity_seed {
        Some(seed) => Some(VaultIdentity::from_bytes(&seed)?),
        None => None,
    };
    let pub_key = id.as_ref().map(VaultIdentity::public_bundle);
    let pass = passphrase.as_deref().filter(|p| !p.is_empty());
    if let Some(p) = pass {
        if p.chars().count() < pq_lock::MIN_PASSWORD {
            return Err(MarkError::Crypto(format!(
                "La password deve avere almeno {} caratteri.",
                pq_lock::MIN_PASSWORD
            )));
        }
    }
    let session = pq_lock::new_pq_session(pass, pub_key.as_ref(), KdfParams::default())?;
    Ok(pq_lock::seal(&session, &plain))
}

/// Opens a locked note (v2 PQ or v1 legacy) using a password.
#[uniffi::export]
pub fn open_note_with_password(content: String, password: String) -> Result<String, MarkError> {
    let (plain, _) = pq_lock::open_with_password(&content, &password)?;
    Ok(plain)
}

/// Opens a v2 Post-Quantum locked note using the Vault PQ Identity seed from Keychain (Face ID / Touch ID).
#[uniffi::export]
pub fn open_note_with_identity(content: String, identity_seed: Vec<u8>) -> Result<String, MarkError> {
    let id = VaultIdentity::from_bytes(&identity_seed)?;
    let (plain, _) = pq_lock::open_with_identity(&content, &id)?;
    Ok(plain)
}

#[uniffi::export]
pub fn extract_note_tags(content: String) -> Vec<String> {
    markdown::note_tags(&content)
}

#[uniffi::export]
pub fn extract_note_headings(content: String) -> Vec<FfiHeading> {
    markdown::headings(&content)
        .into_iter()
        .map(|h| FfiHeading { level: h.level, text: h.text, line: h.line })
        .collect()
}

#[uniffi::export]
pub fn extract_wiki_links(content: String) -> Vec<String> {
    markdown::wiki_links(&content)
}

#[uniffi::export]
pub fn count_note_words(content: String) -> u32 {
    markdown::word_count(&content)
}

#[uniffi::export]
pub fn toggle_markdown_task(content: String, line: u32) -> String {
    markdown::toggle_task(&content, line)
}

#[uniffi::export]
pub fn sanitize_note_name(title: String) -> String {
    markdown::clean_name(&title)
}

#[uniffi::export]
pub fn aggregate_vault_tags(notes: Vec<FfiNoteInput>) -> Vec<FfiTagCount> {
    let pairs: Vec<(String, String)> = notes.into_iter().map(|n| (n.path, n.content)).collect();
    markdown::aggregate_tags(&pairs)
        .into_iter()
        .map(|(tag, count)| FfiTagCount { tag, count })
        .collect()
}

#[uniffi::export]
pub fn search_vault_notes(notes: Vec<FfiNoteInput>, query: String) -> Vec<FfiSearchHit> {
    let pairs: Vec<(String, String)> = notes.into_iter().map(|n| (n.path, n.content)).collect();
    markdown::search_notes(&pairs, &query)
        .into_iter()
        .map(|h| FfiSearchHit { path: h.path, line: h.line, snippet: h.snippet })
        .collect()
}
