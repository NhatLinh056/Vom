# Kỹ thuật

## Build

Trên Windows: cài Rust từ [rustup.rs](https://rustup.rs) rồi chạy `cargo build --release`. File ra ở `target\release\vom.exe`.

Từ Linux:

```sh
sudo apt install mingw-w64 nsis
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

Bộ cài (đường dẫn tính từ thư mục `installer`):

```sh
makensis -DVERSION=1.7.0 -DEXE=../vom.exe -DOUT=../Vom-Setup.exe installer/vom.nsi
```

`cargo test` chạy test. `vom --shot THƯ_MỤC` chụp mọi màn hình với dữ liệu giả; hình trong README lấy từ đó.

## Cấu trúc

| Chỗ | Có gì |
|---|---|
| `src/core/` | Logic thuần, có test: âm lịch, lịch iCal, lời nhạc, hẹn giờ, đọc giờ trong việc cần làm |
| `src/platform/` | Mọi thứ gọi vào Windows: cửa sổ, vẽ bằng Direct3D 11, nhạc, âm lượng, pin, thư mục Downloads |
| `src/net.rs` | Kết nối ra ngoài |
| `src/google.rs` | Đăng nhập và đồng bộ Google Calendar |
| `src/bridge.rs`, `src/bridge.js` | Thêm sự kiện qua đoạn Apps Script trong tài khoản của người dùng |
| `src/update.rs` | Tìm, kiểm tra và thay bản mới |
| `src/live.rs` | Trạng thái chung và các luồng nền |
| `src/store.rs` | Cài đặt và dữ liệu trên máy |
| `src/ui/` | Giao diện, Đóm (`pet.rs`) và Mây (`pet/cat.rs`) |
| `installer/` | Bộ cài, và kịch bản cài thử trên Windows |

Vòm vẽ bằng Direct3D 11. Lần đầu, Vòm nhìn lại màn hình xem notch có hiện thật không. Thấy rồi thì ghi tên card vào `%APPDATA%\Vom\direct3d.txt` và không kiểm tra nữa. Tìm vài giây không thấy thì mở lại bằng OpenGL và ghi vào `opengl.txt`; lần mở sau vẫn thử Direct3D thêm một lần.

## Phát hành

Mỗi lần đẩy mã lên `main`, GitHub chạy test, dựng app và bộ cài, rồi cài, mở, cài đè và gỡ thử trên một máy Windows.

Để phát hành: sửa `version` trong `Cargo.toml`, ghi điểm mới vào `CHANGELOG.md`, đẩy lên `main`, vào [Actions > Dựng Vòm](https://github.com/NhatLinh056/Vom/actions/workflows/build.yml), bấm **Run workflow**. Bước thử hỏng thì không có bản nào được phát hành.

## Tự cập nhật

Một phút sau khi mở, rồi 6 tiếng một lần, Vòm đọc `cap-nhat.json` của bản phát hành mới nhất trên GitHub (lỗi thì 20 phút sau thử lại). File này do bước phát hành tạo ra, tải nó không tính vào giới hạn 60 lần hỏi API mỗi giờ của mỗi mạng; bản nào thiếu nó thì Vòm mới hỏi API. Có bản mới thì tải `Vom.exe`, đối chiếu SHA-256 ghi trong đó, đổi tên file đang chạy thành `.old` và đặt file mới vào chỗ cũ. Vòm mở lại khi rảnh: notch đang đóng, không có app toàn màn hình, không có nhạc, hẹn giờ hay thông báo.

## Báo tải file xong

Trình duyệt ghi vào tên tạm (`.crdownload`, `.part`…) rồi mới đổi sang tên thật. Vòm chỉ báo khi thấy lần đổi tên đó, nên file chép tay vào Downloads không bị báo nhầm.
