use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    routing::{delete, get, post},
    Json, Router,
};
use rand::RngCore;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone)]
struct AppState {
    db: Arc<Mutex<Connection>>,
}

#[derive(Deserialize)]
struct AuthRequest {
    email: String,
    password: String,
    #[serde(default)]
    device_name: String,
}

#[derive(Serialize)]
struct AuthResponse {
    token: String,
}

#[derive(Serialize)]
struct ErrorResponse {
    error: String,
}

#[derive(Serialize)]
struct DeviceInfo {
    id: i64,
    device_name: String,
    last_seen: i64,
}

#[derive(Serialize)]
struct AccountMeResponse {
    email: String,
    sync_version: i64,
    devices: Vec<DeviceInfo>,
}

#[derive(Deserialize, Serialize)]
struct EncryptedBlob {
    version: u8,
    salt_b64: String,
    nonce_b64: String,
    ciphertext_b64: String,
}

fn now_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

fn gen_token() -> String {
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn hash_token(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn err_resp(status: StatusCode, msg: &str) -> (StatusCode, Json<ErrorResponse>) {
    (
        status,
        Json(ErrorResponse {
            error: msg.to_string(),
        }),
    )
}

fn init_db(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS users (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            email TEXT UNIQUE NOT NULL,
            password_hash TEXT NOT NULL,
            created_at INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS devices (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            user_id INTEGER NOT NULL,
            device_name TEXT NOT NULL,
            token_hash TEXT UNIQUE NOT NULL,
            last_seen INTEGER NOT NULL,
            FOREIGN KEY(user_id) REFERENCES users(id) ON DELETE CASCADE
        );
        CREATE TABLE IF NOT EXISTS sync_blobs (
            user_id INTEGER PRIMARY KEY,
            blob_json TEXT NOT NULL,
            sync_version INTEGER NOT NULL DEFAULT 1,
            updated_at INTEGER NOT NULL,
            FOREIGN KEY(user_id) REFERENCES users(id) ON DELETE CASCADE
        );",
    )
}

fn authenticate(headers: &HeaderMap, db: &Mutex<Connection>) -> Result<(i64, String), (StatusCode, Json<ErrorResponse>)> {
    let auth = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let Some(token) = auth.strip_prefix("Bearer ") else {
        return Err(err_resp(StatusCode::UNAUTHORIZED, "Missing bearer token"));
    };
    let t_hash = hash_token(token);
    let conn = db.lock().map_err(|_| err_resp(StatusCode::INTERNAL_SERVER_ERROR, "DB lock"))?;
    let mut stmt = conn
        .prepare(
            "SELECT u.id, u.email FROM devices d
             JOIN users u ON d.user_id = u.id
             WHERE d.token_hash = ?1",
        )
        .map_err(|_| err_resp(StatusCode::INTERNAL_SERVER_ERROR, "DB error"))?;
    let res = stmt
        .query_row(params![t_hash], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)))
        .map_err(|_| err_resp(StatusCode::UNAUTHORIZED, "Invalid or expired token"))?;
    let _ = conn.execute(
        "UPDATE devices SET last_seen = ?1 WHERE token_hash = ?2",
        params![now_ts(), t_hash],
    );
    Ok(res)
}

async fn register(
    State(state): State<AppState>,
    Json(req): Json<AuthRequest>,
) -> Result<Json<AuthResponse>, (StatusCode, Json<ErrorResponse>)> {
    let email = req.email.trim().to_ascii_lowercase();
    if !email.contains('@') || req.password.len() < 4 {
        return Err(err_resp(StatusCode::BAD_REQUEST, "Invalid email or short password"));
    }
    let salt = SaltString::generate(&mut rand::thread_rng());
    let ph = Argon2::default()
        .hash_password(req.password.as_bytes(), &salt)
        .map_err(|_| err_resp(StatusCode::INTERNAL_SERVER_ERROR, "Hash error"))?
        .to_string();

    let token = gen_token();
    let t_hash = hash_token(&token);
    let device_name = if req.device_name.trim().is_empty() {
        "Sen-Device".to_string()
    } else {
        req.device_name.trim().to_string()
    };

    let conn = state.db.lock().map_err(|_| err_resp(StatusCode::INTERNAL_SERVER_ERROR, "DB lock"))?;
    if conn
        .execute(
            "INSERT INTO users (email, password_hash, created_at) VALUES (?1, ?2, ?3)",
            params![email, ph, now_ts()],
        )
        .is_err()
    {
        return Err(err_resp(StatusCode::CONFLICT, "Account already exists"));
    }
    let user_id = conn.last_insert_rowid();
    conn.execute(
        "INSERT INTO devices (user_id, device_name, token_hash, last_seen) VALUES (?1, ?2, ?3, ?4)",
        params![user_id, device_name, t_hash, now_ts()],
    )
    .map_err(|_| err_resp(StatusCode::INTERNAL_SERVER_ERROR, "Failed to register device"))?;

    Ok(Json(AuthResponse { token }))
}

async fn login(
    State(state): State<AppState>,
    Json(req): Json<AuthRequest>,
) -> Result<Json<AuthResponse>, (StatusCode, Json<ErrorResponse>)> {
    let email = req.email.trim().to_ascii_lowercase();
    let conn = state.db.lock().map_err(|_| err_resp(StatusCode::INTERNAL_SERVER_ERROR, "DB lock"))?;
    let (user_id, ph): (i64, String) = conn
        .query_row(
            "SELECT id, password_hash FROM users WHERE email = ?1",
            params![email],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| err_resp(StatusCode::UNAUTHORIZED, "Invalid email or password"))?;

    let parsed = PasswordHash::new(&ph)
        .map_err(|_| err_resp(StatusCode::INTERNAL_SERVER_ERROR, "Stored hash invalid"))?;
    Argon2::default()
        .verify_password(req.password.as_bytes(), &parsed)
        .map_err(|_| err_resp(StatusCode::UNAUTHORIZED, "Invalid email or password"))?;

    let token = gen_token();
    let t_hash = hash_token(&token);
    let device_name = if req.device_name.trim().is_empty() {
        "Sen-Device".to_string()
    } else {
        req.device_name.trim().to_string()
    };
    conn.execute(
        "INSERT INTO devices (user_id, device_name, token_hash, last_seen) VALUES (?1, ?2, ?3, ?4)",
        params![user_id, device_name, t_hash, now_ts()],
    )
    .map_err(|_| err_resp(StatusCode::INTERNAL_SERVER_ERROR, "Device creation failed"))?;

    Ok(Json(AuthResponse { token }))
}

async fn account_me(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<AccountMeResponse>, (StatusCode, Json<ErrorResponse>)> {
    let (user_id, email) = authenticate(&headers, &state.db)?;
    let conn = state.db.lock().map_err(|_| err_resp(StatusCode::INTERNAL_SERVER_ERROR, "DB lock"))?;
    let sync_version: i64 = conn
        .query_row(
            "SELECT sync_version FROM sync_blobs WHERE user_id = ?1",
            params![user_id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let mut stmt = conn
        .prepare("SELECT id, device_name, last_seen FROM devices WHERE user_id = ?1 ORDER BY last_seen DESC")
        .map_err(|_| err_resp(StatusCode::INTERNAL_SERVER_ERROR, "DB error"))?;
    let devices = stmt
        .query_map(params![user_id], |r| {
            Ok(DeviceInfo {
                id: r.get(0)?,
                device_name: r.get(1)?,
                last_seen: r.get(2)?,
            })
        })
        .map_err(|_| err_resp(StatusCode::INTERNAL_SERVER_ERROR, "DB error"))?
        .filter_map(Result::ok)
        .collect();

    Ok(Json(AccountMeResponse {
        email,
        sync_version,
        devices,
    }))
}

async fn revoke_device(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(device_id): Path<i64>,
) -> Result<StatusCode, (StatusCode, Json<ErrorResponse>)> {
    let (user_id, _) = authenticate(&headers, &state.db)?;
    let conn = state.db.lock().map_err(|_| err_resp(StatusCode::INTERNAL_SERVER_ERROR, "DB lock"))?;
    conn.execute(
        "DELETE FROM devices WHERE id = ?1 AND user_id = ?2",
        params![device_id, user_id],
    )
    .map_err(|_| err_resp(StatusCode::INTERNAL_SERVER_ERROR, "DB error"))?;
    Ok(StatusCode::NO_CONTENT)
}

async fn push_sync(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(blob): Json<EncryptedBlob>,
) -> Result<StatusCode, (StatusCode, Json<ErrorResponse>)> {
    let (user_id, _) = authenticate(&headers, &state.db)?;
    let blob_json = serde_json::to_string(&blob)
        .map_err(|_| err_resp(StatusCode::BAD_REQUEST, "Invalid blob"))?;
    let conn = state.db.lock().map_err(|_| err_resp(StatusCode::INTERNAL_SERVER_ERROR, "DB lock"))?;
    conn.execute(
        "INSERT INTO sync_blobs (user_id, blob_json, sync_version, updated_at)
         VALUES (?1, ?2, 1, ?3)
         ON CONFLICT(user_id) DO UPDATE SET
           blob_json = excluded.blob_json,
           sync_version = sync_blobs.sync_version + 1,
           updated_at = excluded.updated_at",
        params![user_id, blob_json, now_ts()],
    )
    .map_err(|_| err_resp(StatusCode::INTERNAL_SERVER_ERROR, "Failed to store sync blob"))?;
    Ok(StatusCode::OK)
}

async fn pull_sync(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<EncryptedBlob>, (StatusCode, Json<ErrorResponse>)> {
    let (user_id, _) = authenticate(&headers, &state.db)?;
    let conn = state.db.lock().map_err(|_| err_resp(StatusCode::INTERNAL_SERVER_ERROR, "DB lock"))?;
    let raw: String = conn
        .query_row(
            "SELECT blob_json FROM sync_blobs WHERE user_id = ?1",
            params![user_id],
            |r| r.get(0),
        )
        .map_err(|_| err_resp(StatusCode::NOT_FOUND, "No sync data yet"))?;
    let blob: EncryptedBlob = serde_json::from_str(&raw)
        .map_err(|_| err_resp(StatusCode::INTERNAL_SERVER_ERROR, "Corrupted blob"))?;
    Ok(Json(blob))
}

#[tokio::main]
async fn main() {
    let db_path = std::env::var("SEN_SYNC_DB").unwrap_or_else(|_| "sen_sync.db".to_string());
    let conn = Connection::open(&db_path).expect("Failed to open SQLite database");
    init_db(&conn).expect("Failed to initialize database schema");

    let state = AppState {
        db: Arc::new(Mutex::new(conn)),
    };

    let app = Router::new()
        .route("/api/auth/register", post(register))
        .route("/api/auth/login", post(login))
        .route("/api/account/me", get(account_me))
        .route("/api/account/devices/{id}", delete(revoke_device))
        .route("/api/sync/push", post(push_sync))
        .route("/api/sync/pull", get(pull_sync))
        .with_state(state);

    let addr = std::env::var("SEN_SYNC_ADDR").unwrap_or_else(|_| "127.0.0.1:8787".to_string());
    println!("Sen Sync Server (axum + SQLite + Argon2id) listening on http://{addr}");
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .expect("Failed to bind address");
    axum::serve(listener, app).await.expect("Server error");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_db_init_and_token_hash() {
        let conn = Connection::open_in_memory().unwrap();
        init_db(&conn).unwrap();
        let t = gen_token();
        assert_eq!(t.len(), 64);
        assert_eq!(hash_token(&t).len(), 64);
    }
}
