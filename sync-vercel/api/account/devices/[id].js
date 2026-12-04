import { authenticate, ensureSchema, errJson, getSql } from "../../_lib/db.mjs";

export default async function handler(req, res) {
  if (req.method !== "DELETE") return errJson(res, 405, "Method not allowed");
  try {
    const deviceId = Number(req.query?.id);
    if (!Number.isInteger(deviceId) || deviceId <= 0) {
      return errJson(res, 400, "Invalid device id");
    }

    const sql = getSql();
    await ensureSchema(sql);
    const user = await authenticate(req, sql);
    if (!user) return errJson(res, 401, "Unauthorized");

    await sql`
      DELETE FROM devices WHERE id = ${deviceId} AND user_id = ${user.userId}
    `;
    return res.status(204).end();
  } catch (e) {
    return errJson(res, 500, e.message || "Revoke error");
  }
}
