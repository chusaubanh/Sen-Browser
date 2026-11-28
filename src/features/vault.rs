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
use std::{fs, io::Write, os::windows::fs::OpenOptionsExt, path::Path};

use crate::features::{session::DeviceSession, settings::BrowserSettings};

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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tab_sessions: Vec<DeviceSession>,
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
    if blob.version != 1 {
        return Err("Unsupported vault version".to_string());
    }
    let salt = B64.decode(&blob.salt_b64).map_err(|e| e.to_string())?;
    let nonce_bytes = B64.decode(&blob.nonce_b64).map_err(|e| e.to_string())?;
    let ciphertext = B64.decode(&blob.ciphertext_b64).map_err(|e| e.to_string())?;
    if salt.len() != 16 || nonce_bytes.len() != 12 {
        return Err("Invalid encrypted vault parameters".to_string());
    }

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

    pub fn open(passphrase: &str) -> Result<Self, String> {
        Self::read_or_new(&Self::vault_path(), passphrase)
    }

    fn read_or_new(path: &Path, passphrase: &str) -> Result<Self, String> {
        if passphrase.is_empty() {
            return Err("Enter your vault passphrase".to_string());
        }
        match fs::read(path) {
            Ok(raw) => {
                let blob: EncryptedBlob = serde_json::from_slice(&raw)
                    .map_err(|e| format!("Cannot read encrypted vault: {e}"))?;
                decrypt_vault(&blob, passphrase)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("Cannot read vault: {e}")),
        }
    }

    pub fn merge_encrypted(
        passphrase: &str,
        incoming: Self,
    ) -> Result<(Self, (usize, usize)), String> {
        Self::merge_at(&Self::vault_path(), passphrase, incoming)
    }

    fn merge_at(
        path: &Path,
        passphrase: &str,
        incoming: Self,
    ) -> Result<(Self, (usize, usize)), String> {
        // Deny sharing on the lock file for the duration of the read/merge/write.
        let _lock = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(path.with_extension("lock"))
            .map_err(|e| format!("Cannot lock vault: {e}"))?;
        let mut vault = Self::read_or_new(path, passphrase)?;
        let counts = vault.merge(incoming);
        let blob = encrypt_vault(&vault, passphrase)?;
        write_encrypted_file(path, &blob)?;
        Ok((vault, counts))
    }
}

pub fn write_encrypted_file(path: &Path, blob: &EncryptedBlob) -> Result<(), String> {
    let json = serde_json::to_vec_pretty(blob).map_err(|e| e.to_string())?;
    write_atomic(path, &json).map_err(|e| format!("Cannot save encrypted file: {e}"))
}

pub(crate) fn write_atomic(path: &Path, data: &[u8]) -> Result<(), String> {
    let temp_path = path.with_extension(format!("{:032x}.tmp", rand::random::<u128>()));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp_path)
        .map_err(|e| e.to_string())?;
    let result = file.write_all(data).and_then(|()| file.sync_all());
    drop(file);
    let result = result.and_then(|()| fs::rename(&temp_path, path));
    if result.is_err() {
        let _ = fs::remove_file(&temp_path);
    }
    result.map_err(|e| e.to_string())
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

    #[test]
    fn rejects_invalid_blob_parameters() {
        let mut blob = EncryptedBlob {
            version: 1,
            salt_b64: B64.encode([0; 16]),
            nonce_b64: B64.encode([0; 11]),
            ciphertext_b64: String::new(),
        };
        assert!(decrypt_vault(&blob, "test").is_err());
        blob.version = 2;
        assert_eq!(decrypt_vault(&blob, "test").unwrap_err(), "Unsupported vault version");
    }

    #[test]
    fn merge_preserves_saved_vault_and_rejects_wrong_passphrase() {
        let dir = std::env::temp_dir().join(format!("sen-vault-test-{:032x}", rand::random::<u128>()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("vault.sen");
        let bookmark = |name: &str| VaultData {
            bookmarks: vec![Bookmark {
                title: name.into(),
                url: format!("https://{name}.example"),
                folder: String::new(),
            }],
            ..Default::default()
        };
        VaultData::merge_at(&path, "vault-pass", bookmark("first")).unwrap();
        let before = fs::read(&path).unwrap();
        assert!(VaultData::merge_at(&path, "wrong-pass", bookmark("ignored")).is_err());
        assert_eq!(fs::read(&path).unwrap(), before);
        VaultData::merge_at(&path, "vault-pass", bookmark("second")).unwrap();
        let data = VaultData::read_or_new(&path, "vault-pass").unwrap();
        let titles: Vec<_> = data.bookmarks.iter().map(|item| item.title.as_str()).collect();
        assert_eq!(titles, ["first", "second"]);
        fs::remove_file(path).unwrap();
        fs::remove_file(dir.join("vault.lock")).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
