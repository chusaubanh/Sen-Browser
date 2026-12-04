import {
  cleanDeviceName,
  ensureSchema,
  errJson,
  genToken,
  getSql,
  hashToken,
  nowTs,
  verifyPassword,
} from "../_lib/db.mjs";

export default async function handler(req, res) {
  if (req.method !== "POST") return errJson(res, 405, "Method not allowed");
  try {
    const { email: rawEmail, password, device_name } = req.body || {};
    const email = String(rawEmail || "").trim().toLowerCase();
    if (!email || !password) {
      return errJson(res, 401, "Invalid email or password");
    }

    const sql = getSql();
    await ensureSchema(sql);

    const rows = await sql`
      SELECT id, password_hash FROM users WHERE email = ${email} LIMIT 1
    `;
    if (!rows.length || !(await verifyPassword(String(password), rows[0].password_hash))) {
      return errJson(res, 401, "Invalid email or password");
    }

    const userId = Number(rows[0].id);
    const token = genToken();
    const tHash = hashToken(token);
    await sql`
      INSERT INTO devices (user_id, device_name, token_hash, last_seen)
      VALUES (${userId}, ${cleanDeviceName(device_name)}, ${tHash}, ${nowTs()})
    `;

    return res.status(200).json({ token });
  } catch (e) {
    return errJson(res, 500, e.message || "Login error");
  }
}
