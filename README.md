# RiLight: chiếu sáng lại ảnh

Đưa vào một ảnh cùng map độ sâu (Depth) và map pháp tuyến (Normal), rồi đặt đèn điểm, đèn rọi, đèn vùng hoặc mặt trời để chiếu sáng lại ảnh theo thời gian thực. Lưu dự án thành tệp `.rilight`, xuất ảnh PNG.

## Tải về (Windows)
1. Tải bản đầy đủ: [RiLight-win-x64.zip](https://github.com/RiMoo99/RiLight/releases/latest/download/RiLight-win-x64.zip)
2. Chuột phải → **Extract All…** để giải nén.
3. Mở thư mục **RiLight**, chạy **RiLight.exe**.
   Nếu Windows báo "Windows protected your PC": bấm **More info** → **Run anyway**.
4. App tự tải bản mới nhất trong nền. Bấm **Khởi động lại ngay** để dùng luôn, hoặc lần sau mở app là đã có bản mới.

## Mã nguồn
- `ui/index.html`: toàn bộ giao diện và phần chiếu sáng (WebGL2).
- `src-tauri/`: vỏ Rust (Tauri 2): mở tệp từ Explorer, hộp thoại lưu, gắn đuôi `.rilight`, tự cập nhật.
- `release/`: số phiên bản, mô tả thay đổi, hướng dẫn. Xem `release/README.md`.
