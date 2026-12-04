<div align="center">
  <img src="assets/sen.svg" alt="Biểu tượng hoa sen" width="80" height="80" />
  <h1>Sen Browser</h1>
  <p>Trình duyệt WebKit gọn nhẹ cho Windows và Mac.</p>
  <p><strong><a href="https://sen-browser.vercel.app/vi/">Tải Sen</a></strong> · <a href="https://github.com/chusaubanh/Sen-Browser/releases">Các bản phát hành</a> · <a href="README.md">English</a></p>
</div>

## Vì sao có Sen?

Sen bắt đầu từ những buổi mình chạy ba AI agent, mở thêm vài ứng dụng làm việc và vẫn cần trình duyệt để tra tài liệu. Máy có 32 GB RAM mà lúc đó vẫn thấy thiếu. Mình muốn giữ các tab đang làm dở và giải phóng bộ nhớ của những trang chưa cần đến. Sen có thể cho tab ngủ, tải lại khi bạn quay về và mở lại các tab từ phiên trước.

## Dùng thử Sen

- **Windows 10 và 11 (x64).** Preview 3 có chế độ tự cho tab ngủ, chia đôi màn hình, workspace tách riêng và kho mã hóa cho dấu trang, mật khẩu đã nhập. Bộ cài cần Internet để tải và kiểm tra WebKit. Smart App Control có thể chặn bộ cài chưa ký số. [Bản Windows](https://github.com/chusaubanh/Sen-Browser/releases/tag/v0.1.0-preview.3)
- **macOS 13 trở lên.** Preview 1 là tệp DMG dùng chung cho Apple Silicon và Intel. Bản này dùng WebKit có sẵn trên Mac, hỗ trợ duyệt web, khôi phục phiên và cho tab nền ngủ thủ công. Gatekeeper có thể chặn vì bản thử chưa được Apple notarize. [Bản macOS](https://github.com/chusaubanh/Sen-Browser/releases/tag/v0.1.0-macos-preview.1)

Nút tải trên website chọn bản phù hợp với thiết bị. Bạn cũng có thể mở danh sách tải để chọn bản khác. Bản Windows portable và máy chủ đồng bộ tự triển khai được phát hành riêng. [Tất cả bản tải](https://sen-browser.vercel.app/vi/#install) · [Bản portable và máy chủ đồng bộ](https://github.com/chusaubanh/Sen-Browser/releases/tag/v0.1.0-preview.2)

## Góp ý cho Sen

Hãy thử với những trang bạn hay mở. Nếu tab ngủ mở lại quá lâu, trang hiển thị sai hoặc có mục Cài đặt khó hiểu, mình muốn nghe bạn đã gặp gì. Khi báo lỗi, bạn có thể kèm hệ điều hành, phiên bản Sen và các bước dẫn đến lỗi. [Gửi góp ý](https://github.com/chusaubanh/Sen-Browser/issues) · [Nhánh phát triển macOS](https://github.com/chusaubanh/Sen-Browser/tree/codex/macos-preview)

## Bản thử nghiệm macOS

Bản macOS dùng WebKit có sẵn trong hệ điều hành và có quy trình build riêng trong cùng repo. Bản thử hỗ trợ duyệt web, mở tab, khôi phục phiên và cho tab nền ngủ thủ công. Các tính năng như tách workspace, chặn quảng cáo, kho mã hóa và đồng bộ chưa có trong bản macOS.

Trên Mac có Xcode Command Line Tools, chạy `bash scripts/package-macos.sh` để tạo DMG universal cho macOS 13 trở lên. Script ký ad hoc và kiểm tra trang mở đầu trên WebKit hệ thống. Phát hành công khai cần ký Developer ID và gửi Apple notarize. [Các bản build macOS](https://github.com/chusaubanh/Sen-Browser/actions/workflows/macos-build.yml)

Mã nguồn do Sen phát triển dùng [giấy phép MIT](LICENSE). Thành phần bên thứ ba giữ giấy phép gốc.
