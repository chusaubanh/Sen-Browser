use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use pbkdf2::pbkdf2_hmac;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::path::PathBuf;

use crate::features::settings::BrowserSettings;

const PBKDF2_ROUNDS: u32 = 100_000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SavedCredential {
    pub name: String,
    pub url: String,
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Bookmark {
    pub title: String,
    pub url: String,
    pub folder: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VaultData {
    pub credentials: Vec<SavedCredential>,
    pub bookmarks: Vec<Bookmark>,
    pub settings: Option<BrowserSettings>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EncryptedBlob {
    pub version: u8,
    pub salt_b64: String,
    pub nonce_b64: String,
    pub ciphertext_b64: String,
}

fn derive_key(passphrase: &str, salt: &[u8]) -> [u8; 32] {
    let mut key = [0u8; 32];
    pbkdf2_hmac::<Sha256>(passphrase.as_bytes(), salt, PBKDF2_ROUNDS, &mut key);
    key
}

pub fn encrypt_vault(data: &VaultData, passphrase: &str) -> Result<EncryptedBlob, String> {
    if passphrase.is_empty() {
        return Err("Passphrase cannot be empty".to_string());
    }
    let json = serde_json::to_vec(data).map_err(|e| e.to_string())?;
    let mut salt = [0u8; 16];
    let mut nonce_bytes = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut salt);
    rand::thread_rng().fill_bytes(&mut nonce_bytes);

    let key = derive_key(passphrase, &salt);
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| e.to_string())?;
    let nonce = Nonce::from_slice(&nonce_bytes);
    let ciphertext = cipher
        .encrypt(nonce, json.as_ref())
        .map_err(|_| "Encryption failed".to_string())?;

    Ok(EncryptedBlob {
        version: 1,
        salt_b64: B64.encode(salt),
        nonce_b64: B64.encode(nonce_bytes),
        ciphertext_b64: B64.encode(ciphertext),
    })
}

pub fn decrypt_vault(blob: &EncryptedBlob, passphrase: &str) -> Result<VaultData, String> {
    let salt = B64.decode(&blob.salt_b64).map_err(|e| e.to_string())?;
    let nonce_bytes = B64.decode(&blob.nonce_b64).map_err(|e| e.to_string())?;
    let ciphertext = B64.decode(&blob.ciphertext_b64).map_err(|e| e.to_string())?;

    let key = derive_key(passphrase, &salt);
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| e.to_string())?;
    let nonce = Nonce::from_slice(&nonce_bytes);
    let plaintext = cipher
        .decrypt(nonce, ciphertext.as_ref())
        .map_err(|_| "Wrong passphrase or corrupted sync data".to_string())?;

    serde_json::from_slice(&plaintext).map_err(|e| e.to_string())
}

impl VaultData {
    pub fn vault_path() -> PathBuf {
        if let Ok(appdata) = std::env::var("APPDATA") {
            let dir = PathBuf::from(appdata).join("SenBrowser");
            let _ = std::fs::create_dir_all(&dir);
            return dir.join("vault.sen");
        }
        PathBuf::from("sen-vault.sen")
    }

    pub fn merge(&mut self, other: VaultData) -> (usize, usize) {
        let mut added_creds = 0;
        for c in other.credentials {
            let exists = self
                .credentials
                .iter()
                .any(|x| x.url == c.url && x.username == c.username);
            if !exists {
                self.credentials.push(c);
                added_creds += 1;
            }
        }
        let mut added_bm = 0;
        for b in other.bookmarks {
            if !self.bookmarks.iter().any(|x| x.url == b.url) {
                self.bookmarks.push(b);
                added_bm += 1;
            }
        }
        (added_creds, added_bm)
    }

    pub fn save_encrypted(&self, passphrase: &str) -> Result<(), String> {
        let blob = encrypt_vault(self, passphrase)?;
        let json = serde_json::to_string_pretty(&blob).map_err(|e| e.to_string())?;
        std::fs::write(Self::vault_path(), json).map_err(|e| e.to_string())
    }

    #[allow(dead_code)]
    pub fn load_encrypted(passphrase: &str) -> Result<Self, String> {
        let raw = std::fs::read_to_string(Self::vault_path()).map_err(|e| e.to_string())?;
        let blob: EncryptedBlob = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        decrypt_vault(&blob, passphrase)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_vault_encrypt_decrypt_roundtrip() {
        let mut vault = VaultData::default();
        vault.credentials.push(SavedCredential {
            name: "GitHub".into(),
            url: "https://github.com".into(),
            username: "sen_user".into(),
            password: "s3cr3t-password".into(),
        });
        vault.bookmarks.push(Bookmark {
            title: "Rust".into(),
            url: "https://www.rust-lang.org".into(),
            folder: "Dev".into(),
        });

        let blob = encrypt_vault(&vault, "master-pass-123").unwrap();
        let restored = decrypt_vault(&blob, "master-pass-123").unwrap();
        assert_eq!(restored.credentials, vault.credentials);
        assert_eq!(restored.bookmarks, vault.bookmarks);
        assert!(decrypt_vault(&blob, "wrong-pass").is_err());
    }
}
