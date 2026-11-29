# Báo cáo sửa lỗi Sen Browser

Ngày 28/11/2026

## Chuẩn bị ký mã cho bản Windows · 29/11/2026

Mã Sen dùng MIT. Các thành phần đi kèm giữ giấy phép gốc. GitHub Actions tạo bộ cài và gói ZIP từ mã nguồn, chạy kiểm thử, rồi lưu bản kiểm kê SHA-256 và trạng thái Authenticode. Bộ cài và ứng dụng Sen dùng cùng mã phiên bản Windows.

Lần chạy tại commit `a1eeb85` qua 23 kiểm thử trình duyệt và 3 kiểm thử máy chủ đồng bộ. Bản kiểm kê ghi nhận 67 tệp. Đã đối chiếu SHA-256 của cả năm tệp build tải từ GitHub Actions và kiểm tra giấy phép MIT trong hai gói ZIP. [Kết quả GitHub Actions](https://github.com/chusaubanh/Sen-Browser/actions/runs/46227336925)

Quy trình này tạo bản build chưa ký để chuẩn bị xác minh nguồn gốc. Hồ sơ SignPath cần thông tin liên hệ, người duyệt bản ký và xác thực đa yếu tố của thành viên. Ba tiến trình WebKit WinCairo từ Playwright hiện chưa ký. Cần xác nhận phương án với SignPath và kiểm thử phần này trên Windows 11 bật Smart App Control. [Điều kiện SignPath](https://signpath.org/terms) · [Tích hợp GitHub Actions](https://docs.signpath.io/trusted-build-systems/github)

## Preview 3 cài WebKit trong trình cài đặt

Bộ cài công khai tải WebKit revision 2388 qua HTTPS từ CDN của Playwright và kiểm tra SHA-256 trước khi giải nén. Internet cần trong lúc cài. Lối tắt Start mở trực tiếp `sen-browser.exe` với runtime đã đặt cạnh ứng dụng. Gói công khai dùng cơ chế này trong khi gói offline còn chờ rà soát các giấy phép phân phối.

Kiểm thử trên Windows xác nhận SHA-256 của runtime đã cài, đích lối tắt Start, mở Sen từ runtime cục bộ với proxy Internet không truy cập được, khôi phục tab và tải tệp từ máy chủ loopback, rồi gỡ runtime và lối tắt. Preview 3 tiếp tục là bản chưa ký số.

## Bộ cài Windows có sẵn WebKit

Bản thử `SenBrowser-Setup-Offline-Windows-x64.exe` chứa WebKit WinCairo revision 2388. Bộ cài tạo lối tắt menu Start trỏ thẳng đến `sen-browser.exe`. Gói có dung lượng 46.595.621 byte.

Đã cài vào thư mục thử trên Windows, đối chiếu SHA-256 của runtime sau khi giải nén và mở Sen bằng hồ sơ tạm với proxy HTTP/HTTPS trỏ đến cổng loopback đóng. Sen phục hồi phiên rồi tải đúng tệp từ máy chủ loopback. Đã xác nhận gỡ cài đặt xóa runtime, lối tắt và mục gỡ cài đặt Windows. Bộ test trình duyệt đạt 23/23 và máy chủ đồng bộ đạt 3/3. Lần build đầu gặp lỗi kết nối loopback trong test cầu MCP. Lần chạy lại đã qua đầy đủ.

Chạy `scripts/package.ps1 -BundleWebKit -InnoSetupCompiler <đường-dẫn-ISCC.exe>` để tạo gói thử. Quy trình có tùy chọn `-WindowsSignTool` và `-SigningThumbprint` để ký tệp Sen và bộ cài bằng chứng chỉ trong kho CurrentUser, kèm dấu thời gian. Đã kiểm tra cấu hình Inno Setup và trường hợp thiếu chứng chỉ. Máy hiện thiếu chứng chỉ ký mã nên chưa chạy quy trình ký đầu cuối.

Trước khi phát hành gói offline, cần kiểm tra giấy phép và nguồn tương ứng của runtime đi kèm. Các tiến trình WebKit trong bản hiện tại cũng chưa có chữ ký. [Giấy phép WebKit](https://webkit.org/licensing-webkit/) · [Điều khoản phân phối Visual C++](https://learn.microsoft.com/cpp/windows/redistributing-visual-cpp-files)

## Đo bộ nhớ khi tab nền ngủ

Đo trên Windows 11 build 26200, Intel Core i5-10400F và RAM 32 GiB, bằng tệp thực thi Sen Browser Preview 2. Mỗi lượt chạy bắt đầu bằng hồ sơ tạm và tải đủ 8 tab từ máy chủ HTTP cục bộ. Mỗi trang giữ một bộ đệm JavaScript 4 MiB và tạo 400 mục HTML.

Ở lượt thử, dùng nút **RAM Lite** để cho 7 tab nền ngủ. Ở lượt đối chứng, giữ nguyên 8 tab. Cả hai lượt tắt chế độ ngủ tự động và dùng cùng thời điểm lấy mẫu. Sau khi đo, mở lại tab đầu. Lượt thử chỉ hợp lệ nếu máy chủ nhận tín hiệu trang tải lại, còn tab ở lượt đối chứng vẫn dùng trang đã tải.

Mỗi giá trị là trung vị của 5 mẫu lấy cách nhau 1 giây. Phép đo sau bắt đầu 10 giây sau thao tác RAM Lite hoặc thời điểm tương ứng ở lượt đối chứng. Chỉ số chính là **Private Working Set**, bộ nhớ vật lý riêng đang được dùng bởi Sen và các tiến trình con. Tệp kết quả của script cũng ghi bộ nhớ riêng đã commit. [Chỉ số bộ nhớ trên Windows](https://learn.microsoft.com/en-us/windows/win32/memory/memory-performance-information)

| Cặp đo | RAM Lite trước | RAM Lite sau | Giảm | Đối chứng trước | Đối chứng sau | Giảm |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 286,55 MiB | 89,62 MiB | 68,72% | 291,20 MiB | 281,79 MiB | 3,23% |
| 2 | 287,58 MiB | 90,26 MiB | 68,61% | 287,45 MiB | 278,73 MiB | 3,03% |
| 3 | 291,32 MiB | 89,77 MiB | 69,19% | 291,92 MiB | 282,61 MiB | 3,19% |

RAM Lite giảm trung vị **197,32 MiB mỗi lượt**, tương đương **68,72%** theo trung vị của ba tỷ lệ giảm. Ở đối chứng, trung vị giảm **3,19%**. Cả ba lượt RAM Lite đều xác nhận tab đầu tải lại khi được mở.

Chạy lại trên Windows bằng Python và bản Sen có thư mục WebKit đã cài:

```powershell
python scripts/benchmark-ram.py dist/SenBrowser/sen-browser.exe --output target/ram-preview2.json
```

Đây là phép đo trên một máy với trang thử tổng hợp. Số RAM thực tế thay đổi theo trang đang mở, phiên bản WebKit và áp lực bộ nhớ của hệ thống.

## Bản preview mới nhất

| Hạng mục | Kết quả kiểm tra |
| --- | --- |
| Phục hồi phiên | Chạy `Launch-SenBrowser.cmd` trên Windows với hồ sơ tạm có file phiên chính bị cắt giữa chừng. Sen đọc bản dự phòng, mở workspace Work và truy cập đúng URL của tab đã lưu. |
| Tải tệp | Tab được phục hồi nhận một tệp đính kèm HTTP từ máy chủ cục bộ. Đã chọn đường dẫn trong hộp thoại Save As, đối chiếu từng byte và đọc lại dấu nguồn Internet `ZoneId=3` trên tệp đã lưu. |
| WebKit | Bản trong dự án và bản cache của WinCairo revision 2388 có cùng SHA-256 toàn bộ runtime theo manifest. Script cài đặt và script đóng gói kiểm tra giá trị này. |
| Kiểm thử tự động | 23/23 test trình duyệt và 3/3 test máy chủ sync đạt. Bản debug dùng bởi launcher đã build thành công. |

Mục Downloads hiển thị lượt tải của workspace hiện tại trong phiên đang mở. Hai thao tác còn cần kiểm thử trực tiếp là hủy một lượt tải đang truyền và bấm Reload sau khi tiến trình render của tab dừng. Đồng bộ nền giữa hai máy thật và phân phối bản cập nhật có chữ ký vẫn là các hạng mục tiếp theo. Đợt này chỉ tạo bản debug để dùng thử.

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
- Gói WinCairo đang dùng thiếu chức năng chạy Safari Web Extensions. Bộ biên dịch luật chặn nội dung cũng bị tắt trong DLL này.

Đợt cập nhật này đạt 15/15 kiểm thử browser và 3/3 kiểm thử sync server. Bản release đã được đóng gói thành `dist/SenBrowser/sen-browser-data-preview.exe`. Một lần chạy trung gian đã hiển thị trình duyệt rồi thoát với lỗi trong `WebKit2.dll`. Mã hiện tại dùng vòng đời đóng cửa sổ của WinCairo để giải phóng WebView. Thao tác chọn tệp và đóng ứng dụng ở bản cuối vẫn cần kiểm tra trực tiếp trên Windows.

## Bản debug có workspace, đồng bộ tab và uBlock Origin Core

- Sen lưu thứ tự tab, workspace hiện hành và trạng thái Split View trên máy. Khi mở lại trình duyệt, các tab ngoài vùng đang xem được tải khi người dùng chọn. Push Sync đưa bản chụp của mỗi thiết bị vào vault mã hóa. Pull Sync tải bản chụp đã lưu và Workspaces mở bản sao bên cạnh phiên đang dùng.
- Sen Shield dùng uBlock Origin Core `0.1.30` với EasyList và EasyPrivacy cho điều hướng trang và iframe. Các luật fetch, XHR và CSS có sẵn tiếp tục do Sen xử lý. WinCairo chưa chuyển ảnh, stylesheet và các tài nguyên con khác qua uBlock Core.
- Đã build bản debug cho `Launch-SenBrowser.cmd`. Sen Browser đạt 17/17 test, Sen Sync Server đạt 3/3 test. Worker uBlock trả kết quả đúng với luật chặn, ngoại lệ và phân biệt cùng trang với bên thứ ba. EasyList và EasyPrivacy nạp thành công. Đồng bộ đầu cuối trên hai máy Windows và giao diện chặn quảng cáo trực tiếp vẫn cần xác nhận. Phần cập nhật này mới có trong bản debug cục bộ.

## Kiểm tra cách ly workspace và kết nối MCP

- Trước khi sửa, Sen nhóm tab theo workspace nhưng WebKit vẫn dùng chung kho dữ liệu web. Giờ mỗi workspace dùng một kho riêng cho các tab, Glance và Split View. Main dùng hồ sơ cũ để giữ phiên đăng nhập sẵn có. Tài khoản Sen Sync và vault dùng chung trong ứng dụng.
- Sen ghi lại thiết bị và workspace nguồn khi mở bản sao đồng bộ. Lần mở tiếp theo dùng lại bản sao đó và thêm các URL mới. Các bản sao tạo trước thay đổi này giữ nguyên vì chưa có mã thiết bị nguồn để đối chiếu.
- Hai hồ sơ WinCairo được kiểm tra bằng trang loopback. Sau khi một hồ sơ nhận cookie và ghi Local Storage, hồ sơ kia không đọc được hai giá trị này. Kết quả lặp lại sau khi khởi động WebKit trong tiến trình mới.
- Bộ chuyển MCP đã qua kiểm thử khởi tạo, liệt kê công cụ, gọi công cụ và trả lỗi. Cầu Rust đã kiểm tra token, workspace đang chọn và việc thu hồi quyền. Chưa thử thao tác trên một MCP client cụ thể.
- Bộ kiểm thử đạt 21/21 cho trình duyệt và 3/3 cho Sen Sync Server.
