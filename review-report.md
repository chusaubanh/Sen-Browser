# Báo cáo sửa lỗi Sen Browser

Ngày 28/11/2026

Đợt sửa xử lý sáu vấn đề từ review trước và cập nhật giao diện cửa sổ theo ảnh tham chiếu.

## Các lỗi đã xử lý

| Mức | Vấn đề | Thay đổi |
| --- | --- | --- |
| P1 | Trang web dùng chung kênh lệnh với giao diện trình duyệt | WebView nội bộ được gán vai trò và token riêng. Rust kiểm tra quyền theo vai trò, bỏ sự kiện từ WebView đã đóng và lấy URL của trang từ WebKit. Dữ liệu vault chỉ được trả cho WebView Settings gửi yêu cầu. |
| P1 | Nhập dữ liệu sau khi khởi động lại có thể ghi đè vault đã lưu | Xem, nhập và đồng bộ mở vault bằng passphrase. Thao tác gộp khóa file, đọc bản trên đĩa, ghi file tạm rồi thay thế file đích. Sai passphrase, dữ liệu lỗi và lỗi lưu được báo cho người dùng. |
| P1 | Vault Viewer dùng HTML để hiển thị tên từ dữ liệu nhập | Tên và tên người dùng được render dưới dạng văn bản. Nút sao chép báo lỗi nếu thao tác clipboard thất bại. |
| P1 | Sync từ xa cho phép truyền thông tin xác thực qua HTTP | Máy chủ từ xa phải dùng HTTPS. HTTP chỉ dùng cho loopback, với proxy môi trường bị tắt. Client cũng tắt tự động theo chuyển hướng. |
| P1 | Thiết bị cũ có thể ghi đè blob mới hơn | Client tải và gộp dữ liệu mới nhất trước khi push. Hai bản server Rust và Python yêu cầu phiên bản qua `If-Match`. Phiên bản đã cũ bị từ chối bằng HTTP 412. Khi client chưa có phiên bản cấu hình phù hợp, push giữ cấu hình trên server và hiển thị thông báo. |
| P2 | Split View và thao tác đóng tab chọn tab ở workspace khác | Pane thứ hai, tab thay thế và Ctrl+Tab dùng danh sách tab của workspace hiện hành. Đóng tab cuối mở một New Tab trong workspace đó. Khi người dùng chủ động chọn tab ở workspace khác từ Command Palette, workspace chuyển theo tab. |

## Giao diện và chuyển động

- Thanh công cụ Sen chứa cả thanh địa chỉ lẫn các nút thu nhỏ, phóng to, khôi phục và đóng cửa sổ. Biểu tượng Sen và khoảng trống trên thanh công cụ là vùng kéo. Các nút theo giao diện sáng/tối và thanh địa chỉ co lại khi cửa sổ hẹp.
- Mở/đóng tab, đổi workspace, Compact Mode, Command Palette và Vault Viewer có chuyển động ngắn. Ứng dụng tôn trọng cài đặt giảm chuyển động của hệ thống.
- Thanh tab giữ lại các phần tử đang hiển thị thay vì dựng lại sau mỗi cập nhật trang. Tải lại trạng thái được gộp theo khung hình, và WebView chỉ đổi kích thước hoặc trạng thái hiển thị khi giá trị thực sự thay đổi. Lệnh đóng tab gửi ngay khi nhấn nút.

## Tương thích và sử dụng

- File vault hiện có vẫn dùng cùng định dạng mã hóa. Sau khi khởi động lại, nhập passphrase và mở Vault Viewer để tải mật khẩu, bookmark và chỉ mục bookmark của Command Palette.
- Nâng cấp trình duyệt cùng Sync Server. Client mới yêu cầu server trả `ETag`, còn server mới yêu cầu push có `If-Match`. Server Python vẫn đọc blob lưu theo định dạng cũ.
- Nếu push gặp xung đột phiên bản, thao tác lại để client lấy và gộp phiên bản mới nhất. Nếu ứng dụng báo đã giữ cấu hình trên server, Pull trước khi sửa lại và đưa cấu hình cục bộ lên.

## Trạng thái kiểm thử

| Kiểm tra | Kết quả |
| --- | --- |
| Sen Browser | 11/11 unit test đạt. Build release thành công. |
| Sen Sync Server Rust | 3/3 test đạt, gồm kiểm tra phiên bản và phản hồi endpoint. Build release thành công. |
| Sen Sync Server Python | Handler xử lý đúng bản rỗng, thiếu phiên bản, phiên bản cũ, phiên bản hiện tại và đọc được blob cũ. |
| Giao diện HTML/JS | Kiểm tra bằng Node xác nhận thanh tab giữ lại phần tử, Palette giữ lại kết quả khi di chuyển bằng phím, giảm chuyển động và IPC của các nút cửa sổ. |
| Gói Windows Preview | Hai file thực thi khớp SHA-256 với bản release. DLL đi kèm khớp runtime trong workspace và có đủ các symbol WebKit mà ứng dụng dùng. |

Phiên kiểm thử Windows ghi nhận màn hình đen ở một lần mở bản debug trung gian. Mã sau đó thay đổi cách nạp HTML nội bộ và chỉ hiện cửa sổ sau khi đã tạo, bố trí các WebView. Phiên điều khiển giao diện đã dừng trước khi xác nhận bản Preview trực tiếp trên Windows.

Các luồng cần xác nhận trước khi phát hành gồm khởi động WebKit, kéo và đổi kích thước cửa sổ, phóng to và khôi phục, Glance với Alt+Click và Escape, và đồng bộ đầu cuối giữa hai thiết bị.

## Nhập dữ liệu và phục hồi sau khi cài lại

- Settings dùng hộp thoại Windows cho CSV, HTML, JSON, ZIP từ Safari và bản sao `.sen-sync`. Rust đọc file và lưu vault mã hóa. Luồng tự động tìm bookmark trong profile mặc định và các profile phụ của Chrome, Edge và Brave.
- Safari ZIP nhập bookmark và mật khẩu ngay trong bộ nhớ. Lịch sử, tiện ích, thẻ thanh toán, OTP và ghi chú mật khẩu nằm ngoài phạm vi nhập hiện tại.
- Người dùng có thể chọn nơi lưu bản sao `.sen-sync`. Trên máy mới, họ có thể nhập bản sao bằng passphrase cũ hoặc đăng nhập vào cùng Sen Sync Server rồi Pull dữ liệu đã Push.
- Một bản phát hành dùng tài khoản chung cần địa chỉ HTTPS ổn định và dịch vụ Sen Sync Server đang vận hành. `SEN_SYNC_SERVER_URL` cho phép bản build điền sẵn địa chỉ. Kiểm thử server xác nhận đăng ký ở một thiết bị, đăng nhập tạo token riêng ở thiết bị thứ hai và tải lại bản đồng bộ từ cùng tài khoản.
- Gói WinCairo đang dùng thiếu chức năng chạy Safari Web Extensions. Bộ biên dịch luật chặn nội dung cũng bị tắt trong DLL này. Các mốc phát triển để Sen trở thành trình duyệt dùng hằng ngày trên Windows được ghi trong README.

Đợt cập nhật này đạt 15/15 kiểm thử browser và 3/3 kiểm thử sync server. Bản release đã được đóng gói thành `dist/SenBrowser/sen-browser-data-preview.exe`. Một lần chạy trung gian đã hiển thị trình duyệt rồi thoát với lỗi trong `WebKit2.dll`. Mã hiện tại dùng vòng đời đóng cửa sổ của WinCairo để giải phóng WebView. Thao tác chọn tệp và đóng ứng dụng ở bản cuối vẫn cần kiểm tra trực tiếp trên Windows.
