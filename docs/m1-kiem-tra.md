# Kiểm tra M1 trên máy thật

Máy viết mã không có loa, card đồ họa hay màn hình, nên những mục dưới đây **chưa được kiểm tra**. Làm trên cả Windows và macOS; cách tải bản chạy thử ở README. Cần khoảng 10 file nhạc thật (MP3, FLAC, M4A, OGG, Opus, WAV), một album phát liền mạch và một tai nghe.

## Cài và mở (M1-12)

1. Tải, giải nén, mở app theo README. **Đạt:** cửa sổ hiện ra, không báo thiếu thư viện.
2. Đóng rồi mở lại. **Đạt:** không có cửa sổ console trên Windows.

## Phát nhạc (M1-05)

1. Kéo thả một thư mục nhạc vào cửa sổ. **Đạt:** tự phát bài đầu, tiếng sạch.
2. Nghe 10 phút, trong lúc đó kéo cửa sổ, cuộn playlist, mở ứng dụng nặng khác. **Đạt:** không giật, không lạo xạo.
3. Bấm tạm dừng, phát, dừng liên tục. **Đạt:** không có tiếng "bụp".

## Tua, đổi bài, rút tai nghe (M1-06)

1. Bấm vào nhiều chỗ trên waveform. **Đạt:** nhảy đúng chỗ, không nổ tiếng.
2. Phát album liền mạch qua chỗ chuyển bài. **Đạt:** không có khoảng lặng (riêng M4A/AAC có thể hở vài chục mili giây, hạn chế đã biết).
3. Đang phát thì rút tai nghe. **Đạt:** tạm dừng, có thông báo, loa ngoài không tự kêu; bấm phát thì nghe qua thiết bị mới.
4. Cắm lại tai nghe. Hiện tại nhạc cũng tạm dừng; hãy cho biết nếu bạn muốn khác.

## Giao diện và playlist (M1-07)

1. So với bố cục trong `04-ui.md`. Ghi lại chỗ lệch, chữ bị cắt, dấu tiếng Việt sai.
2. Thêm một thư mục vài chục nghìn file (hoặc kéo thả cùng một thư mục lớn nhiều lần). **Đạt:** cuộn vẫn mượt.
3. Thanh tiêu đề: kéo, bấm đúp để phóng to, kéo giãn cạnh. Windows: thử Win + mũi tên và kéo sát mép để snap. macOS: ba nút của hệ không đè lên chữ.
4. Nút ⏏ mở hộp chọn file; tên file và thư mục tiếng Việt, Nhật, Trung hiển thị đúng.
5. Ẩn hiện EQ và PL. **Đạt:** cửa sổ tự co giãn.

Nếu thanh tiêu đề tự vẽ gây lỗi, thêm `system_title_bar = true` dưới `[interface]` trong `settings.toml`.

## Equalizer (M1-08)

1. Đang phát, kéo nhanh từng thanh từ trên xuống dưới. **Đạt:** nghe đổi ngay, không lách tách.
2. Chọn lần lượt các preset, bật tắt ON. **Đạt:** nghe khác nhau, chuyển êm.
3. Lưu một preset, đóng mở lại app. **Đạt:** preset còn trong danh sách.

## Spectrum và oscilloscope (M1-09)

1. Đang phát, cột chuyển động khớp nhạc; bấm vào để đổi sang oscilloscope.
2. Tạm dừng, chờ 3 giây, mở Task Manager hoặc Activity Monitor. **Đạt:** CPU của app gần 0%.
3. Thu nhỏ cửa sổ khi đang phát. **Đạt:** CPU giảm rõ.

## Waveform (M1-10)

1. Mở một bài dài. **Đạt:** waveform hiện dần; mở lại bài đó thì hiện ngay.
2. Bấm ⏭ liên tục thật nhanh. **Đạt:** waveform luôn là của bài đang hiện tên.

## Phím tắt, phím media, nhớ trạng thái (M1-11)

1. Thử Space, ← →, ↑ ↓, Ctrl/Cmd + ← →, Ctrl/Cmd + O, E, L, Delete.
2. Thử phím media trên bàn phím và bảng điều khiển media của hệ. **Đạt:** phát, dừng, chuyển bài được và hiện đúng tên bài.
3. Đang phát ở giữa bài, đóng app, mở lại. **Đạt:** cùng playlist, đúng bài và vị trí (đang tạm dừng), EQ, kích thước và vị trí cửa sổ.
4. macOS: thoát bằng Cmd + Q rồi mở lại. **Đạt:** vẫn nhớ như trên.
