import Foundation
import LocalAuthentication
import Security

/// Manages the 96-byte Post-Quantum Vault Identity (ML-KEM-1024 + X25519) in the iOS/iPadOS
/// Keychain and authenticates unlock requests via Face ID / Touch ID / Passcode.
final class KeychainService: Sendable {
    static let shared = KeychainService()

    private let service = "mark.antoniopicone.it.pq-vault"
    private let account = "default-identity"

    func loadIdentity() -> FfiVaultIdentity? {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitOne,
        ]
        var item: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &item)
        guard status == errSecSuccess, let data = item as? Data else { return nil }
        return try? identityFromSeed(seedBytes: data)
    }

    @discardableResult
    func saveIdentity(_ identity: FfiVaultIdentity) -> Bool {
        let data = identity.seedBytes
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: account,
        ]
        SecItemDelete(query as CFDictionary)
        var attrs = query
        attrs[kSecValueData as String] = data
        attrs[kSecAttrAccessible as String] = kSecAttrAccessibleWhenUnlockedThisDeviceOnly
        return SecItemAdd(attrs as CFDictionary, nil) == errSecSuccess
    }

    func loadOrCreateIdentity() -> FfiVaultIdentity {
        if let existing = loadIdentity() {
            return existing
        }
        let created = generateVaultIdentity()
        _ = saveIdentity(created)
        return created
    }

    func importRecoveryKey(_ recoveryKey: String) throws -> FfiVaultIdentity {
        let id = try identityFromRecoveryKey(recoveryKey: recoveryKey)
        _ = saveIdentity(id)
        return id
    }

    var biometryLabel: String {
        let ctx = LAContext()
        var err: NSError?
        _ = ctx.canEvaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, error: &err)
        switch ctx.biometryType {
        case .faceID: return "Face ID"
        case .touchID: return "Touch ID"
        case .opticID: return "Optic ID"
        default: return "Codice dispositivo"
        }
    }

    func authenticateWithBiometrics(reason: String) async throws -> FfiVaultIdentity {
        let ctx = LAContext()
        var error: NSError?
        guard ctx.canEvaluatePolicy(.deviceOwnerAuthentication, error: &error) else {
            throw NSError(
                domain: "MarkAuth",
                code: -1,
                userInfo: [NSLocalizedDescriptionKey: error?.localizedDescription ?? "Autenticazione biometrica non disponibile."]
            )
        }
        let ok = try await ctx.evaluatePolicy(.deviceOwnerAuthentication, localizedReason: reason)
        guard ok else {
            throw NSError(
                domain: "MarkAuth",
                code: -2,
                userInfo: [NSLocalizedDescriptionKey: "Autenticazione annullata."]
            )
        }
        guard let id = loadIdentity() else {
            throw NSError(
                domain: "MarkAuth",
                code: -3,
                userInfo: [NSLocalizedDescriptionKey: "Chiave post-quantistica non trovata nel Portachiavi."]
            )
        }
        return id
    }
}
