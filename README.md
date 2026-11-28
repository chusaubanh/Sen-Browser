<div align="center">
  <img src="assets/sen.svg" alt="Sen Browser Logo" width="84" height="84" />
  <h1>Sen Browser</h1>
  <p>
    <strong>A minimal, low-memory native Windows web browser powered by WebKit (WinCairo) and Rust.</strong>
  </p>
  <p>
    <img src="https://img.shields.io/badge/Engine-WebKit%2027.2%20(WinCairo)-E879A0?style=flat-square&logo=safari&logoColor=white" alt="WebKit" />
    <img src="https://img.shields.io/badge/Written%20in-Rust-000000?style=flat-square&logo=rust&logoColor=white" alt="Rust" />
    <img src="https://img.shields.io/badge/Sync-E2EE%20AES--256--GCM-30D158?style=flat-square" alt="E2EE Sync" />
    <img src="https://img.shields.io/badge/Platform-Windows%20x64-0078D6?style=flat-square&logo=windows&logoColor=white" alt="Windows" />
  </p>
  <p>
    <a href="#-features">Features</a> •
    <a href="#-architecture">Architecture</a> •
    <a href="#-quick-start">Quick Start</a> •
    <a href="#-e2ee-sync-server">Sync Server</a> •
    <a href="#-keyboard-shortcuts">Shortcuts</a>
  </p>
</div>

---

## ✨ Why Sen Browser?

Most modern desktop browsers bundle a full Chromium runtime per process, consuming hundreds of megabytes of RAM even when idle. **Sen Browser** takes a different approach:

- **True WebKit on Windows:** Binds directly to `WebKit2.dll` (WinCairo) via a thin, zero-overhead Rust FFI layer—no Electron, no Edge WebView2.
- **Built for Low Memory:** Shares a single `WKContextRef` across tabs, throttles background CPU (`0.25` default), and automatically hibernates inactive tabs (`RAM Lite`) to release `WKViewRef` memory back to Windows.
- **Safari-Inspired, Lotus-Accented UI:** Unified 48px toolbar, full-width 34px tab strip, GPU-composited micro-animations, favicons, Dark/Light themes, and a clean Start Page.
- **Zero-Knowledge Sync & Migration:** Import bookmarks & passwords from Chrome, Edge, Brave, or Firefox, encrypt them locally with **AES-256-GCM + PBKDF2**, and sync across devices via your own Rust sync server or `.sen-sync` files.

---

## 🚀 Features

| Category | Capabilities |
|---|---|
| **Rendering Engine** | Native `WebKit2.dll` (WinCairo 27.2) with `WKPageClose` + clean child `HWND` lifecycle |
| **Memory Optimization** | Shared `WKContextRef`, configurable `background_cpu_limit`, auto & manual **Tab Hibernation** (`Ctrl+Shift+S`) |
| **Privacy (`Sen Shield`)** | Two-layer ad & tracker blocking: O(log N) binary-search navigation policy + `fetch`/`XHR`/CSS script filter |
| **Browser Migration** | 1-click Chromium bookmark auto-detection (Chrome / Edge / Brave) + standard HTML/JSON bookmarks & CSV password import |
| **Account & Sync (E2EE)** | Local Sen Account or self-hosted **Sen Sync Server** (`axum` + `SQLite` + `Argon2id`) + offline `.sen-sync` export/import |
| **Settings & Persistence** | Dedicated `sen://settings` page with Profile Card, Vault Viewer, Search Engine selector, persisted in `%APPDATA%\SenBrowser\` |

---

## 🏗 Architecture

```mermaid
flowchart LR
    Win["tao::Window (Win32 HWND)"] --> Chrome["Top Chrome (82px Safari-style UI)"]
    Win --> Tabs["Active WKView (WebKit2.dll)"]
    Chrome <-->|"sen-ipc.local Policy Bridge"| Core["Rust Core (main.rs)"]
    Tabs <-->|"sen-ipc.local Policy Bridge"| Core
    Core --> FFI["engine/webkit_ffi.rs"]
    Core --> Ram["features/ram_manager.rs (Tab Sleep)"]
    Core --> Shield["features/adblock.rs (Policy + JS)"]
    Core --> Vault["features/vault.rs (AES-256-GCM)"]
    Vault <-->|"HTTPS / Bearer Token"| Server["sync-server (axum + SQLite + Argon2id)"]
```

### Repository Layout

```text
Sen-Browser/
├── assets/                   # Vector logo (sen.svg), Windows icon (sen.ico), 64x64 RGBA
├── scripts/
│   ├── setup-webkit.ps1      # Fetches & syncs WebKit WinCairo runtime to runtime/webkit/
│   ├── package.ps1           # Runs tests, builds release binaries & packages dist/
│   └── sen-sync-server.py    # Optional Python dev sync server
├── src/
│   ├── main.rs               # Window lifecycle, tao event loop, IPC & tab orchestration
│   ├── engine/
│   │   └── webkit_ffi.rs     # Dynamic WebKit2.dll C-API bindings & Win32 HWND helpers
│   ├── features/
│   │   ├── adblock.rs        # Binary-search domain blocker & cosmetic/fetch filter
│   │   ├── importer.rs       # Chrome/Edge/Brave JSON, Netscape HTML & CSV importers
│   │   ├── ram_manager.rs    # Background tab hibernation rules & idle timer
│   │   ├── settings.rs       # Persistent browser settings (%APPDATA%\SenBrowser\settings.json)
│   │   ├── sync.rs           # Local account & remote E2EE sync client
│   │   └── vault.rs          # AES-256-GCM + PBKDF2-HMAC-SHA256 encrypted vault
│   └── ui/
│       ├── chrome.html       # Unified toolbar, centered omnibox & full-width tab strip
│       ├── newtab.html       # Start Page (Search, 6-column Favorites, Privacy Report)
│       └── settings.html     # Settings, Profile Card, Vault Viewer & Sync controls
├── sync-server/              # Standalone Rust E2EE Sync Server (axum + rusqlite + argon2)
├── build.rs                  # Embeds assets/sen.ico into Windows .exe resource
├── Launch-SenBrowser.cmd     # One-click dev launcher
├── Cargo.toml
└── changelog.md              # Project context memory & changelog
```

---

## ⚡ Quick Start

### Prerequisites
- **Windows 10 / 11 (x64)**
- **Rust toolchain** (`1.80+` / `cargo`)
- **Node.js / `npx`** (one-time only, to fetch the prebuilt WebKit WinCairo runtime)

### 1. Fetch WebKit Runtime
```powershell
.\scripts\setup-webkit.ps1
```

### 2. Run Tests & Launch Dev Build
```powershell
cargo test
cargo run
# Or double-click Launch-SenBrowser.cmd
```

### 3. Build & Package Production Release
```powershell
.\scripts\package.ps1
```
This runs all unit tests for both `sen-browser` and `sync-server`, compiles optimized release binaries (`opt-level = "z"`, LTO, stripped), and outputs self-contained distributions:
- `dist\SenBrowser\sen-browser.exe` (with `runtime\webkit\`)
- `dist\SenSyncServer\sen-sync-server.exe`

---

## 🔐 E2EE Sync Server

The `sync-server/` crate provides a lightweight, zero-knowledge sync backend powered by **Axum**, **SQLite** (bundled), and **Argon2id**. Encrypted blobs are derived client-side from your Vault Passphrase—the server never sees plaintext credentials or bookmarks.

```powershell
cd sync-server
cargo run --release
# Listening on http://127.0.0.1:8787 (override with SEN_SYNC_ADDR / SEN_SYNC_DB)
```

| Method | Endpoint | Description |
|---|---|---|
| `POST` | `/api/auth/register` | Register account & issue device bearer token |
| `POST` | `/api/auth/login` | Authenticate via Argon2id & register device |
| `GET` | `/api/account/me` | Fetch email, sync version & active devices |
| `DELETE` | `/api/account/devices/{id}` | Revoke a device session |
| `POST` | `/api/sync/push` | Upload an encrypted `EncryptedBlob` with `If-Match: "<version>"`. A stale version returns HTTP 412 and a missing precondition returns HTTP 428. |
| `GET` | `/api/sync/pull` | Download the latest encrypted `EncryptedBlob` and its version in `ETag`. An empty vault returns HTTP 404 with `ETag: "0"`. |

Update the browser and sync server together. Remote servers require HTTPS. The client accepts HTTP for localhost and loopback IP addresses.

Push merges the latest remote bookmarks and passwords before uploading. If the server already has newer settings, the push preserves them and shows a message. Pull first to apply the server settings before making and publishing new local settings changes.

### Sync across devices and after reinstalling

The Rust server supports remote accounts. A public release needs an HTTPS address that both devices can reach. For a managed deployment, run the server behind an HTTPS reverse proxy, keep the SQLite database in persistent storage, test restores, and rate-limit registration and login. Set `SEN_SYNC_SERVER_URL` when building the Windows executable to prefill the managed server address. A runtime environment variable of the same name overrides the build default.

1. On the first device, register on that server, import bookmarks or passwords, then use **Push Sync** with your vault passphrase.
2. On another device or after a clean reinstall, sign in to the same server and use **Pull Sync** with the same vault passphrase. The current sync restores vault passwords, bookmarks and browser settings.
3. A local account uses the vault in the Windows profile. Keep an exported `.sen-sync` backup somewhere outside that profile if you need to restore after a reset or move to another machine.

Push and Pull are manual. Keep the vault passphrase available for restores. The server never receives it and cannot recover it. Email verification and account recovery would need to be implemented before offering a managed public account service.

### Safari extension compatibility

Safari extensions distributed through the App Store are Apple-platform app extensions. Some source code and manifest formats are portable, but the packaged WinCairo runtime lacks a Safari Web Extension host. Its native content-rule store is also disabled. [Apple Safari Web Extensions documentation](https://developer.apple.com/documentation/safariservices/safari-web-extensions?changes=_5) · [WebKit extension host APIs](https://webkit.org/blog/16574/webkit-features-in-safari-18-4/#web-extensions)

In Settings, **Import Safari Export (ZIP)** reads bookmark HTML and password CSV from the archive in memory, then saves them to the encrypted vault. Importing the individual HTML and CSV files is also supported. Safari history, extensions, payment cards and the password CSV’s OTP and notes fields are outside this import. [Safari export format](https://developer.apple.com/documentation/safariservices/importing-data-exported-from-safari?changes=_3)

## Windows daily-driver roadmap

| Milestone | Release evidence |
| --- | --- |
| **Private beta** | Track the shipped WebKit revision, establish a patch and rollback process, and test Windows installs, imports, encrypted restore and renderer crash recovery in clean profiles. Keep Split View, Glance and Workspaces responsive during imports and sync. |
| **Public beta** | Verify site journeys for sign-in, document editing, video calls, media, downloads, uploads and PDF/print. Add managed account onboarding and recovery, then test Push/Pull and restore on two clean Windows machines. |
| **Daily-driver candidate** | Publish comparable startup, tab-switch, memory and responsiveness results against Edge or Chrome on the same hardware. Cover the required web APIs with Web Platform Tests, and validate extension permissions and compatibility against a small list of extensions before promising ecosystem support. |

Keep WinCairo as the independent-engine candidate while measuring whether its Windows platform support and maintenance costs meet these milestones. Use real browsing journeys alongside Speedometer, which measures web application responsiveness. [WebKit Windows port](https://docs.webkit.org/Ports/WindowsPort.html) · [Web Platform Tests](https://web-platform-tests.org/) · [Speedometer 3.1](https://www.browserbench.org/Speedometer3.1/about.html)

---

## ⌨️ Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+T` | Open new tab |
| `Ctrl+W` | Close active tab |
| `Ctrl+L` | Focus & select address bar |
| `Ctrl+R` / `F5` | Reload active tab |
| `Ctrl+Tab` | Switch to next tab |
| `Ctrl+K` | Open **Command Palette** (tabs, bookmarks, commands) |
| `Ctrl+Shift+V` | Toggle **Split View** (2 tabs side-by-side) |
| `Ctrl+Shift+C` | Toggle **Compact Mode** (slim 44px bar) |
| `Ctrl+Shift+S` | Hibernate inactive background tabs (`RAM Lite`) |
| `Alt+Click` | Open link in **Glance** preview (`Esc` to close) |
| `Ctrl+,` | Open `sen://settings` |
| `Alt+Left` / `Alt+Right` | Navigate Back / Forward |

---

## 📄 Context & Changelog

See [changelog.md](changelog.md) for the full architectural decision log and recent changes.
