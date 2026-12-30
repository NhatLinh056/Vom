<div align="center">

<img src="docs/hinh/icon.png" width="88" alt="">

# Vòm

**Chiếc notch nhỏ ở mép trên màn hình Windows: nhạc và lời bài hát, việc cần làm, lịch, hẹn giờ, và hai bạn nhỏ để chọn: đèn lồng Đóm hoặc mèo cam Mây.**

[**Tải về cho Windows 10/11**](https://github.com/NhatLinh056/Vom/releases/latest) · [Cách dùng](#cách-dùng) · [Hỏi đáp](#hỏi-đáp)

<img src="docs/hinh/nha.png" width="720" alt="Notch đang mở ở tab Nhà: ngày dương và âm lịch, thời tiết, bài đang phát, việc sắp tới và số ly nước đã uống">

</div>

## Vòm làm được gì

<table>
<tr>
<td width="50%"><img src="docs/hinh/nhac.png" alt="Tab Nhạc với lời bài hát"><br><b>Nhạc</b><br>Điều khiển bài đang phát, lời chạy theo nhạc. Bấm vào một câu để tua tới đó, nếu app nhạc cho phép.</td>
<td width="50%"><img src="docs/hinh/hom-nay.png" alt="Tab Hôm nay với việc cần làm và lịch tháng"><br><b>Hôm nay</b><br>Gõ ngày, giờ và việc cần làm là có nhắc. Lịch tháng kèm âm lịch, nối được Google Calendar.</td>
</tr>
<tr>
<td><img src="docs/hinh/hen-gio.png" alt="Tab Hẹn giờ"><br><b>Hẹn giờ</b><br>Phiên tập trung, giờ nghỉ, đếm ngược, bấm giờ.</td>
<td><img src="docs/hinh/ke-file.png" alt="Tab Kệ file"><br><b>Kệ file</b><br>Kéo file vào notch để cất tạm, lúc cần thì kéo ra.</td>
</tr>
</table>

Lúc không mở, notch chỉ là một vệt mỏng và tự hiện ra khi có chuyện:

| | |
|---|---|
| <img src="docs/hinh/notch-loi.png" width="320" alt="Notch thu nhỏ hiện một câu hát"> | Câu đang hát |
| <img src="docs/hinh/notch-tai.png" width="320" alt="Notch báo đã tải xong file"> | Trình duyệt tải xong file, bấm vào để mở |
| <img src="docs/hinh/notch-viec.png" width="320" alt="Notch nhắc một việc đã trễ"> | Việc đã đến giờ mà chưa làm |
| <img src="docs/hinh/notch-am.png" width="320" alt="Notch hiện thanh âm lượng"> | Âm lượng, độ sáng, sạc pin, tai nghe Bluetooth |

Đang chơi game hay xem phim toàn màn hình thì không có gì hiện lên.

## Đóm

<img src="docs/hinh/dom.gif" width="300" align="right" alt="Chín cảnh diễn của Đóm">

Đóm là chiếc đèn lồng treo dưới notch. Mỗi lần máy khởi động, Đóm thả xuống, thắp sáng và báo hôm nay có gì. Khoảng một tiếng Đóm lại ghé chơi một lần, mỗi lần một trò khác nhau.

Bấm để chọc, kéo để đung đưa. Không thích thì ẩn đi trong Cài đặt.

<br clear="right">

## Mây

<img src="docs/hinh/may.gif" width="300" align="right" alt="Chín cảnh diễn của Mây">

Mây là mèo vằn cam sống trên chiếc xích đu treo dưới notch: đi dạo, liếm lông, vươn vai, vờn len, ngắm bướm, rồi cuộn tròn ngủ. Nghe nhạc thì Mây đeo tai nghe, tới giờ hẹn thì kêu meo nhắc.

Bấm để vuốt, kéo để bế lên. Đổi giữa Đóm và Mây ở Cài đặt > Pet.

<br clear="right">

## Cài đặt

1. Vào [trang tải](https://github.com/NhatLinh056/Vom/releases/latest), tải **Vom-Setup.exe**.
2. Mở file. Windows hiện "Windows protected your PC" thì bấm **More info**, rồi **Run anyway**. Windows cảnh báo vì Vòm chưa mua chữ ký số.
3. Làm theo bộ cài tới hết. Không cần quyền quản trị.

Không muốn cài thì tải **Vom.exe** và chạy thẳng. Từ bản 1.7, Vòm tự lên bản mới.

## Cách dùng

| Muốn | Làm |
|---|---|
| Mở, đóng notch | Rê chuột lên mép trên màn hình, rời chuột ra |
| Mở và giữ | <kbd>Alt</kbd> + <kbd>`</kbd>, bấm lần nữa để đóng |
| Chuyển tab | Bấm vào hình của tab, hoặc cuộn chuột trên notch |
| Xem câu hát khác | Cuộn chuột trên lời, hoặc giữ rồi kéo |
| Ẩn, hiện, đổi chỗ các tab | Cài đặt (hình bánh răng), mục Các tab: bấm vào tab, hoặc kéo |
| Tắt uống nước | Cài đặt, mục Các tab |
| Lời bài hát bị lệch | Bấm vào câu đang hát, hoặc đổi sang bản lời khác |
| Nối Google Calendar | Cài đặt, mục Lịch Google ([từng bước](docs/lich-google.md)) |

## Hỏi đáp

**Vòm có gửi dữ liệu của mình đi đâu không?**
Việc cần làm, cài đặt và kệ file chỉ nằm trên máy, ở `%APPDATA%\Vom`. Vòm chỉ kết nối tới:

| Nơi | Để làm gì | Gửi gì |
|---|---|---|
| LRCLIB | Tìm lời bài hát | Tên bài và nghệ sĩ. Tắt được |
| Better Lyrics | Tìm lời khi LRCLIB không có lời chạy theo nhạc | Tên bài, nghệ sĩ, album, độ dài bài. Tắt được |
| Open-Meteo | Thời tiết | Tên thành phố, nếu có điền |
| Google Calendar | Đọc lịch, thêm sự kiện | Chỉ khi tự nối |
| GitHub | Tìm và tải bản mới | Không gửi gì về người dùng. Tắt được |

**Có nặng máy không?**
Lúc notch nghỉ, Task Manager trên một laptop Windows ghi 0% CPU và khoảng 7 MB RAM. Tính cả phần bộ nhớ dùng chung với Windows thì khoảng 37 MB lúc vừa mở.

**Sao không thấy pin tai nghe?**
Vòm lấy số pin từ Windows. Tai nghe nào Windows không biết pin thì Vòm cũng không biết.

**Sao tải xong mà notch không báo?**
Vòm chỉ để ý thư mục Downloads và những app tải bằng file tạm như Chrome, Edge, Firefox.

**Gỡ thế nào?**
Settings > Apps > Vòm > Uninstall. Bộ gỡ sẽ hỏi có xóa luôn dữ liệu không.

## Dành cho người viết code

Vòm viết bằng Rust. Cách build, cấu trúc mã và cách phát hành nằm ở [docs/ky-thuat.md](docs/ky-thuat.md). Gặp lỗi hay có ý tưởng thì [mở một issue](https://github.com/NhatLinh056/Vom/issues).

Vòm được viết mới từ đầu, lấy cảm hứng từ các app notch như Nusa và không dùng mã, hình hay chữ của app nào khác. Đóm và Mây là hai nhân vật vẽ riêng cho Vòm.
