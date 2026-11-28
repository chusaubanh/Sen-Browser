"""Lightweight self-hosted Sen Sync Server (E2EE blob storage).
Run: python scripts/sen-sync-server.py
"""
import hashlib
import json
import os
import secrets
import tempfile
from http.server import BaseHTTPRequestHandler, HTTPServer

DATA_DIR = os.path.join(os.path.dirname(__file__), "..", "sync_data")
os.makedirs(DATA_DIR, exist_ok=True)
USERS_FILE = os.path.join(DATA_DIR, "users.json")


def load_users():
    if os.path.exists(USERS_FILE):
        with open(USERS_FILE, "r", encoding="utf-8") as f:
            return json.load(f)
    return {}


def save_users(users):
    with open(USERS_FILE, "w", encoding="utf-8") as f:
        json.dump(users, f, indent=2)


def hash_pw(pw, salt):
    return hashlib.pbkdf2_hmac("sha256", pw.encode(), salt.encode(), 100_000).hex()


def read_sync_blob(path):
    try:
        with open(path, "r", encoding="utf-8") as f:
            data = json.load(f)
    except FileNotFoundError:
        return 0, None
    if "sync_version" in data and "blob" in data:
        return data["sync_version"], data["blob"]
    return 1, data


def save_sync_blob(path, version, blob):
    with tempfile.NamedTemporaryFile(
        mode="w", encoding="utf-8", dir=DATA_DIR, delete=False
    ) as f:
        temporary_path = f.name
    try:
        with open(temporary_path, "w", encoding="utf-8") as f:
            json.dump({"sync_version": version, "blob": blob}, f)
            f.flush()
            os.fsync(f.fileno())
        os.replace(temporary_path, path)
    finally:
        if os.path.exists(temporary_path):
            os.unlink(temporary_path)


class SenSyncHandler(BaseHTTPRequestHandler):
    def _json(self, code, obj, version=None):
        body = json.dumps(obj).encode("utf-8")
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        if version is not None:
            self.send_header("ETag", f'"{version}"')
            self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(body)

    def _read_json(self):
        length = int(self.headers.get("Content-Length", "0"))
        return json.loads(self.rfile.read(length).decode("utf-8"))

    def _auth_email(self):
        auth = self.headers.get("Authorization", "")
        if not auth.startswith("Bearer "):
            return None
        token = auth[7:]
        users = load_users()
        for email, u in users.items():
            if u.get("token") == token:
                return email
        return None

    def do_POST(self):
        users = load_users()
        if self.path == "/api/auth/register":
            data = self._read_json()
            email = data.get("email", "").strip().lower()
            pw = data.get("password", "")
            if not email or not pw:
                return self._json(400, {"error": "Missing email or password"})
            if email in users:
                return self._json(409, {"error": "Account already exists"})
            salt = secrets.token_hex(16)
            token = secrets.token_urlsafe(32)
            users[email] = {"salt": salt, "hash": hash_pw(pw, salt), "token": token}
            save_users(users)
            return self._json(200, {"token": token})

        if self.path == "/api/auth/login":
            data = self._read_json()
            email = data.get("email", "").strip().lower()
            pw = data.get("password", "")
            u = users.get(email)
            if not u or u["hash"] != hash_pw(pw, u["salt"]):
                return self._json(401, {"error": "Invalid credentials"})
            token = secrets.token_urlsafe(32)
            u["token"] = token
            save_users(users)
            return self._json(200, {"token": token})

        if self.path == "/api/sync/push":
            email = self._auth_email()
            if not email:
                return self._json(401, {"error": "Unauthorized"})
            expected = self.headers.get("If-Match")
            if expected is None:
                return self._json(428, {"error": "Update the client to send the sync version"})
            blob_path = os.path.join(DATA_DIR, hashlib.sha256(email.encode()).hexdigest() + ".json")
            version, _ = read_sync_blob(blob_path)
            if expected != f'"{version}"':
                return self._json(412, {"error": "Sync changed on another device. Retry to merge the latest data."})
            blob = self._read_json()
            save_sync_blob(blob_path, version + 1, blob)
            return self._json(200, {"ok": True})

        self._json(404, {"error": "Not found"})

    def do_GET(self):
        if self.path == "/api/sync/pull":
            email = self._auth_email()
            if not email:
                return self._json(401, {"error": "Unauthorized"})
            blob_path = os.path.join(DATA_DIR, hashlib.sha256(email.encode()).hexdigest() + ".json")
            version, blob = read_sync_blob(blob_path)
            if blob is None:
                return self._json(404, {"error": "No sync data yet"}, version=0)
            return self._json(200, blob, version=version)
        self._json(404, {"error": "Not found"})


if __name__ == "__main__":
    print("Sen Sync Server listening on http://127.0.0.1:8787")
    HTTPServer(("127.0.0.1", 8787), SenSyncHandler).serve_forever()
