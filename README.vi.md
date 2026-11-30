<div align="center">
  <img src="assets/sen.svg" alt="Biểu tượng hoa sen" width="80" height="80" />
  <h1>Sen Browser</h1>
  <p>Trình duyệt Windows gọn nhẹ với thanh công cụ gọn và chế độ ngủ tab.</p>
  <p><a href="https://sen-browser.vercel.app/vi/">Trang chủ</a> · <strong><a href="https://github.com/chusaubanh/Sen-Browser/releases/download/v0.1.0-preview.3/SenBrowser-Setup-Windows-x64.exe">Tải cho Windows</a></strong> · <a href="README.md">English</a></p>
</div>

## Vì sao có Sen?

Vài tab để quên cũng có thể giữ trang trong bộ nhớ. Sen là trình duyệt WebKit cho Windows, có thể cho những tab không dùng đến ngủ và tải lại khi bạn quay lại. Sen cũng mở lại nhóm tab bạn đang dùng ở phiên trước.

- Dùng chế độ gọn để dành thêm chỗ cho trang web.
- Đặt hai trang cạnh nhau khi vừa làm việc vừa cần xem tài liệu.
- Nhập dấu trang và mật khẩu từ tệp xuất của trình duyệt cũ vào kho mã hóa trên máy.

## Dùng thử trên Windows

Chạy bộ cài trên Windows 10 hoặc 11 (64-bit), rồi mở **Sen Browser** từ menu Start. Bộ cài cần Internet để tự tải và kiểm tra WebKit. Cài xong, Sen mở trực tiếp. Bản portable và máy chủ đồng bộ tự triển khai có trên trang phát hành. [GitHub Releases](https://github.com/chusaubanh/Sen-Browser/releases)

Nếu gặp lỗi, hãy ghi lại phiên bản Windows và các bước dẫn đến lỗi. [Gửi góp ý](https://github.com/chusaubanh/Sen-Browser/issues)

## Bản thử nghiệm macOS

Bản macOS dùng WebKit có sẵn trong hệ điều hành và có quy trình build riêng trong cùng repo. Bản thử hỗ trợ duyệt web, mở tab, khôi phục phiên và cho tab nền ngủ thủ công. Các tính năng như tách workspace, chặn quảng cáo, kho mã hóa và đồng bộ chưa có trong bản macOS.

Trên Mac có Xcode Command Line Tools, chạy `bash scripts/package-macos.sh` để tạo DMG universal cho macOS 13 trở lên. Script ký ad hoc và kiểm tra trang mở đầu trên WebKit hệ thống. Phát hành công khai cần ký Developer ID và gửi Apple notarize. [Các bản build macOS](https://github.com/chusaubanh/Sen-Browser/actions/workflows/macos-build.yml)

Mã nguồn do Sen phát triển dùng [giấy phép MIT](LICENSE). Thành phần bên thứ ba giữ giấy phép gốc.
