import { authenticate, ensureSchema, errJson, getSql } from "../_lib/db.mjs";

export default async function handler(req, res) {
  if (req.method !== "GET") return errJson(res, 405, "Method not allowed");
  try {
    const sql = getSql();
    await ensureSchema(sql);
    const user = await authenticate(req, sql);
    if (!user) return errJson(res, 401, "Unauthorized");

    const blobs = await sql`
      SELECT sync_version FROM sync_blobs WHERE user_id = ${user.userId} LIMIT 1
    `;
    const sync_version = blobs.length ? Number(blobs[0].sync_version) : 0;

    const devices = await sql`
      SELECT id, device_name, last_seen
      FROM devices
      WHERE user_id = ${user.userId}
      ORDER BY last_seen DESC
    `;

    return res.status(200).json({
      email: user.email,
      sync_version,
      devices: devices.map((d) => ({
        id: Number(d.id),
        device_name: d.device_name,
        last_seen: Number(d.last_seen),
      })),
    });
  } catch (e) {
    return errJson(res, 500, e.message || "Account error");
  }
}
