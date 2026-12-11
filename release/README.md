# Thư mục phát hành

- `version.txt`: số phiên bản, phải giống `src-tauri/tauri.conf.json` và `src-tauri/Cargo.toml`.
- `notes.md`: mô tả thay đổi, hiện trong bản nháp release và trong app (mục "Có gì mới").
- `HUONG-DAN.txt`: đi kèm trong tệp zip đầy đủ.

Mỗi lần đẩy lên `main`, GitHub Actions dựng `RiLight.exe` trên Windows.
Nếu phiên bản chưa được Publish, nó tạo hoặc làm mới **bản nháp** release `v<phiên bản>` gồm:

- `RiLight.exe` và `update.json`: app tự tải để cập nhật.
- `RiLight-win-x64.zip`: bản đầy đủ cho máy mới.

Vào **Releases**, mở bản nháp, bấm **Publish release** là các máy đang dùng RiLight tự cập nhật.
Bản đã Publish không bao giờ bị ghi đè: muốn phát hành tiếp thì tăng số phiên bản.
