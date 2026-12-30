# Vòm

App "notch" ở mép trên màn hình cho Windows 10/11, viết bằng Rust. Rê chuột lên để mở, rời chuột để đóng, Alt+` để mở và giữ, bấm lần nữa để đóng.

![Tab Nhà của Vòm](assets/nha.png)

## Cài đặt

Vào [trang phát hành](https://github.com/NhatLinh056/Vom/releases/latest), tải một trong hai:

- **Vom-Setup.exe**: bộ cài. Chỉ cài cho tài khoản đang dùng, không cần quyền quản trị, gỡ trong Settings > Apps như app khác.
- **Vom.exe**: bản chạy thẳng, để đâu cũng được.

Vòm chưa có chữ ký số nên Windows có thể hiện "Windows protected your PC". Bấm **More info**, rồi **Run anyway**.

## Cập nhật

Vài tiếng một lần Vòm hỏi GitHub xem có bản mới không. Có thì tải về, đối chiếu mã SHA-256 mà GitHub công bố, thay file, và mở lại lúc rảnh: không khi đang chơi game toàn màn hình, nghe nhạc, hẹn giờ hay mở notch. Tắt được trong Cài đặt; ở đó cũng có nút "Tìm bản mới". Mở tay một bản khác thì bản đang chạy tự lưu và nhường chỗ.

Trong Cài đặt: bấm một tab để ẩn hoặc hiện, kéo để đổi thứ tự.

Đây là bản viết mới từ đầu, lấy cảm hứng từ thể loại app notch như Nusa. Không dùng code, hình hay chữ của Nusa.

## Lịch Google

Trong Cài đặt bấm "Kết nối Google Calendar". Trang cài đặt lịch của Google mở ra:

1. Cột bên trái: bấm vào tên lịch muốn nối.
2. Kéo gần cuối trang, tìm "Địa chỉ bí mật ở định dạng iCal".
3. Bấm nút sao chép. Vòm thấy link và tự nối.

Vòm chỉ xem bộ nhớ tạm trong lúc chờ (tối đa 5 phút, bấm Hủy là dừng) và chỉ giữ lại link lịch Google. Lịch cập nhật mỗi phút và mỗi khi mở notch (lịch quá lớn hoặc đang lỗi mạng thì 5 phút), nhắc trước 10 phút. Ai có link này đều đọc được lịch, nên đừng gửi cho người khác; lỡ lộ thì bấm Đặt lại ngay trong trang đó của Google.

Nâng cao, để thêm sự kiện bằng cách gõ ở tab Hôm nay và cập nhật 5 giây một lần: bấm dòng "Nâng cao", rồi "Tạo" (trang Google Cloud: tạo dự án, chọn Desktop app), kéo file JSON tải về vào Cài đặt, bấm "Đăng nhập Google". Client secret và mã đăng nhập được Windows mã hóa; "Đăng xuất" thì Vòm báo Google hủy mã.

## Lời bài hát

Lời lấy từ LRCLIB và chạy theo vị trí mà app nhạc báo cho Windows. App nào không báo vị trí thì Vòm tự đếm từ lúc bài hiện ra. Lệch thì bấm vào câu đang hát (lăn chuột để tìm câu) hoặc đổi sang bản lời khác.

Hình con mắt trong tab Nhạc tắt hẳn phần nhạc trên notch thu nhỏ.

## Tải file và tai nghe

Trình duyệt tải xong một file vào thư mục Downloads thì notch báo; bấm vào để mở thư mục, file đã được chọn sẵn. Vòm nhận ra nhờ trình duyệt đổi tên file tạm (.crdownload, .part) thành tên thật, nên file chép tay vào không bị báo nhầm. Nơi tải khác thư mục Downloads thì không thấy.

Tai nghe Bluetooth có báo pin cho Windows thì phần trăm pin hiện ở góc trên khi mở notch, hiện một lần khi vừa kết nối, và nhắc khi còn 15%. Tai nghe nào mà Settings của Windows không hiện pin thì Vòm cũng không biết.

## Đóm

Chiếc đèn lồng nhỏ treo dưới notch, nhân vật vẽ riêng cho Vòm. Bấm để chọc, kéo để đung đưa. Trong Cài đặt chọn: khi mở notch, luôn treo, hoặc ẩn. Mỗi khi Vòm khởi động, hoặc máy vừa ngủ dậy, Đóm thả xuống, thắp sáng, xoay vòng và báo hôm nay có gì. Muốn có màn chào mỗi lần mở máy thì bật "Chạy cùng Windows".

## Build

Trên Windows: cài Rust từ rustup.rs rồi `cargo build --release`, file ra ở `target\release\vom.exe`.

Từ Linux: `apt install mingw-w64`, `rustup target add x86_64-pc-windows-gnu`, `cargo build --release --target x86_64-pc-windows-gnu`.

Bộ cài: `makensis -DVERSION=… -DEXE=… -DOUT=… installer/vom.nsi` (đường dẫn tính từ thư mục `installer`).

GitHub tự chạy test, dựng app và bộ cài, rồi cài thử trên Windows sau mỗi lần đẩy mã. Để phát hành: sửa phiên bản trong `Cargo.toml`, đẩy lên `main`, vào tab Actions, chọn "Dựng Vòm", bấm "Run workflow".

`cargo test` chạy test. `vom --shot THƯ_MỤC` chụp mọi màn hình với dữ liệu giả.

## Cấu trúc

- `src/core/`: logic thuần, có test (âm lịch, lịch iCal, lời nhạc, hẹn giờ, đọc giờ trong việc cần làm)
- `src/platform/windows.rs`: mọi thứ gọi vào Windows
- `src/net.rs`: mọi kết nối ra ngoài
- `src/update.rs`: tìm, kiểm tra và thay bản mới
- `installer/`: bộ cài và kịch bản thử trên Windows
- `src/live.rs`: trạng thái chung và các luồng nền
- `src/ui/`: giao diện

## Dữ liệu và mạng

Dữ liệu nằm ở `%APPDATA%\Vom`. Link lịch và đăng nhập Google được Windows mã hóa theo tài khoản.

App chỉ gọi ra ngoài tới: LRCLIB (tên bài và nghệ sĩ, tắt được), Open-Meteo (thành phố đã nhập), link lịch đã dán, Google (khi đã đăng nhập), và GitHub (hỏi và tải bản mới, tắt được).
