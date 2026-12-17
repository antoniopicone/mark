//! Vault Post-Quantum Identity storage in the macOS Keychain and Touch ID authentication.
//!
//! Stores the compact 96-byte `ML-KEM-1024 + X25519` vault seed (`MARK-PQ-KEY-...`) in the
//! user's login Keychain under service `mark.antoniopicone.it.pq-vault` so the same identity
//! protects notes sealed on macOS and can be imported into Mark for iOS / iPadOS.

use mark_core::pq_lock::{VaultIdentity, VaultPublicKey};

#[cfg(target_os = "macos")]
const SERVICE: &str = "mark.antoniopicone.it.pq-vault";
#[cfg(target_os = "macos")]
const ACCOUNT: &str = "default-identity";

/// Loads the existing Vault PQ Identity from macOS Keychain, or generates and saves a new one.
/// In unit tests, returns `None` so tests never touch the user's real Keychain.
pub fn load_or_create_identity() -> Option<VaultIdentity> {
    if cfg!(test) {
        return None;
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(id) = load_identity() {
            return Some(id);
        }
        let id = VaultIdentity::generate();
        let rec = id.to_recovery_string();
        let status = std::process::Command::new("/usr/bin/security")
            .args(["add-generic-password", "-U", "-s", SERVICE, "-a", ACCOUNT, "-w", rec.as_str()])
            .status();
        if status.is_ok_and(|s| s.success()) {
            return Some(id);
        }
        None
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

/// Loads the Vault PQ Identity from macOS Keychain without creating one.
#[cfg(target_os = "macos")]
pub fn load_identity() -> Option<VaultIdentity> {
    if cfg!(test) {
        return None;
    }
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("/usr/bin/security")
            .args(["find-generic-password", "-s", SERVICE, "-a", ACCOUNT, "-w"])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let raw = String::from_utf8(out.stdout).ok()?;
        VaultIdentity::from_recovery_string(raw.trim()).ok()
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

/// Returns the Vault's public ML-KEM-1024 + X25519 bundle (creating the Keychain identity if needed).
pub fn vault_public_key() -> Option<VaultPublicKey> {
    load_or_create_identity().map(|id| id.public_bundle())
}

#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn mark_macos_authenticate(reason_utf8: *const std::ffi::c_char, err_buf: *mut std::ffi::c_char, err_buf_len: usize) -> std::ffi::c_int;
}

/// Prompts native macOS Touch ID / Apple Watch / system password authentication via
/// `LocalAuthentication.framework` (`LAContext`), and if approved returns the Vault PQ Identity.
#[cfg(target_os = "macos")]
pub fn authenticate_and_load_identity(reason: &str) -> Result<VaultIdentity, String> {
    let c_reason = std::ffi::CString::new(reason).unwrap_or_else(|_| std::ffi::CString::new("Sblocca la nota protetta").unwrap());
    let mut err_buf = [0u8; 512];
    let rc = unsafe {
        mark_macos_authenticate(
            c_reason.as_ptr(),
            err_buf.as_mut_ptr().cast::<std::ffi::c_char>(),
            err_buf.len(),
        )
    };
    if rc != 1 {
        let msg = unsafe { std::ffi::CStr::from_ptr(err_buf.as_ptr().cast::<std::ffi::c_char>()) }
            .to_string_lossy()
            .trim()
            .to_string();
        return Err(if msg.is_empty() {
            "Autenticazione annullata.".into()
        } else {
            msg
        });
    }
    load_identity().ok_or_else(|| "Chiave post-quantistica del vault non trovata nel Portachiavi.".to_string())
}

#[cfg(not(target_os = "macos"))]
pub fn authenticate_and_load_identity(_reason: &str) -> Result<VaultIdentity, String> {
    Err("Biometric unlock is only available on macOS.".into())
}
