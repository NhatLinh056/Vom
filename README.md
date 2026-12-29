# Vòm

App "notch" ở mép trên màn hình cho Windows 10/11, viết bằng Rust. Rê chuột lên để mở, rời chuột để đóng, Alt+` để mở ô Hỏi.

Trong Cài đặt: bấm một tab để ẩn hoặc hiện, kéo để đổi thứ tự.

Đây là bản viết mới từ đầu, lấy cảm hứng từ thể loại app notch như Nusa. Không dùng code, hình hay chữ của Nusa.

## Build

Trên Windows: cài Rust từ rustup.rs rồi `cargo build --release`, file ra ở `target\release\vom.exe`.

Từ Linux: `apt install mingw-w64`, `rustup target add x86_64-pc-windows-gnu`, `cargo build --release --target x86_64-pc-windows-gnu`.

`cargo test` chạy test. `vom --shot THƯ_MỤC` chụp mọi màn hình với dữ liệu giả.

## Cấu trúc

- `src/core/`: logic thuần, có test (âm lịch, tính toán, lời nhạc, hẹn giờ, đọc giờ trong việc cần làm)
- `src/platform/windows.rs`: mọi thứ gọi vào Windows
- `src/net.rs`: mọi kết nối ra ngoài
- `src/live.rs`: trạng thái chung và các luồng nền
- `src/ui/`: giao diện

## Dữ liệu và mạng

Dữ liệu nằm ở `%APPDATA%\Vom`. Lịch sử clipboard chỉ ở trong bộ nhớ, trừ mục đã ghim; bỏ qua thứ mà trình quản lý mật khẩu đánh dấu là riêng tư. Khóa Gemini được Windows mã hóa theo tài khoản.

App chỉ gọi ra ngoài tới: LRCLIB (tên bài và nghệ sĩ, tắt được), Open-Meteo (thành phố đã nhập), open.er-api.com (khi đổi tiền), Gemini (khi hỏi hoặc dịch, bằng khóa của người dùng).
