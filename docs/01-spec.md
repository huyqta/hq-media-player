# 1. Mô tả sản phẩm

## Mục tiêu

Một ứng dụng desktop phát được gần như mọi file nhạc và video, có giao diện mang chất riêng của trình phát thời cũ, chạy trên Windows và macOS từ một bộ mã nguồn.

Ba ưu tiên, theo thứ tự khi phải đánh đổi:

1. Phát không vấp, không nổ tiếng, không treo.
2. Giao diện có cá tính và phản hồi tức thì.
3. Nhiều tính năng.

## Nền tảng

- Windows 10 và 11, x86_64.
- macOS trên Apple Silicon và Intel. Phiên bản tối thiểu do bản libmpv và Rust đi kèm quyết định; ghi vào README khi chốt.
- Linux chỉ dùng để chạy test trong CI, không phát hành.

## Tính năng

### Nghe nhạc (M1, M2)

- FLAC, MP3, AAC-LC, ALAC, Vorbis, Opus, WAV, AIFF. HE-AAC phát qua libmpv từ M3.
- Phát, tạm dừng, dừng, bài trước, bài sau, tua, âm lượng, cân bằng trái phải.
- Playlist: kéo thả file và thư mục, sắp xếp, xáo trộn, lặp một bài hoặc cả danh sách, đọc và ghi M3U8.
- Phát liền mạch giữa các bài; crossfade 0 đến 12 giây.
- Equalizer 10 băng tần, preamp, preset có sẵn và preset tự lưu.
- ReplayGain theo bài hoặc album.
- Thư viện: quét thư mục, tìm theo tên bài, nghệ sĩ, album; đọc tag và ảnh bìa.

### Hiển thị (M1, M2)

- Spectrum dạng cột có vạch đỉnh rơi, và dạng sóng dao động (oscilloscope).
- Waveform cả bài, bấm vào để tua.
- Skin đổi được bằng file cấu hình; cửa sổ mini.

### Video (M3)

- Mọi định dạng libmpv đọc được, giải mã bằng phần cứng khi có.
- Phụ đề SRT và ASS, chọn track tiếng và phụ đề, chỉnh lệch phụ đề, toàn màn hình, tốc độ phát, chụp khung hình.
- Dùng chung equalizer với phần nhạc.

### Online (M4)

- Radio internet và link âm thanh trực tiếp; HLS và link video qua libmpv.
- Link trang video và playlist công khai qua `yt-dlp` do người dùng tự cài. Phần chỉ lấy tiếng có từ sau M1.

## Không làm

- Nội dung có DRM (Netflix, Spotify, Apple Music) và mọi cách vượt DRM.
- Đĩa DVD, Blu-ray, CD.
- Đọc file skin `.wsz` hay plugin của Winamp.
- Bản điện thoại, đồng bộ đám mây, tài khoản, thu thập dữ liệu người dùng.

## Chỉ tiêu chất lượng

Đo trên bản release, máy tầm trung. Đây là **mục tiêu**, chưa phải số đo.

| Chỉ tiêu | Mục tiêu |
|---|---|
| Mở app tới khi bấm được | dưới 1 giây |
| Bấm phát tới khi có tiếng (file trên SSD) | dưới 200 ms |
| CPU khi phát FLAC có hiệu ứng | dưới 5% một nhân |
| CPU khi tạm dừng, cửa sổ đứng yên | gần 0% |
| RAM khi nghe nhạc | dưới 200 MB |
| Phát liên tục 8 giờ | không vấp, RAM không tăng dần |
| Playlist 50.000 bài | cuộn mượt |

## Quyết định còn chờ chủ dự án

**Giấy phép.** Bản libmpv thông dụng theo GPLv2+; phân phối app kèm nó thường kéo theo nghĩa vụ GPL cho cả app. Muốn đóng mã nguồn thì phải tự build libmpv với `-Dgpl=false`, FFmpeg không bật phần GPL, và nên hỏi người có chuyên môn pháp lý. Việc này không chặn M1 và M2, nhưng **phải chốt trước khi phát hành bản có video**. Người viết code không tự thêm file `LICENSE`.
