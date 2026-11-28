use crate::features::vault::EncryptedBlob;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SyncAccount {
    pub email: String,
    pub server_url: String,
    pub token: String,
    pub device_name: String,
    pub last_synced_at: Option<String>,
}

#[derive(Serialize)]
struct AuthRequest<'a> {
    email: &'a str,
    password: &'a str,
    device_name: &'a str,
}

#[derive(Deserialize)]
struct AuthResponse {
    token: String,
}

#[derive(Deserialize)]
struct ErrorResponse {
    error: String,
}

#[derive(Serialize, Deserialize)]
struct LocalUserRecord {
    password_hash: String,
}

impl SyncAccount {
    pub fn app_dir() -> PathBuf {
        if let Ok(appdata) = std::env::var("APPDATA") {
            let dir = PathBuf::from(appdata).join("SenBrowser");
            let _ = std::fs::create_dir_all(&dir);
            return dir;
        }
        PathBuf::from(".")
    }

    pub fn account_path() -> PathBuf {
        Self::app_dir().join("account.json")
    }

    pub fn load() -> Option<Self> {
        let raw = std::fs::read_to_string(Self::account_path()).ok()?;
        serde_json::from_str(&raw).ok()
    }

    pub fn save(&self) {
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(Self::account_path(), json);
        }
    }

    pub fn clear() {
        let _ = std::fs::remove_file(Self::account_path());
    }
}

fn http_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(5))
        .build()
}

fn format_ureq_err(prefix: &str, err: ureq::Error) -> String {
    match err {
        ureq::Error::Status(code, resp) => {
            if let Ok(parsed) = resp.into_json::<ErrorResponse>() {
                return format!("{prefix}: {}", parsed.error);
            }
            format!("{prefix}: HTTP {code}")
        }
        ureq::Error::Transport(t) => format!("{prefix}: Cannot reach server ({t})"),
    }
}

fn validate_credentials(email: &str, password: &str) -> Result<String, String> {
    let clean_email = email.trim().to_ascii_lowercase();
    if !clean_email.contains('@') || clean_email.len() < 5 {
        return Err("Please enter a valid email address".to_string());
    }
    if password.len() < 4 {
        return Err("Password must be at least 4 characters".to_string());
    }
    Ok(clean_email)
}

fn hash_local_password(email: &str, password: &str) -> String {
    use pbkdf2::pbkdf2_hmac;
    use sha2::Sha256;
    let mut out = [0u8; 32];
    pbkdf2_hmac::<Sha256>(password.as_bytes(), email.as_bytes(), 50_000, &mut out);
    out.iter().map(|b| format!("{b:02x}")).collect()
}

fn local_users_path() -> PathBuf {
    SyncAccount::app_dir().join("local_accounts.json")
}

fn load_local_users() -> HashMap<String, LocalUserRecord> {
    std::fs::read_to_string(local_users_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_local_users(users: &HashMap<String, LocalUserRecord>) {
    if let Ok(json) = serde_json::to_string_pretty(users) {
        let _ = std::fs::write(local_users_path(), json);
    }
}

pub fn current_device_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "Sen-Device".to_string())
}

pub fn register_account(
    server_url: &str,
    email: &str,
    password: &str,
) -> Result<SyncAccount, String> {
    let clean_email = validate_credentials(email, password)?;
    let base = server_url.trim().trim_end_matches('/');
    let device_name = current_device_name();

    if base.is_empty() || base.eq_ignore_ascii_case("local") {
        let mut users = load_local_users();
        if users.contains_key(&clean_email) {
            return Err("Account already exists locally. Please Sign In.".to_string());
        }
        users.insert(
            clean_email.clone(),
            LocalUserRecord {
                password_hash: hash_local_password(&clean_email, password),
            },
        );
        save_local_users(&users);
        let acct = SyncAccount {
            email: clean_email,
            server_url: "local".to_string(),
            token: "local-session".to_string(),
            device_name,
            last_synced_at: None,
        };
        acct.save();
        return Ok(acct);
    }

    let url = format!("{base}/api/auth/register");
    let resp: AuthResponse = http_agent()
        .post(&url)
        .send_json(AuthRequest {
            email: &clean_email,
            password,
            device_name: &device_name,
        })
        .map_err(|e| format_ureq_err("Register failed", e))?
        .into_json()
        .map_err(|e| format!("Invalid server response: {e}"))?;

    let acct = SyncAccount {
        email: clean_email,
        server_url: base.to_string(),
        token: resp.token,
        device_name,
        last_synced_at: None,
    };
    acct.save();
    Ok(acct)
}

pub fn login_account(
    server_url: &str,
    email: &str,
    password: &str,
) -> Result<SyncAccount, String> {
    let clean_email = validate_credentials(email, password)?;
    let base = server_url.trim().trim_end_matches('/');
    let device_name = current_device_name();

    if base.is_empty() || base.eq_ignore_ascii_case("local") {
        let users = load_local_users();
        let Some(rec) = users.get(&clean_email) else {
            return Err("Account not found locally. Please Register first.".to_string());
        };
        if rec.password_hash != hash_local_password(&clean_email, password) {
            return Err("Incorrect password".to_string());
        }
        let acct = SyncAccount {
            email: clean_email,
            server_url: "local".to_string(),
            token: "local-session".to_string(),
            device_name,
            last_synced_at: None,
        };
        acct.save();
        return Ok(acct);
    }

    let url = format!("{base}/api/auth/login");
    let resp: AuthResponse = http_agent()
        .post(&url)
        .send_json(AuthRequest {
            email: &clean_email,
            password,
            device_name: &device_name,
        })
        .map_err(|e| format_ureq_err("Login failed", e))?
        .into_json()
        .map_err(|e| format!("Invalid server response: {e}"))?;

    let acct = SyncAccount {
        email: clean_email,
        server_url: base.to_string(),
        token: resp.token,
        device_name,
        last_synced_at: None,
    };
    acct.save();
    Ok(acct)
}

pub fn push_sync_blob(account: &SyncAccount, blob: &EncryptedBlob) -> Result<(), String> {
    if account.server_url == "local" || account.server_url.is_empty() {
        return Err("Local account uses .sen-sync file export, or set a Sync Server URL".to_string());
    }
    let url = format!("{}/api/sync/push", account.server_url.trim_end_matches('/'));
    http_agent()
        .post(&url)
        .set("Authorization", &format!("Bearer {}", account.token))
        .send_json(blob)
        .map_err(|e| format_ureq_err("Push sync failed", e))?;
    Ok(())
}

pub fn pull_sync_blob(account: &SyncAccount) -> Result<EncryptedBlob, String> {
    if account.server_url == "local" || account.server_url.is_empty() {
        return Err("Local account uses .sen-sync file import, or set a Sync Server URL".to_string());
    }
    let url = format!("{}/api/sync/pull", account.server_url.trim_end_matches('/'));
    http_agent()
        .get(&url)
        .set("Authorization", &format!("Bearer {}", account.token))
        .call()
        .map_err(|e| format_ureq_err("Pull sync failed", e))?
        .into_json()
        .map_err(|e| format!("Invalid sync blob: {e}"))
}
