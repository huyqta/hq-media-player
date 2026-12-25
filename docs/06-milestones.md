# 6. Các mốc và nghiệm thu

Mỗi mã việc là một PR. Hết mỗi mốc thì **dừng lại** để chủ dự án chạy thử trên máy thật rồi mới sang mốc sau.

Dấu 👤 là việc cần người kiểm tra trên máy có loa và màn hình.

## M1: Nghe nhạc offline

| Mã | Việc | Xong khi |
|---|---|---|
| M1-01 | Khung workspace, `rust-toolchain.toml`, lint, `.gitignore`, CI trên Windows, macOS, Linux | CI xanh; app mở cửa sổ trống |
| M1-02 | `hq-core`: kiểu, lệnh, sự kiện, `Playlist`, `Settings` | Test cho xáo trộn, lặp, xóa bài đang phát, settings hỏng |
| M1-03 | `hq-dsp`: biquad, EQ, limiter | Đủ test ở mục 3; có benchmark |
| M1-04 | `hq-audio`: giải mã + resample, `hq-cli render` | FLAC, MP3, AAC, Opus, Vorbis, WAV ra WAV đúng độ dài; file cụt không gây panic |
| M1-05 | Ring buffer, callback, `AudioOutput` thật và giả, phát, tạm dừng, dừng | Test `assert_no_alloc` qua; 👤 nghe không vấp |
| M1-06 | Tua, chuyển bài, liền mạch, thiết bị bị rút | Test tua và liền mạch qua; 👤 rút tai nghe khi đang phát |
| M1-07 | Skin, LCD, nút, thanh trượt, playlist, kéo thả | 👤 so với bố cục ở tài liệu 4; 50.000 hàng vẫn mượt |
| M1-08 | Giao diện EQ, preset, đường đáp ứng | 👤 kéo thanh trượt nghe đổi ngay, không nổ |
| M1-09 | Spectrum, oscilloscope | Test FFT; 👤 tạm dừng thì CPU về gần 0 |
| M1-10 | Waveform và tua bằng waveform, cache | Hủy đúng khi đổi bài nhanh |
| M1-11 | Phím tắt, phím media, lưu trạng thái | Mở lại đúng playlist, vị trí, EQ, cửa sổ |
| M1-12 | Gói `.exe` và `.app` chưa ký từ CI | 👤 cài và chạy trên cả hai hệ |

## M2: Hoàn thiện phần nhạc

| Mã | Việc | Xong khi |
|---|---|---|
| M2-01 | `hq-library`: SQLite, quét, tag, ảnh bìa | Quét lại chỉ đọc file đã đổi; quét bị ngắt vẫn dùng được |
| M2-02 | Giao diện thư viện và tìm kiếm | Tìm không dấu ra kết quả có dấu ("trinh" ra "Trịnh"); chữ "đ" khớp "d" |
| M2-03 | Crossfade, ReplayGain | Test đường cong và mức tăng |
| M2-04 | Mini mode, đổi skin, 3 skin | 👤 trên màn hình thường và mật độ cao |
| M2-05 | M3U8, cài đặt, chọn thiết bị ra | Đọc được đường dẫn tương đối và tiếng Việt |
| M2-06 | Đo các chỉ tiêu ở tài liệu 1 | Có bảng số đo thật; mục chưa đạt có việc theo dõi |

## M3: Video

| Mã | Việc | Xong khi |
|---|---|---|
| M3-01 | **Bản thử kỹ thuật** libmpv → wgpu | Theo tiêu chí ở tài liệu 5; 👤 cả hai hệ |
| M3-02 | `hq-video`, chọn engine, đường dự phòng | App vẫn build và chạy khi tắt feature `video` |
| M3-03 | Điều khiển, toàn màn hình, tốc độ, chụp hình | 👤 |
| M3-04 | Phụ đề, chọn track | SRT tiếng Việt UTF-8 và Windows-1258 |
| M3-05 | EQ cho video | Lệch dưới 0.5 dB so với phần nhạc |
| M3-06 | Đóng gói libmpv, `THIRD_PARTY.md` | Chạy trên máy sạch; **đã chốt giấy phép** |

## M4: Online và phát hành

| Mã | Việc | Xong khi |
|---|---|---|
| M4-01 | Radio, link âm thanh | Tự nối lại khi mất mạng 10 giây |
| M4-02 | HLS, link video | 👤 |
| M4-03 | `yt-dlp` tùy chọn (phần tải tiếng và playlist đã làm sớm; video còn lại) | Thiếu chương trình thì hướng dẫn rõ, không lỗi |
| M4-04 | Ký, notarize, phát hành | Cần tài khoản và khóa của chủ dự án |

## Thế nào là xong một việc

- Bốn lệnh trong `CLAUDE.md` và CI đều xanh.
- Có test cho hành vi mới, gồm ít nhất một trường hợp lỗi.
- Có rustdoc; tài liệu liên quan đã cập nhật.
- PR ghi rõ phần nào chưa kiểm tra được và các bước 👤.
