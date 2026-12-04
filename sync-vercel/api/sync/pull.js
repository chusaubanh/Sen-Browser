import { authenticate, ensureSchema, errJson, getSql } from "../_lib/db.mjs";

export default async function handler(req, res) {
  if (req.method !== "GET") return errJson(res, 405, "Method not allowed");
  try {
    const sql = getSql();
    await ensureSchema(sql);
    const user = await authenticate(req, sql);
    if (!user) return errJson(res, 401, "Unauthorized");

    const rows = await sql`
      SELECT blob_json, sync_version
      FROM sync_blobs
      WHERE user_id = ${user.userId}
      LIMIT 1
    `;
    if (!rows.length) {
      res.setHeader("ETag", '"0"');
      res.setHeader("Cache-Control", "no-store");
      return errJson(res, 404, "No sync data yet");
    }

    const version = Number(rows[0].sync_version);
    const blob = JSON.parse(rows[0].blob_json);
    res.setHeader("ETag", `"${version}"`);
    res.setHeader("Cache-Control", "no-store");
    return res.status(200).json(blob);
  } catch (e) {
    return errJson(res, 500, e.message || "Pull error");
  }
}
