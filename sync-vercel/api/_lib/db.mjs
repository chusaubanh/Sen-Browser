import { neon } from "@neondatabase/serverless";
import { createHash, randomBytes, scrypt, timingSafeEqual } from "node:crypto";
import { promisify } from "node:util";

const scryptAsync = promisify(scrypt);

let schemaReady = false;

export function getSql() {
  const url = process.env.DATABASE_URL || process.env.POSTGRES_URL;
  if (!url) {
    throw new Error("Missing DATABASE_URL / POSTGRES_URL environment variable");
  }
  return neon(url);
}

export async function ensureSchema(sql) {
  if (schemaReady) return;
  await sql`
    CREATE TABLE IF NOT EXISTS users (
      id BIGSERIAL PRIMARY KEY,
      email TEXT UNIQUE NOT NULL,
      password_hash TEXT NOT NULL,
      created_at BIGINT NOT NULL
    )
  `;
  await sql`
    CREATE TABLE IF NOT EXISTS devices (
      id BIGSERIAL PRIMARY KEY,
      user_id BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
      device_name TEXT NOT NULL,
      token_hash TEXT UNIQUE NOT NULL,
      last_seen BIGINT NOT NULL
    )
  `;
  await sql`
    CREATE TABLE IF NOT EXISTS sync_blobs (
      user_id BIGINT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
      blob_json TEXT NOT NULL,
      sync_version BIGINT NOT NULL DEFAULT 1,
      updated_at BIGINT NOT NULL
    )
  `;
  schemaReady = true;
}

export function nowTs() {
  return Math.floor(Date.now() / 1000);
}

export async function hashPassword(password) {
  const salt = randomBytes(16).toString("hex");
  const derived = await scryptAsync(password, salt, 64);
  return `scrypt$${salt}$${Buffer.from(derived).toString("hex")}`;
}

export async function verifyPassword(password, stored) {
  const parts = String(stored || "").split("$");
  if (parts.length !== 3 || parts[0] !== "scrypt") return false;
  const [, salt, hexHash] = parts;
  const derived = Buffer.from(await scryptAsync(password, salt, 64));
  const expected = Buffer.from(hexHash, "hex");
  if (derived.length !== expected.length) return false;
  return timingSafeEqual(derived, expected);
}

export function genToken() {
  return randomBytes(32).toString("hex");
}

export function hashToken(token) {
  return createHash("sha256").update(token).digest("hex");
}

export function errJson(res, status, error) {
  return res.status(status).json({ error });
}

export async function authenticate(req, sql) {
  const auth = req.headers.authorization || req.headers.Authorization || "";
  const token = auth.startsWith("Bearer ") ? auth.slice(7).trim() : "";
  if (!token) return null;
  const tHash = hashToken(token);
  const rows = await sql`
    SELECT u.id, u.email
    FROM devices d
    JOIN users u ON u.id = d.user_id
    WHERE d.token_hash = ${tHash}
    LIMIT 1
  `;
  if (!rows.length) return null;
  const user = rows[0];
  await sql`UPDATE devices SET last_seen = ${nowTs()} WHERE token_hash = ${tHash}`;
  return { userId: Number(user.id), email: user.email };
}

export function cleanDeviceName(raw) {
  const s = String(raw || "").trim();
  return s || "Sen-Device";
}
