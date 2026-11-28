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
    #[serde(default)]
    pub settings_version: Option<i64>,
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

fn http_agent(url: &str) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(5))
        .redirects(0)
        .try_proxy_from_env(!url.starts_with("http://"))
        .build()
}

fn remote_base(raw: &str) -> Result<String, String> {
    let parsed = url::Url::parse(raw.trim()).map_err(|_| "Enter a valid Sync Server URL".to_string())?;
    let loopback = match parsed.host() {
        Some(url::Host::Domain(host)) => host == "localhost",
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    };
    let https_or_loopback = parsed.scheme() == "https" || (parsed.scheme() == "http" && loopback);
    if !parsed.has_host() || !https_or_loopback || !parsed.username().is_empty()
        || parsed.password().is_some() || parsed.query().is_some() || parsed.fragment().is_some()
    {
        return Err("Use an HTTPS Sync Server URL. HTTP is allowed on loopback only.".to_string());
    }
    Ok(parsed.as_str().trim_end_matches('/').to_string())
}

pub fn default_server_url() -> Option<String> {
    let configured = std::env::var("SEN_SYNC_SERVER_URL").ok()
        .or_else(|| option_env!("SEN_SYNC_SERVER_URL").map(str::to_string))?;
    remote_base(&configured).ok()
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
            settings_version: None,
        };
        acct.save();
        return Ok(acct);
    }

    let base = remote_base(base)?;
    let url = format!("{base}/api/auth/register");
    let resp: AuthResponse = http_agent(&url)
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
        server_url: base,
        token: resp.token,
        device_name,
        last_synced_at: None,
        settings_version: None,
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
            settings_version: None,
        };
        acct.save();
        return Ok(acct);
    }

    let base = remote_base(base)?;
    let url = format!("{base}/api/auth/login");
    let resp: AuthResponse = http_agent(&url)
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
        server_url: base,
        token: resp.token,
        device_name,
        last_synced_at: None,
        settings_version: None,
    };
    acct.save();
    Ok(acct)
}

pub fn push_sync_blob(account: &SyncAccount, blob: &EncryptedBlob, version: i64) -> Result<(), String> {
    let url = format!("{}/api/sync/push", remote_base(&account.server_url)?);
    let response = http_agent(&url)
        .post(&url)
        .set("Authorization", &format!("Bearer {}", account.token))
        .set("If-Match", &format!("\"{version}\""))
        .send_json(blob)
        .map_err(|e| format_ureq_err("Push sync failed", e))?;
    if response.status() == 200 { return Ok(()); }
    Err(format!("Unexpected sync response: HTTP {}", response.status()))
}

pub fn pull_sync_blob(account: &SyncAccount) -> Result<(i64, Option<EncryptedBlob>), String> {
    if account.server_url == "local" || account.server_url.is_empty() {
        return Err("Local account uses .sen-sync file import, or set a Sync Server URL".to_string());
    }
    let url = format!("{}/api/sync/pull", remote_base(&account.server_url)?);
    let response = match http_agent(&url)
        .get(&url)
        .set("Authorization", &format!("Bearer {}", account.token))
        .call()
    {
        Ok(response) if response.status() == 200 => response,
        Err(ureq::Error::Status(404, response)) => response,
        Ok(response) => return Err(format!("Unexpected sync response: HTTP {}", response.status())),
        Err(e) => return Err(format_ureq_err("Pull sync failed", e)),
    };
    let version = response.header("ETag")
        .and_then(|tag| tag.strip_prefix('"')?.strip_suffix('"')?.parse::<i64>().ok())
        .filter(|&version| if response.status() == 404 { version == 0 } else { version > 0 })
        .ok_or_else(|| "Sync Server must support version checks. Update the server before syncing.".to_string())?;
    if version == 0 {
        return Ok((version, None));
    }
    let blob = response.into_json().map_err(|e| format!("Invalid sync blob: {e}"))?;
    Ok((version, Some(blob)))
}

#[cfg(test)]
mod tests {
    use super::remote_base;

    #[test]
    fn remote_sync_requires_https_and_clean_urls() {
        for url in [
            "https://sync.example.org/",
            "http://localhost:8787",
            "http://127.0.0.1:8787",
            "http://[::1]:8787",
        ] {
            assert!(remote_base(url).is_ok(), "{url}");
        }
        for url in [
            "http://sync.example.org",
            "http://localhost.example.org",
            "http://localhost@sync.example.org",
            "https://secret@sync.example.org",
            "https://sync.example.org?x=y",
            "https://sync.example.org#fragment",
            "file:///sync",
        ] {
            assert!(remote_base(url).is_err(), "{url}");
        }
    }
}
