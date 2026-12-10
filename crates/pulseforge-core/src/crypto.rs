use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use pbkdf2::pbkdf2_hmac;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use thiserror::Error;

pub const BACKUP_ENVELOPE_VERSION: u32 = 1;
pub const BACKUP_ALGORITHM: &str = "AES-256-GCM";
pub const BACKUP_KDF: &str = "PBKDF2-SHA256";
pub const PBKDF2_ITERATIONS: u32 = 100_000;
pub const SALT_LEN_BYTES: usize = 16;
pub const NONCE_LEN_BYTES: usize = 12;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum CryptoError {
    #[error("passphrase must not be empty")]
    EmptyPassphrase,
    #[error("invalid backup envelope metadata: {0}")]
    InvalidEnvelope(&'static str),
    #[error("invalid hex or base64 encoding in backup envelope")]
    InvalidEncoding,
    #[error("encryption failed")]
    EncryptionFailed,
    #[error("decryption failed (wrong passphrase or corrupted ciphertext)")]
    DecryptionFailed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncryptedBackupEnvelope {
    pub pulseforge_encrypted: bool,
    pub version: u32,
    pub algorithm: String,
    pub kdf: String,
    pub iterations: u32,
    pub salt: String,
    pub iv: String,
    pub ciphertext: String,
}

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn decode_hex(s: &str) -> Result<Vec<u8>, CryptoError> {
    if !s.len().is_multiple_of(2) {
        return Err(CryptoError::InvalidEncoding);
    }
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for chunk in bytes.as_chunks::<2>().0 {
        let hi = (chunk[0] as char)
            .to_digit(16)
            .ok_or(CryptoError::InvalidEncoding)?;
        let lo = (chunk[1] as char)
            .to_digit(16)
            .ok_or(CryptoError::InvalidEncoding)?;
        out.push(((hi << 4) | lo) as u8);
    }
    Ok(out)
}

fn derive_key(passphrase: &str, salt: &[u8], iterations: u32) -> [u8; 32] {
    let mut key = [0u8; 32];
    pbkdf2_hmac::<Sha256>(passphrase.as_bytes(), salt, iterations, &mut key);
    key
}

/// Encrypts `plaintext` with AES-256-GCM using a 32-byte key derived via
/// PBKDF2-HMAC-SHA256 (100,000 iterations), a random 16-byte salt, and a random 12-byte nonce.
pub fn encrypt_backup(
    plaintext: &[u8],
    passphrase: &str,
) -> Result<EncryptedBackupEnvelope, CryptoError> {
    if passphrase.is_empty() {
        return Err(CryptoError::EmptyPassphrase);
    }

    let mut salt = [0u8; SALT_LEN_BYTES];
    let mut iv = [0u8; NONCE_LEN_BYTES];
    let mut rng = rand::thread_rng();
    rng.fill_bytes(&mut salt);
    rng.fill_bytes(&mut iv);

    let key = derive_key(passphrase, &salt, PBKDF2_ITERATIONS);
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| CryptoError::EncryptionFailed)?;
    let nonce = Nonce::from_slice(&iv);
    let ciphertext_bytes = cipher
        .encrypt(nonce, plaintext)
        .map_err(|_| CryptoError::EncryptionFailed)?;

    Ok(EncryptedBackupEnvelope {
        pulseforge_encrypted: true,
        version: BACKUP_ENVELOPE_VERSION,
        algorithm: BACKUP_ALGORITHM.to_string(),
        kdf: BACKUP_KDF.to_string(),
        iterations: PBKDF2_ITERATIONS,
        salt: encode_hex(&salt),
        iv: encode_hex(&iv),
        ciphertext: BASE64.encode(ciphertext_bytes),
    })
}

/// Decrypts an [`EncryptedBackupEnvelope`] back to plaintext bytes.
pub fn decrypt_backup(
    envelope: &EncryptedBackupEnvelope,
    passphrase: &str,
) -> Result<Vec<u8>, CryptoError> {
    if passphrase.is_empty() {
        return Err(CryptoError::EmptyPassphrase);
    }
    if !envelope.pulseforge_encrypted {
        return Err(CryptoError::InvalidEnvelope("pulseforge_encrypted is false"));
    }
    if envelope.algorithm != BACKUP_ALGORITHM {
        return Err(CryptoError::InvalidEnvelope("unsupported algorithm"));
    }
    if envelope.kdf != BACKUP_KDF {
        return Err(CryptoError::InvalidEnvelope("unsupported kdf"));
    }
    if envelope.iterations < PBKDF2_ITERATIONS {
        return Err(CryptoError::InvalidEnvelope("iterations below minimum"));
    }

    let salt = decode_hex(&envelope.salt)?;
    if salt.len() != SALT_LEN_BYTES {
        return Err(CryptoError::InvalidEnvelope("salt must be 16 bytes"));
    }
    let iv = decode_hex(&envelope.iv)?;
    if iv.len() != NONCE_LEN_BYTES {
        return Err(CryptoError::InvalidEnvelope("iv must be 12 bytes"));
    }
    let ciphertext = BASE64
        .decode(&envelope.ciphertext)
        .map_err(|_| CryptoError::InvalidEncoding)?;

    let key = derive_key(passphrase, &salt, envelope.iterations);
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| CryptoError::DecryptionFailed)?;
    let nonce = Nonce::from_slice(&iv);

    cipher
        .decrypt(nonce, ciphertext.as_ref())
        .map_err(|_| CryptoError::DecryptionFailed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encrypt_decrypt_roundtrip_and_envelope_contract() {
        let payload = br#"{"subjects":[{"id":"sub-1","name":"Algorithms"}]}"#;
        let env = encrypt_backup(payload, "correct-horse-battery-staple").unwrap();

        assert!(env.pulseforge_encrypted);
        assert_eq!(env.version, 1);
        assert_eq!(env.algorithm, "AES-256-GCM");
        assert_eq!(env.kdf, "PBKDF2-SHA256");
        assert_eq!(env.iterations, 100_000);
        assert_eq!(env.salt.len(), 32);
        assert_eq!(env.iv.len(), 24);

        let decrypted = decrypt_backup(&env, "correct-horse-battery-staple").unwrap();
        assert_eq!(decrypted, payload);
    }

    #[test]
    fn wrong_passphrase_and_tampered_ciphertext_fail() {
        let env = encrypt_backup(b"secret study data", "pass-1").unwrap();
        assert_eq!(
            decrypt_backup(&env, "wrong-pass"),
            Err(CryptoError::DecryptionFailed)
        );

        let mut tampered = env.clone();
        let mut raw = BASE64.decode(&tampered.ciphertext).unwrap();
        raw[0] ^= 0xff;
        tampered.ciphertext = BASE64.encode(raw);
        assert_eq!(
            decrypt_backup(&tampered, "pass-1"),
            Err(CryptoError::DecryptionFailed)
        );
    }

    #[test]
    fn empty_passphrase_and_random_salts_rejected_or_unique() {
        assert_eq!(
            encrypt_backup(b"data", ""),
            Err(CryptoError::EmptyPassphrase)
        );
        let e1 = encrypt_backup(b"same", "pass").unwrap();
        let e2 = encrypt_backup(b"same", "pass").unwrap();
        assert_ne!(e1.salt, e2.salt);
        assert_ne!(e1.iv, e2.iv);
        assert_ne!(e1.ciphertext, e2.ciphertext);
    }
}
