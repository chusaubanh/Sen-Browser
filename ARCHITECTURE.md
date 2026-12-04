# Sen Browser: bản đồ hệ thống

Bản đồ này lập ngày 03/12/2026, sau khi đọc toàn bộ mã nguồn và lập chỉ mục bằng CodeGraph 0.9.6 (`.codegraph/codegraph.db`). Nó mô tả cả các thay đổi chưa commit của phiên 01/12 (autofill, history, passwords, default browser, installer, sync-vercel).

## 1. Tổng quan

| Thành phần | Vị trí | Vai trò |
| --- | --- | --- |
| Trình duyệt | `src/` (Rust, khoảng 7.000 dòng) | Cửa sổ `tao`, nhân WebKit WinCairo 27.2 nạp động qua FFI |
| Giao diện nội bộ | `src/ui/*.html` | Thanh công cụ, New Tab, Settings, Passwords, History, Command Palette, nhúng vào exe bằng `include_str!` |
| Máy chủ đồng bộ (bản chính) | `sync-server/` | axum + SQLite + Argon2id, 6 endpoint |
| Máy chủ đồng bộ (Vercel) | `sync-vercel/api/` | Cùng 6 endpoint, Postgres Neon, băm mật khẩu bằng scrypt |
| Máy chủ đồng bộ (Python) | `scripts/sen-sync-server.py` | Bản cũ, chỉ HTTP loopback, không còn được đóng gói |
| Bộ cài Rust | `installer/` | Nhúng `dist/SenBrowser.zip`, cài vào `%LOCALAPPDATA%\Programs\SenBrowser` |
| Bộ cài Inno Setup | `scripts/sen-browser.iss` + `package.ps1` | Đường build chính thức, CI dùng đường này |
| Cầu nối MCP | `scripts/agent-mcp.mjs` ↔ `src/features/agent.rs` | Cho agent đọc tab trong workspace được cấp quyền |
| uBlock Origin Core | `scripts/ubo/worker.mjs` ↔ `src/features/ublock.rs` | Tiến trình Node chạy bộ lọc EasyList và EasyPrivacy |
| Website | `website/` | Trang tải xuống EN/VI, tĩnh |

## 2. Các module Rust và chiều phụ thuộc

```
main.rs (event loop, IPC, tab/workspace, 2.687 dòng)
 ├─ engine/webkit_ffi.rs       68 lời gọi, nạp WebKit2.dll, bọc WK* API
 ├─ engine/workspace_store.rs  kho dữ liệu web riêng cho từng workspace (Main = mặc định)
 ├─ engine/loading_cover.rs    lớp phủ Win32 che lúc trang nội bộ đang tải
 ├─ features/vault.rs          17 lời gọi, AES-256-GCM + PBKDF2 100k, merge, tìm credential
 ├─ features/session.rs        17 lời gọi, phiên workspace, bản dự phòng, phiên của từng thiết bị
 ├─ features/sync.rs           12 lời gọi, tài khoản, push/pull có If-Match/ETag
 ├─ features/settings.rs       settings.json
 ├─ features/history.rs        history.json (tối đa 500 mục)
 ├─ features/autofill.rs       → vault.rs, sinh script chèn vào trang
 ├─ features/importer.rs       → vault.rs, CSV/HTML/JSON/Safari ZIP/hồ sơ Chromium
 ├─ features/adblock.rs        danh sách tên miền + TAB_INIT_SCRIPT (chèn vào mọi tab web)
 ├─ features/ublock.rs         tiến trình Node uBO, quyết định trong 25 ms
 ├─ features/ram_manager.rs    luật ngủ tab
 ├─ features/default_browser.rs đăng ký HKCU qua reg.exe
 ├─ agent_ui.rs → features/agent.rs  cầu MCP qua TCP loopback có token
 ├─ downloads.rs               WKDownload client, Save As, Mark-of-the-Web
 └─ ui/file_dialog.rs          hộp thoại mở/lưu tệp của Windows
```

Hàm có nhiều nhánh ra nhất là `main()` (`src/main.rs:1765`), với 218 lời gọi trong 875 dòng. Đây là một khối `match` lớn xử lý mọi `IpcMessage`. Các hàm được gọi nhiều nhất trong `main.rs` gồm `layout_views` (25), `eval_js` (24), `send_sync_status` (15), `send_passwords_state` (12) và `create_tab` (11).

## 3. Kênh IPC giữa JavaScript và Rust

- JS gửi lệnh bằng cách đổi `src` của một iframe ẩn sang `https://sen-ipc.local/?token=…&msg=<JSON>`. `on_decide_policy` (`src/main.rs:524`) chặn điều hướng đó, đọc JSON thành `IpcMessage` (`src/main.rs:101`) và gửi vào event loop.
- Mỗi WebView có một `ViewRole` (`src/main.rs:174`). Trang nội bộ phải có token ngẫu nhiên đúng. `ViewRole::allows` (`src/main.rs:186`) là danh sách lệnh cho từng vai trò.
- Trang web thường (`Web`) gửi được `PageMeta`, `AdBlocked` và `RequestAutofill` mà không cần token hay cử chỉ người dùng. Có cử chỉ người dùng thì gửi thêm được `OpenNewTab`, `OpenGlance`, `Shortcut` và `CloseOverlays`.
- Rust gọi ngược lại vào trang bằng `eval_js` với các hàm `window.__renderState`, `__renderPasswords`, `__updateSyncStatus`, `__loadSettings`, `__renderHistory`, `__setPaletteData` và các hàm tương tự.

| Trang | Lệnh chính gửi về Rust |
| --- | --- |
| `chrome.html` | navigate, new_tab, close_tab, switch_tab, switch_workspace, toggle_*, open_settings/passwords/history, window_* |
| `newtab.html` | navigate, query_suggestions, set_default_browser, dismiss_default_prompt |
| `settings.html` | save_settings, import_browser_data, sync_register/login/logout/push/pull, export_sync_file, request_vault_view, create_workspace, enable_agent, cancel_download |
| `passwords.html` | unlock_vault, lock_vault, save/update/delete_credential, import/export_passwords_csv |
| `history.html` | history_ready, navigate, delete_history, clear_history |
| `palette.html` | switch_tab, open_new_tab và lệnh động `item.cmd` |

## 4. Dữ liệu trên đĩa (`%APPDATA%\SenBrowser\`)

| Tệp | Nội dung | Mã hoá |
| --- | --- | --- |
| `settings.json` | `BrowserSettings` | Không |
| `vault.sen` (+ `vault.lock`) | Mật khẩu, bookmark (và settings/tab_sessions khi đồng bộ) | AES-256-GCM, PBKDF2-SHA256 100.000 vòng |
| `workspace-session.json` (+ `.previous.json`) | Tab và workspace trên máy | Không |
| `history.json` | Lịch sử chung cho mọi workspace | Không |
| `account.json` | Email, server, bearer token | Không |
| `local_accounts.json` | Tài khoản chế độ "local" | Băm PBKDF2 50k |
| `workspace-profiles/<sha256>/` | Cookie và storage của từng workspace | Do WebKit quản lý |

## 5. Giao thức đồng bộ

Pull trả về `ETag: "n"` (khi chưa có dữ liệu thì trả 404 kèm `"0"`). Push gửi `If-Match: "n"`. Server Rust và Vercel trả 428 nếu thiếu header, 412 nếu phiên bản đã cũ. Server chỉ lưu blob đã mã hoá. Passphrase của vault không rời khỏi máy.

## 6. Vấn đề phát hiện khi đọc mã

Danh sách chi tiết nằm ở `SECURITY-NOTES.local.md` (được gitignore). Sẽ công bố lại sau khi có bản phát hành chứa bản sửa.

## 7. Dùng CodeGraph với dự án này

```powershell
$cg = "node D:\Total_AI\04_Agents_MCP_Workflow\Bots_Agents\codegraph\dist\bin\codegraph.js"
& $cg sync .                       # cập nhật chỉ mục sau khi sửa code
& $cg query "autofill" -l 20       # tìm symbol
& $cg context "vault sync push"    # gom ngữ cảnh cho một việc
& $cg affected src/features/vault.rs
```

Giới hạn của CodeGraph 0.9.6 trên repo này:

- Không phân tích `.html`, nên toàn bộ JS trong `src/ui/*.html` nằm ngoài đồ thị.
- Lời gọi Rust qua đường dẫn module (`downloads::register`, `sync::push_sync_blob`) thường không được nối. Vì vậy danh sách "hàm không ai gọi" không đáng tin.
- Việc nối theo tên tạo ra một số cạnh giả, chẳng hạn từ Rust sang `benchmark-ram.py`, hoặc `filter` bị tính 42 lời gọi.

Hãy kiểm tra lại bằng mã nguồn trước khi dựa vào một cạnh cụ thể.
