# Sen Sync Server (Vercel + Neon Postgres)

Serverless E2EE sync backend for **Sen Browser**, implementing the exact same API as `sync-server/` so you get a free, permanent `https://<your-project>.vercel.app` endpoint without keeping a PC online.

## Deploy to Vercel in 3 Steps

1. **Import on Vercel:**
   - Go to [vercel.com/new](https://vercel.com/new) and import `chusaubanh/Sen-Browser`.
   - Set **Root Directory** to `sync-vercel`.
2. **Attach Neon Postgres (free tier):**
   - In your Vercel project → **Storage** → **Create Database** → **Neon** (Postgres).
   - Vercel automatically injects `DATABASE_URL` / `POSTGRES_URL` into your project environment variables.
3. **Deploy & Connect Sen Browser:**
   - Deploy the project to get your URL, e.g. `https://sen-sync.vercel.app`.
   - Paste that URL into `sen://settings` → **Sync Server URL** (or build Sen Browser with `$env:SEN_SYNC_SERVER_URL = "https://sen-sync.vercel.app"`).
