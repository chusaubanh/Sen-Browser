# 📋 PROJECT CHANGELOG & CONTEXT MEMORY

> **Hướng dẫn dành cho AI:**
> - Đây là nguồn sự thật duy nhất (Single Source of Truth) về trạng thái hiện tại của dự án **Sen Browser**.
> - Đọc kỹ toàn bộ file này trước khi thực hiện bất kỳ thay đổi nào.
> - Khi cập nhật: XÓA BỎ các quy tắc hoặc trạng thái cũ đã bị thay thế để giữ file luôn ngắn gọn, không chứa thông tin lỗi thời.

---

## 1. 🎯 Quyết định hiện hành (Active Decisions)

- **[DEC-01] Tên sản phẩm & Giao diện:** **Sen Browser** (`sen-browser.exe`), bộ nhận diện hoa sen (`assets/sen.svg`, `assets/sen.ico` nhúng vào `.exe` qua `build.rs`), giao diện phong cách **Safari** (unified toolbar 48px + full-width tab strip 34px, icon SVG, Dark/Light mode).
- **[DEC-02] Ngôn ngữ & Nhân trình duyệt:** **Rust** (`tao 0.38`, `libloading 0.8`, `windows-sys 0.59`, `serde`, `serde_json`, `url`, `winresource`) + **WebKit WinCairo 27.2** (`WebKit2.dll` chạy native trên Windows qua Rust FFI tại `runtime/webkit/`).
- **[DEC-03] Cấu trúc Modular:** Tách biệt rõ `src/main.rs` (event loop & điều phối), `src/engine/` (`webkit_ffi.rs`), `src/features/` (`adblock.rs`, `ram_manager.rs`, `settings.rs`), `src/ui/` (`chrome.html`, `newtab.html`, `settings.html`), `assets/`, và `scripts/`.
- **[DEC-04] Kênh IPC & Tối ưu RAM:**
  - Kênh IPC JS → Rust dùng `WKPageNavigationClient::decidePolicyForNavigationAction` chặn điều hướng `https://sen-ipc.local/?msg=...` (thay thế `WKUserContentControllerAddScriptMessageHandler` do gây lỗi `0xc0000005` trên WinCairo).
  - Toàn bộ tab dùng chung 1 `WKContextRef`, giới hạn CPU nền (`background_cpu_limit`, mặc định `0.25`), và tự động **ngủ đông tab nền (Tab Hibernation)** để giải phóng `WKViewRef`.
- **[DEC-05] Cấu hình, Vault & Đồng bộ (E2EE):**
  - Lưu cài đặt tại `%APPDATA%\SenBrowser\settings.json` (đồng bộ hai chiều với thanh công cụ).
  - Lưu mật khẩu & bookmark tại `%APPDATA%\SenBrowser\vault.sen` mã hóa **AES-256-GCM + PBKDF2-HMAC-SHA256 (100,000 rounds)**.
  - Hỗ trợ Import trực tiếp Bookmarks từ Chrome/Edge/Brave (JSON/HTML), Import mật khẩu từ CSV chuẩn, đăng ký/đăng nhập **Sen Account** đồng bộ đa máy qua Sync Server (`scripts/sen-sync-server.py`) hoặc xuất/nhập file `.sen-sync` mã hóa đầu-cuối.
  - Chặn quảng cáo/tracker 2 tầng bằng `adblock.rs`.

---

## 2. ✅ Công việc đã hoàn thành (Completed Work)

- **[Gắn với DEC-02]** Tạo script `scripts/setup-webkit.ps1`, tải và cài đặt bộ runtime **WebKit WinCairo 27.2** (`WebKit2.dll` và các DLL phụ thuộc) vào `runtime/webkit/`.
- **[Gắn với DEC-02, DEC-03]** Xây dựng `src/engine/webkit_ffi.rs` nạp động `WebKit2.dll` và wrap các API `WKContext`, `WKView`, `WKPage`, `WKUserContentController`, `WKPageNavigationClient`.
- **[Gắn với DEC-01, DEC-03]** Tổ chức lại toàn bộ repo chuẩn ứng dụng trình duyệt (`README.md`, `.gitignore`, `assets/sen.svg`, `assets/sen.ico`, `build.rs`, `Launch-SenBrowser.cmd`, `scripts/package.ps1`).
- **[Gắn với DEC-04, DEC-05]** Triển khai `src/features/ram_manager.rs` (ngủ đông tab nền), `src/features/adblock.rs` (chặn ads/tracker + lấy title/favicon/shortcut), và `src/features/settings.rs` (lưu/tải `settings.json`, chọn Search Engine).
- **[Gắn với DEC-01]** Thiết kế hoàn chỉnh 3 màn hình giao diện phong cách Safari: `src/ui/chrome.html`, `src/ui/newtab.html`, `src/ui/settings.html` (kèm favicon tab, Dark/Light mode).
- **[Kiểm thử]** `cargo test` đạt **4/4 passed**, `cargo build` (dev) biên dịch thành công với 0 warning.

---

## 3. 🔄 Lịch sử chỉnh sửa gần nhất (Recent Edits)

- **2026-11-28 (Phiên hiện tại):**
  - Viết lại `README.md` chuẩn repository mã nguồn mở chuyên nghiệp (Hero header, badges, Mermaid architecture, Quick Start, Sync Server API table, Keyboard Shortcuts).
  - Nâng cấp UX sau đăng nhập trong `src/ui/settings.html` & `src/main.rs` (Profile Card hiển thị Avatar, Email, tên thiết bị, Push/Pull/Sign Out; Vault Viewer xem danh sách mật khẩu & bookmark đã lưu).
  - Xây dựng **Sen Sync Server** chuẩn production bằng **Rust (`sync-server/`: `axum` + `rusqlite` SQLite + `argon2` Argon2id)** với quản lý thiết bị và version sync.
  - Sửa lỗi tắt tab làm tắt cả trình duyệt (`WKViewSetParentWindow(null)` + `WKPageClose` + chuyển focus sang tab kế) và loại bỏ chớp đen-trắng khi mở tab mới (`themed_html()`).

---

## 4. ⏭️ Bước tiếp theo (Next Steps)

- [ ] Người dùng test giao diện **Safari** mới qua `Launch-SenBrowser.cmd` (chuyển Dark/Light mode, Settings, mở nhiều tab, ngủ đông tab).
- [ ] Chạy `.\scripts\package.ps1` để chạy test, build `--release` (LTO + `opt-level = "z"` + `strip = true`) và đóng gói hoàn chỉnh vào `dist/SenBrowser/`.
