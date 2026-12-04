import {
  cleanDeviceName,
  ensureSchema,
  errJson,
  genToken,
  getSql,
  hashPassword,
  hashToken,
  nowTs,
} from "../_lib/db.mjs";

export default async function handler(req, res) {
  if (req.method !== "POST") return errJson(res, 405, "Method not allowed");
  try {
    const { email: rawEmail, password, device_name } = req.body || {};
    const email = String(rawEmail || "").trim().toLowerCase();
    if (!email.includes("@") || email.length < 5) {
      return errJson(res, 400, "Invalid email");
    }
    if (!password || String(password).length < 4) {
      return errJson(res, 400, "Password must be at least 4 characters");
    }

    const sql = getSql();
    await ensureSchema(sql);

    const ph = await hashPassword(String(password));
    const ts = nowTs();
    const inserted = await sql`
      INSERT INTO users (email, password_hash, created_at)
      VALUES (${email}, ${ph}, ${ts})
      ON CONFLICT (email) DO NOTHING
      RETURNING id
    `;
    if (!inserted.length) {
      return errJson(res, 409, "Account already exists");
    }

    const userId = Number(inserted[0].id);
    const token = genToken();
    const tHash = hashToken(token);
    await sql`
      INSERT INTO devices (user_id, device_name, token_hash, last_seen)
      VALUES (${userId}, ${cleanDeviceName(device_name)}, ${tHash}, ${ts})
    `;

    return res.status(200).json({ token });
  } catch (e) {
    return errJson(res, 500, e.message || "Register error");
  }
}
