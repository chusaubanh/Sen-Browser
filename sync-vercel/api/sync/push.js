import { authenticate, ensureSchema, errJson, getSql, nowTs } from "../_lib/db.mjs";

export default async function handler(req, res) {
  if (req.method !== "POST") return errJson(res, 405, "Method not allowed");
  try {
    const sql = getSql();
    await ensureSchema(sql);
    const user = await authenticate(req, sql);
    if (!user) return errJson(res, 401, "Unauthorized");

    const ifMatch = req.headers["if-match"];
    if (!ifMatch) {
      return errJson(res, 428, "Update the client to send the sync version");
    }
    const m = /^"(\d+)"$/.exec(String(ifMatch).trim());
    if (!m) return errJson(res, 400, "Invalid sync version");
    const expected = Number(m[1]);

    const blob = req.body;
    if (!blob || typeof blob !== "object" || typeof blob.ciphertext_b64 !== "string") {
      return errJson(res, 400, "Invalid blob");
    }
    const blobJson = JSON.stringify(blob);
    const ts = nowTs();

    let updated = [];
    if (expected === 0) {
      updated = await sql`
        INSERT INTO sync_blobs (user_id, blob_json, sync_version, updated_at)
        VALUES (${user.userId}, ${blobJson}, 1, ${ts})
        ON CONFLICT (user_id) DO NOTHING
        RETURNING sync_version
      `;
    } else {
      updated = await sql`
        UPDATE sync_blobs
        SET blob_json = ${blobJson},
            sync_version = sync_version + 1,
            updated_at = ${ts}
        WHERE user_id = ${user.userId} AND sync_version = ${expected}
        RETURNING sync_version
      `;
    }

    if (!updated.length) {
      return errJson(
        res,
        412,
        "Sync changed on another device. Retry to merge the latest data.",
      );
    }
    return res.status(200).end();
  } catch (e) {
    return errJson(res, 500, e.message || "Push error");
  }
}
