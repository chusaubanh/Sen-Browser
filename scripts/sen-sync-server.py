"""Lightweight self-hosted Sen Sync Server (E2EE blob storage).
Run: python scripts/sen-sync-server.py
"""
import hashlib
import json
import os
import secrets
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


class SenSyncHandler(BaseHTTPRequestHandler):
    def _json(self, code, obj):
        body = json.dumps(obj).encode("utf-8")
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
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
            blob = self._read_json()
            blob_path = os.path.join(DATA_DIR, hashlib.sha256(email.encode()).hexdigest() + ".json")
            with open(blob_path, "w", encoding="utf-8") as f:
                json.dump(blob, f)
            return self._json(200, {"ok": True})

        self._json(404, {"error": "Not found"})

    def do_GET(self):
        if self.path == "/api/sync/pull":
            email = self._auth_email()
            if not email:
                return self._json(401, {"error": "Unauthorized"})
            blob_path = os.path.join(DATA_DIR, hashlib.sha256(email.encode()).hexdigest() + ".json")
            if not os.path.exists(blob_path):
                return self._json(404, {"error": "No sync data yet"})
            with open(blob_path, "r", encoding="utf-8") as f:
                return self._json(200, json.load(f))
        self._json(404, {"error": "Not found"})


if __name__ == "__main__":
    print("Sen Sync Server listening on http://127.0.0.1:8787")
    HTTPServer(("127.0.0.1", 8787), SenSyncHandler).serve_forever()
