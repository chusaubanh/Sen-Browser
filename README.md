# Sen Browser

A minimal, low-memory native Windows web browser powered by **WebKit (WinCairo)** and packaged with **Rust**.

## Features

- **True WebKit Engine (`WebKit2.dll`):** Native Windows rendering without Chromium/Electron bloat.
- **Low-RAM Architecture:**
  - Single shared `WKContextRef` across all tabs.
  - Background CPU throttling (`0.25`) + automatic **Tab Hibernation** (`RAM Lite`) that releases inactive `WKViewRef` instances after 5 minutes (or via `Ctrl+Shift+S`).
- **Built-in Ad & Tracker Blocker (`Shield`):** Zero-regex binary-search domain blocking at WebKit's navigation policy layer plus cosmetic/fetch/XHR filtering.
- **Minimalist Lotus UI:** Compact 82px top chrome, website favicons on tabs, Dark/Light mode, and New Tab start page.

## Repository Structure

```text
├── assets/          # Brand SVG & Windows ICO icon
├── scripts/         # Setup & release packaging PowerShell scripts
├── src/
│   ├── main.rs      # Entry point & tao event loop
│   ├── app.rs       # BrowserState, tab orchestration, IPC & shortcuts
│   ├── engine/      # WebKit2.dll WinCairo FFI & view wrappers
│   ├── features/    # AdBlocker & Tab Hibernation RAM Manager
│   └── ui/          # Browser chrome & New Tab HTML/CSS/JS
├── build.rs         # Embeds Windows application icon
└── Cargo.toml
```

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+T` | New tab |
| `Ctrl+W` | Close active tab |
| `Ctrl+L` | Focus address bar |
| `Ctrl+R` / `F5` | Reload active tab |
| `Ctrl+Tab` | Switch to next tab |
| `Ctrl+Shift+S` | Hibernate inactive background tabs |
| `Alt+Left` / `Alt+Right` | Back / Forward |

## Development & Packaging

```powershell
# 1. Fetch WebKit WinCairo runtime (one-time)
.\scripts\setup-webkit.ps1

# 2. Run unit tests & launch dev build
cargo test
cargo run

# 3. Build optimized release & package into dist/SenBrowser/
.\scripts\package.ps1
```
