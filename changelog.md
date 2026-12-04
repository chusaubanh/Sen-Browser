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
  - Kênh IPC JS → Rust dùng `WKPageNavigationClient::decidePolicyForNavigationAction` để chặn điều hướng IPC. WebView nội bộ dùng token riêng và danh sách lệnh theo vai trò. WebView nội dung chỉ gửi tín hiệu trang và thao tác duyệt web có cử chỉ người dùng.
  - Các tab dùng chung `WKContextRef` và chọn kho dữ liệu web riêng theo workspace. Giới hạn CPU nền mặc định là `0.25` và tab nền có thể ngủ để giải phóng `WKViewRef`.
- **[DEC-05] Cấu hình, Vault & Đồng bộ (E2EE):**
  - Lưu cài đặt tại `%APPDATA%\SenBrowser\settings.json` (đồng bộ hai chiều với thanh công cụ).
  - Lưu mật khẩu & bookmark tại `%APPDATA%\SenBrowser\vault.sen` mã hóa **AES-256-GCM + PBKDF2-HMAC-SHA256 (100,000 rounds)**.
  - Hỗ trợ nhập bookmark Chrome/Edge/Brave (JSON/HTML), nhập mật khẩu CSV, đồng bộ qua Sen Sync Server (Rust hoặc Python) và xuất/nhập `.sen-sync`. Thao tác xem, nhập và đồng bộ mở vault bằng passphrase trước khi truy cập dữ liệu đã lưu. Đồng bộ từ xa yêu cầu HTTPS, và server kiểm tra phiên bản trước khi nhận bản ghi mới.
  - Sen Shield dùng uBlock Origin Core cho điều hướng trang và iframe khi runtime được cài. `adblock.rs` giữ bộ lọc tên miền dự phòng và xử lý fetch, XHR, CSS.
  - Sen lưu phiên workspace trên máy và dùng kho mã hóa Sen Sync để truyền bản chụp phiên của từng thiết bị.

- **[DEC-06] Deploy Vercel:** Trang web và Sync API dùng chung project `sen-browser`. Chỉ deploy bằng `scripts/deploy-vercel.ps1`; không chạy `vercel deploy` riêng trong `website/` hay `sync-vercel/`.

---

## 2. ✅ Công việc đã hoàn thành (Completed Work)

- **[Gắn với DEC-02]** Tạo script `scripts/setup-webkit.ps1`, tải và cài đặt bộ runtime **WebKit WinCairo 27.2** (`WebKit2.dll` và các DLL phụ thuộc) vào `runtime/webkit/`.
- **[Gắn với DEC-02, DEC-03]** Xây dựng `src/engine/webkit_ffi.rs` nạp động `WebKit2.dll` và wrap các API `WKContext`, `WKView`, `WKPage`, `WKUserContentController`, `WKPageNavigationClient`.
- **[Gắn với DEC-01, DEC-03]** Tổ chức lại toàn bộ repo chuẩn ứng dụng trình duyệt (`README.md`, `.gitignore`, `assets/sen.svg`, `assets/sen.ico`, `build.rs`, `Launch-SenBrowser.cmd`, `scripts/package.ps1`).
- **[Gắn với DEC-04, DEC-05]** Triển khai `src/features/ram_manager.rs` (ngủ đông tab nền), `src/features/adblock.rs` (chặn ads/tracker + lấy title/favicon/shortcut), và `src/features/settings.rs` (lưu/tải `settings.json`, chọn Search Engine).
- **[Gắn với DEC-01]** Thiết kế hoàn chỉnh 3 màn hình giao diện phong cách Safari: `src/ui/chrome.html`, `src/ui/newtab.html`, `src/ui/settings.html` (kèm favicon tab, Dark/Light mode).

---

## 3. 🔄 Lịch sử chỉnh sửa gần nhất (Recent Edits)

- **2026-12-04:**
  - **Smart Memory** (nhánh `fix/logic-holes`): tab ngủ không còn giết tab đang làm việc. Tab đang phát âm thanh/đang gọi (`WKPageGetMediaState`: audio, mic, camera) và tab có chữ gõ dở (tin `form_dirty` từ `TAB_INIT_SCRIPT`, chỉ gửi khi trạng thái đổi, reset khi submit/pagehide/tài liệu mới) không bị ngủ bởi bộ hẹn giờ, bởi "sleep all" (cố ý: mất dữ liệu âm thầm tệ hơn tốn vài MB) và bởi chuyển workspace. Khi RAM Windows ≥ 85% (`GlobalMemoryStatusEx`), tab nền ngủ sau 60 s thay vì 300 s, tối đa 2 tab/lần kiểm (30 s), tab lâu không dùng nhất trước; GC JS của engine tối đa 10 phút/lần dưới áp lực RAM. Đặt `WKContextSetCacheModel(PrimaryWebBrowser)` lúc tạo context. Đã đo: tắt prewarm WebProcess và đổi cache model không giảm RAM nhàn rỗi (~272 MiB, 6 tab) nên không áp prewarm-off. Logic nằm ở `src/features/ram_manager.rs` (có unit test).
  - Sửa một số lỗi logic trong đồng bộ vault, tự điền mật khẩu, bộ cài Rust, cầu nối MCP, adblock và nhập CSV (nhánh `fix/logic-holes`). Ghi chú chi tiết lưu cục bộ trong `SECURITY-NOTES.local.md` cho tới khi phát hành.
  - Website: link tải cố định `/download/windows|windows-zip|mac` và `/release/windows|mac` (redirect trong `website/vercel.json`, nay là nguồn duy nhất), ảnh chia sẻ `website/og.png` 1200×630. Nội dung cho Preview 4 nằm ở nhánh `site/preview-4-content`, chỉ gộp và deploy khi phát hành.
  - Kế hoạch phát hành Preview 4: dùng bộ cài Rust (`scripts/build-setup.ps1`, kèm WebKit), cập nhật đích redirect trong `website/vercel.json`, gộp nhánh nội dung web, rồi chạy `scripts/deploy-vercel.ps1`.
  - Viết lại cách dùng tab và cửa sổ: chỉ chạy một tiến trình (`src/single_instance.rs`, mutex + named pipe; link mở từ app khác thành tab mới trong cửa sổ đang chạy), `window.open` mở thành tab mới qua `WKPageUIClientV6`, chuột giữa đóng tab và mở link ở tab nền (tab nền ngủ tới khi được mở), Ctrl+click / Ctrl+Shift+click, nút chuột Back/Forward, Ctrl+Shift+T, Ctrl+1–9, Ctrl+PageUp/PageDown, Ctrl+N, F6.
  - Sửa trang tải xuống trên Vercel bị 404: `website/` và `sync-vercel/` cùng trỏ về project `sen-browser`, lần deploy API đã ghi đè trang web. Thêm `scripts/deploy-vercel.ps1` để luôn deploy cả hai cùng lúc.
- **2026-12-03:**
  - Đọc toàn bộ mã nguồn và lập chỉ mục CodeGraph 0.9.6 (`.codegraph/`, 40 file, 809 node, 2.203 cạnh). Bản đồ hệ thống nằm ở `ARCHITECTURE.md`.
- **2026-12-01:**
  - Nâng cấp tự động điền mật khẩu: tự động trigger `request_autofill` khi form đăng nhập `load` hoặc `focusin` vào ô mật khẩu (bên cạnh phím tắt `Ctrl+Shift+F`), và chuẩn hóa host URL không có scheme (ví dụ `account.garena.com`) khi khớp credential.
  - Tạo bộ cài đặt Windows **Setup (`dist/SenBrowser-Setup.exe`)** bằng crate `installer/` + `scripts/build-setup.ps1` (nhúng `SenBrowser.zip` và `assets/sen.ico`, cài vào `%LOCALAPPDATA%\Programs\SenBrowser`, tạo shortcut Desktop/Start Menu và đăng ký Apps & Features).
  - Thêm lịch sử duyệt web (`src/features/history.rs`, `sen://history` tại `src/ui/history.html`, phím tắt `Ctrl+H`, nút History trên thanh công cụ, gợi ý lịch sử + bookmark ngay khi nhập ở ô tìm kiếm Start Page) và nút **Manage Passwords →** nhảy trực tiếp từ Settings sang `sen://passwords`.
  - Thêm tính năng đặt **Sen Browser** làm trình duyệt mặc định trên Windows (`src/features/default_browser.rs` đăng ký `HKCU` + mở `ms-settings:defaultapps`, banner nhắc trên Start Page có nút ẩn vĩnh viễn, mục Default Browser trong `sen://settings`, và hỗ trợ mở URL từ tham số dòng lệnh).
  - Thêm trang quản lý mật khẩu riêng `sen://passwords` (`src/ui/passwords.html`, `ViewRole::Passwords`) với màn hình khóa Master Passphrase, chống brute-force (khóa 30s sau 5 lần sai), tự khóa sau 2 phút không hoạt động, thêm/xem/copy/xóa mật khẩu và tạo mật khẩu mạnh.
  - Thêm tính năng tự động điền mật khẩu (`Ctrl+Shift+F`, `autofill_active_tab`) chỉ khớp origin an toàn (`https://` hoặc `localhost`) khi vault đang mở khóa.
- **2026-11-28:**
  - Lưu thêm phiên workspace dự phòng. Tab có tiến trình WebKit bị dừng hiển thị trạng thái và có thể mở lại qua nút Reload.
  - Settings có mục Downloads theo workspace. Sen dùng hộp thoại Save As của Windows và cho phép hủy lượt đang tải.
  - Cố định WinCairo revision 2388, đối chiếu SHA-256 khi cài và đóng gói. Launcher tự build bản debug trong `target/preview`.
  - Tách cookie và dữ liệu trang web theo workspace. Bản sao đồng bộ được nhận diện theo thiết bị nguồn và workspace nên lần mở sau chỉ thêm URL mới.
  - Tích hợp cầu MCP cục bộ. Người dùng cấp quyền cho workspace đang mở rồi có thể ngắt kết nối trong Settings.
  - Bổ sung tạo workspace, khôi phục phiên khi khởi động và mở bản sao workspace của thiết bị khác sau Push/Pull Sync.
  - Tích hợp uBlock Origin Core `0.1.30` với EasyList và EasyPrivacy vào bản chạy thử Windows. `scripts/setup-ubo.ps1` cài runtime và cập nhật danh sách lọc.
  - Giới hạn lệnh IPC theo WebView, mở và ghi vault an toàn, render dữ liệu nhập dưới dạng văn bản, kiểm tra phiên bản khi đồng bộ và giữ các tab của Split View trong workspace hiện hành.
  - Tích hợp nút cửa sổ vào thanh công cụ Sen. Thêm chuyển động cho tab, workspace, Compact Mode và Command Palette. Cập nhật các phần tử giao diện theo trạng thái và hỗ trợ giảm chuyển động.
  - Chuyển nhập dữ liệu sang hộp thoại Windows và xử lý file trong Rust. Hỗ trợ bookmark nhiều profile Chromium, CSV/HTML/JSON, ZIP xuất từ Safari và chọn vị trí lưu bản sao `.sen-sync`.
  - Bổ sung địa chỉ mặc định cho máy chủ sync qua `SEN_SYNC_SERVER_URL` và hướng dẫn phục hồi trên máy mới hoặc sau khi cài lại.
  - Tích hợp 5 tính năng lấy cảm hứng từ Zen Browser: **Split View** (`Ctrl+Shift+V`), **Compact Mode** (`Ctrl+Shift+C`), **Workspaces** (`Main` / `Work` / `Dev` kèm Auto-Hibernate khi chuyển), **Glance** (`Alt+Click` xem trước link, `Esc` đóng trả RAM), và **Command Palette** (`Ctrl+K` tìm Tab/Bookmark/Command).
  - Viết lại `README.md` với hướng dẫn chạy bản thử Windows, mở workspace đã đồng bộ và cài uBlock Origin Core.
  - Nâng cấp UX sau đăng nhập trong `src/ui/settings.html` & `src/main.rs` (Profile Card + Vault Viewer).
  - Xây dựng **Sen Sync Server** bằng **Rust (`sync-server/`: `axum` + `rusqlite` SQLite + `argon2` Argon2id)**.

---

## 4. ⏭️ Bước tiếp theo (Next Steps)

- [ ] Người dùng test giao diện **Safari** mới qua `Launch-SenBrowser.cmd` (chuyển Dark/Light mode, Settings, mở nhiều tab, ngủ đông tab).
- [ ] Chạy `.\scripts\package.ps1` để chạy test, build `--release` (LTO + `opt-level = "z"` + `strip = true`) và đóng gói hoàn chỉnh vào `dist/SenBrowser/`.

---

## 5. 📜 Lịch sử đã chỉnh sửa (Project History)

- Khởi tạo dự án trình duyệt nhẹ RAM bằng Rust, chọn nhân WebKit WinCairo chạy native trên Windows và đổi tên thành **Sen Browser**.
- Cài đặt bộ runtime WebKit WinCairo vào dự án, viết lớp Rust FFI (`WebKit2.dll`), khắc phục lỗi FFI/khởi động và tối ưu RAM qua `WKContextRef` dùng chung + ngủ đông tab nền.
- Tổ chức lại thư mục repo chuẩn ứng dụng trình duyệt (`assets/`, `scripts/`, `build.rs`, `engine/`, `features/`, `ui/`, `Launch-SenBrowser.cmd`).
- Thiết kế giao diện phong cách **Safari** kết hợp tông màu hồng sen, bổ sung animation trình duyệt, đồng bộ 100% logo & favicon bông sen 5 cánh (Start Page, tab, thanh tiêu đề, Taskbar, `.exe`) và gỡ bỏ nhãn dev.
- Xây dựng `sen://settings` (đồng bộ Dark/Light mode, sửa `<select>` Dark Mode), thêm Import dữ liệu từ trình duyệt khác, Vault mã hóa E2EE, Đăng ký/Đăng nhập (Profile Card + Vault Viewer) và **Sen Sync Server** bằng Rust (`axum` + `SQLite` + `Argon2id`).
- Sửa lỗi tắt tab làm tắt cả trình duyệt và loại bỏ chớp đen-trắng khi mở tab mới.
- Tích hợp 5 tính năng từ **Zen Browser** (`Split View`, `Compact Mode`, `Workspaces + Auto-Hibernate`, `Glance`, `Command Palette`).
- Viết lại `README.md` chuẩn repo chuyên nghiệp, lập `changelog.md`, đổi tên thư mục dự án thành `Sen-Browser`, đóng gói release (`dist/SenBrowser/` & `dist/SenSyncServer/`) và đẩy lên GitHub `chusaubanh/Sen-Browser`.
- Xây dựng trang quản lý mật khẩu riêng (`sen://passwords`) có khóa Master Passphrase, chống brute-force, tự khóa sau 2 phút và tự động điền mật khẩu (`Ctrl+Shift+F`) theo origin an toàn.
