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

Phần này cần một ứng dụng Google của riêng bạn:

1. Trong Cài đặt, mục Lịch Google, bấm dòng **Nâng cao**, rồi **Tạo mã**. Bấm dòng đó lần nữa để thu gọn.
2. Trên trang Google Cloud, tạo dự án và chọn loại **Desktop app**.
3. Kéo file JSON tải về vào Cài đặt của Vòm.
4. Bấm **Đăng nhập Google**.

Từ đó gõ ở tab Hôm nay là có sự kiện trên Google, và lịch cập nhật 5 giây một lần. Link lịch, client secret và mã đăng nhập đều được Windows mã hóa theo tài khoản. Bấm **Đăng xuất** thì Vòm báo Google hủy mã.
