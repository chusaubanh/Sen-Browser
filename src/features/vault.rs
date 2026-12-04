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

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SavedCredential {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub url: String,
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub updated_at: u64,
    #[serde(default)]
    pub deleted: bool,
}

pub fn now_unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

impl SavedCredential {
    pub fn new(name: String, url: String, username: String, password: String) -> Self {
        Self {
            id: format!("{:032x}", rand::random::<u128>()),
            name,
            url,
            username,
            password,
            updated_at: now_unix_secs(),
            deleted: false,
        }
    }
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
        for mut c in other.credentials {
            if c.id.is_empty() {
                c.id = format!("{:032x}", rand::random::<u128>());
            }
            if let Some(existing) = self.credentials.iter_mut().find(|x| {
                (!x.id.is_empty() && x.id == c.id) || (x.url == c.url && x.username == c.username)
            }) {
                if c.updated_at >= existing.updated_at && (c.updated_at > 0 || !existing.deleted) {
                    let preserved_id = if existing.id.is_empty() {
                        c.id.clone()
                    } else {
                        existing.id.clone()
                    };
                    *existing = c;
                    existing.id = preserved_id;
                }
            } else {
                if !c.deleted {
                    added_creds += 1;
                }
                self.credentials.push(c);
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

    /// Gives legacy credentials a random id (updated_at untouched). Returns true if any changed.
    pub fn backfill_ids(&mut self) -> bool {
        let mut changed = false;
        for c in self.credentials.iter_mut().filter(|c| c.id.is_empty()) {
            c.id = format!("{:032x}", rand::random::<u128>());
            changed = true;
        }
        changed
    }

    pub fn soft_delete_credential(&mut self, index: usize) -> bool {
        let Some(c) = self.credentials.get_mut(index) else {
            return false;
        };
        if c.id.is_empty() {
            c.id = format!("{:032x}", rand::random::<u128>());
        }
        c.deleted = true;
        c.password.clear();
        c.updated_at = now_unix_secs();
        true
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

    pub fn save_with_passphrase(&self, passphrase: &str) -> Result<(), String> {
        let path = Self::vault_path();
        let _lock = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(path.with_extension("lock"))
            .map_err(|e| format!("Cannot lock vault: {e}"))?;
        let blob = encrypt_vault(self, passphrase)?;
        write_encrypted_file(&path, &blob)
    }
}

/// Returns saved credentials matching `page_url` (HTTPS or localhost only).
pub fn find_matching_credentials<'a>(
    creds: &'a [SavedCredential],
    page_url: &str,
) -> Vec<&'a SavedCredential> {
    let Ok(parsed) = url::Url::parse(page_url) else {
        return Vec::new();
    };
    let Some(page_host) = parsed
        .host_str()
        .map(|h| h.trim_end_matches('.').to_ascii_lowercase())
    else {
        return Vec::new();
    };
    let is_local = page_host == "localhost" || page_host == "127.0.0.1";
    let is_secure_origin = parsed.scheme() == "https" || (parsed.scheme() == "http" && is_local);
    if !is_secure_origin || page_host.is_empty() {
        return Vec::new();
    }

    creds
        .iter()
        .filter(|c| {
            if c.deleted {
                return false;
            }
            let raw = c.url.trim();
            if raw.is_empty() {
                return false;
            }
            let has_scheme = raw.contains("://");
            let normalized = if has_scheme {
                raw.to_string()
            } else {
                format!("https://{raw}")
            };
            let Ok(cu) = url::Url::parse(&normalized) else {
                return false;
            };
            let Some(ch) = cu
                .host_str()
                .map(|h| h.trim_end_matches('.').to_ascii_lowercase())
            else {
                return false;
            };
            if ch.is_empty() {
                return false;
            }
            let cred_is_local = ch == "localhost" || ch == "127.0.0.1";
            let cred_scheme_ok = cu.scheme() == "https" || (cu.scheme() == "http" && cred_is_local);
            if !cred_scheme_ok {
                return false;
            }
            if page_host == ch {
                return true;
            }
            // Only allow parent-domain suffix match when `ch` has at least two labels (never match bare TLDs like "com").
            ch.contains('.') && page_host.ends_with(&format!(".{ch}"))
        })
        .collect()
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
    fn backfill_ids_assigns_missing_ids_only() {
        let mut v = VaultData::default();
        let mut legacy = SavedCredential::new("a".into(), "https://a.com".into(), "u".into(), "p".into());
        legacy.id.clear();
        legacy.updated_at = 42;
        let keep = SavedCredential::new("b".into(), "https://b.com".into(), "u".into(), "p".into());
        let keep_id = keep.id.clone();
        v.credentials = vec![legacy, keep];
        assert!(v.backfill_ids());
        assert_eq!(v.credentials[0].id.len(), 32);
        assert_eq!(v.credentials[0].updated_at, 42);
        assert_eq!(v.credentials[1].id, keep_id);
        assert!(!v.backfill_ids());
    }

    #[test]
    fn import_with_zero_updated_at_never_overwrites_existing() {
        let mut vault = VaultData::default();
        vault.credentials.push(SavedCredential::new("a".into(), "https://a.com".into(), "u".into(), "new".into()));
        let mut tomb = SavedCredential::new("t".into(), "https://t.com".into(), "u".into(), String::new());
        tomb.deleted = true;
        vault.credentials.push(tomb);
        let mut rows = vec![
            SavedCredential::new("a".into(), "https://a.com".into(), "u".into(), "old".into()),
            SavedCredential::new("t".into(), "https://t.com".into(), "u".into(), "old".into()),
            SavedCredential::new("b".into(), "https://b.com".into(), "u".into(), "fresh".into()),
        ];
        for c in &mut rows {
            c.updated_at = 0;
        }
        let (added, _) = vault.merge(VaultData { credentials: rows, ..Default::default() });
        assert_eq!(added, 1);
        assert_eq!(vault.credentials[0].password, "new");
        assert!(vault.credentials[1].deleted && vault.credentials[1].password.is_empty());
        assert_eq!(vault.credentials[2].password, "fresh");
    }

    #[test]
    fn test_vault_encrypt_decrypt_roundtrip() {
        let mut vault = VaultData::default();
        vault.credentials.push(SavedCredential::new(
            "GitHub".into(),
            "https://github.com".into(),
            "sen_user".into(),
            "s3cr3t-password".into(),
        ));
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

    #[test]
    fn matches_credentials_only_on_secure_origins() {
        let creds = vec![
            SavedCredential::new(
                "GitHub".into(),
                "https://github.com/login".into(),
                "alice".into(),
                "secret".into(),
            ),
            SavedCredential::new(
                "Local".into(),
                "http://localhost:8080".into(),
                "dev".into(),
                "dev".into(),
            ),
            SavedCredential::new(
                "Garena".into(),
                "account.garena.com".into(),
                "player".into(),
                "pw".into(),
            ),
        ];
        assert_eq!(find_matching_credentials(&creds, "https://github.com/settings").len(), 1);
        assert_eq!(find_matching_credentials(&creds, "https://gist.github.com").len(), 1);
        assert_eq!(find_matching_credentials(&creds, "https://account.garena.com/login").len(), 1);
        assert_eq!(find_matching_credentials(&creds, "http://github.com/login").len(), 0);
        assert_eq!(find_matching_credentials(&creds, "http://localhost:8080/admin").len(), 1);
        assert_eq!(find_matching_credentials(&creds, "https://evil-github.com").len(), 0);
    }

    #[test]
    fn prop_find_matching_credentials_rejects_tld_and_insecure_counterexamples() {
        let creds = vec![
            SavedCredential::new("BareTLD".into(), "com".into(), "u1".into(), "p1".into()),
            SavedCredential::new(
                "HttpsTLD".into(),
                "https://com/login".into(),
                "u2".into(),
                "p2".into(),
            ),
            SavedCredential::new(
                "InsecureHttp".into(),
                "http://github.com/login".into(),
                "u3".into(),
                "p3".into(),
            ),
            SavedCredential::new(
                "Valid".into(),
                "github.com".into(),
                "u4".into(),
                "p4".into(),
            ),
        ];
        // Counterexamples must NOT match evil.com or insecure http:// saved credentials
        let evil = find_matching_credentials(&creds, "https://evil.com/login");
        assert!(evil.is_empty(), "TLD credential must never match evil.com");

        let gh = find_matching_credentials(&creds, "https://github.com./login");
        assert_eq!(gh.len(), 1);
        assert_eq!(gh[0].username, "u4");

        for bad_page in [
            "http://github.com/login",
            "file:///C:/test.html",
            "javascript:alert(1)",
            "sen://passwords",
            "https://localhost.evil.com/login",
        ] {
            assert!(
                find_matching_credentials(&creds, bad_page).is_empty(),
                "must not match {bad_page}"
            );
        }
    }

    #[test]
    fn prop_vault_encrypt_decrypt_roundtrip_arbitrary_inputs() {
        let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next_u64 = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for i in 0..5 {
            let mut vault = VaultData::default();
            let count = (next_u64() % 6) as usize;
            for j in 0..count {
                vault.credentials.push(SavedCredential::new(
                    format!("Site-{i}-{j}-🌸"),
                    format!(
                        "https://s{}.example.com:{}/login",
                        next_u64() % 99,
                        1000 + (next_u64() % 8000)
                    ),
                    format!("user\"'{j}\\n{}", next_u64() % 1000),
                    format!("P@ss!#</script>{}", next_u64()),
                ));
            }
            let pass = format!("master-{}-{}", i, next_u64());
            let blob = encrypt_vault(&vault, &pass).unwrap();
            let restored = decrypt_vault(&blob, &pass).unwrap();
            assert_eq!(restored.credentials, vault.credentials);
            assert!(decrypt_vault(&blob, &format!("{pass}-wrong")).is_err());
        }
    }

    #[test]
    fn prop_tombstone_merge_keeps_deleted_credentials_deleted() {
        let mut device_a = VaultData::default();
        let mut cred = SavedCredential::new(
            "GitHub".into(),
            "https://github.com".into(),
            "alice".into(),
            "pw1".into(),
        );
        cred.updated_at = 100;
        device_a.credentials.push(cred.clone());

        let mut device_b = device_a.clone();
        // Device A deletes the credential at t=200
        assert!(device_a.soft_delete_credential(0));
        device_a.credentials[0].updated_at = 200;

        // Device B merges Device A's snapshot -> must mark deleted and clear password
        device_b.merge(device_a.clone());
        assert!(device_b.credentials[0].deleted);
        assert!(device_b.credentials[0].password.is_empty());
        assert!(find_matching_credentials(&device_b.credentials, "https://github.com").is_empty());

        // Merging an older copy (t=100) must NOT resurrect the deleted credential
        let mut stale = VaultData::default();
        stale.credentials.push(cred);
        device_b.merge(stale);
        assert!(device_b.credentials[0].deleted);
    }
}
