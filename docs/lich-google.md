# Nối Google Calendar

## Xem lịch trong Vòm

Trong Cài đặt của Vòm, mở mục **Lịch Google**, bấm **Kết nối Google Calendar**. Trang cài đặt lịch của Google mở ra:

1. Ở cột bên trái, bấm vào tên lịch muốn nối.
2. Kéo xuống gần cuối trang, tìm **Địa chỉ bí mật ở định dạng iCal**.
3. Bấm nút sao chép. Vòm thấy link và tự nối.

Lịch cập nhật mỗi phút và mỗi khi mở notch, nhắc trước 10 phút. Lịch quá lớn hoặc mạng đang lỗi thì 5 phút một lần.

Ai có link này đều đọc được lịch của bạn, nên đừng gửi cho người khác. Lỡ lộ thì bấm **Đặt lại** ngay trong trang đó của Google.

Vòm chỉ xem bộ nhớ tạm trong lúc chờ bạn sao chép, tối đa 5 phút, và chỉ giữ lại link lịch Google. Bấm Hủy là dừng.

## Thêm sự kiện từ Vòm

Cài một lần, khoảng 5 phút, không cần Google Cloud. Vòm đưa cho bạn một đoạn mã ngắn để đặt trong tài khoản Google của chính bạn; từ đó Vòm gửi sự kiện tới đoạn mã, và đoạn mã ghi vào lịch.

1. Trong Cài đặt, mục **Lịch Google**, bấm **Bật thêm sự kiện**. Vòm chép sẵn mã và mở trang Google Apps Script.
2. Trên trang đó, xóa hết chữ có sẵn, dán (Ctrl+V) rồi lưu (Ctrl+S).
3. Bấm **Triển khai**, **Triển khai mới**, chọn loại **Ứng dụng web**.
4. Mục người có quyền truy cập, chọn **Bất kỳ ai**, rồi bấm **Triển khai** và cho phép. Google cảnh báo ứng dụng chưa được xác minh vì mã này là của riêng bạn: bấm **Nâng cao**, rồi **Đi tới**.
5. Sao chép link **Ứng dụng web** (kết thúc bằng `/exec`). Vòm thấy link, thử, rồi tự nối.

Xong thì gõ ngày, giờ và nội dung ở tab Hôm nay, Enter là sự kiện lên lịch, không mở trình duyệt. Biểu tượng lịch cạnh ô nhập đổi qua lại giữa thêm lịch và lưu thành việc.

"Bất kỳ ai" nghĩa là không phải đăng nhập để gọi tới đoạn mã. Mã chỉ nghe lời ai có khóa ngẫu nhiên do máy bạn tạo, và chỉ biết thêm sự kiện, không đọc hay xóa. Đừng gửi đoạn mã cho người khác. Link và khóa được Windows mã hóa theo tài khoản. Muốn gỡ hẳn thì bấm **Ngắt kết nối** trong Vòm và xóa dự án trên script.google.com.

Tài khoản trường học hoặc công ty có thể không cho chọn "Bất kỳ ai"; khi đó dùng tài khoản cá nhân, hoặc cách dưới đây.

Trong lúc chờ link, Vòm xem bộ nhớ tạm tối đa 15 phút và chỉ nhận link Apps Script. Bấm Hủy là dừng.

## Cách khác: ứng dụng Google riêng

Lịch cập nhật 5 giây một lần thay vì mỗi phút, nhưng cài lâu hơn:

1. Trong Cài đặt, mục Lịch Google, bấm dòng **Nâng cao**, rồi **Tạo mã**. Bấm dòng đó lần nữa để thu gọn.
2. Trên trang Google Cloud, tạo dự án và chọn loại **Desktop app**.
3. Kéo file JSON tải về vào Cài đặt của Vòm.
4. Bấm **Đăng nhập Google**.

Link lịch, client secret và mã đăng nhập đều được Windows mã hóa theo tài khoản. Bấm **Đăng xuất** thì Vòm báo Google hủy mã.
