# 5. Video và online

Chỉ bắt đầu sau khi M2 xong. **Việc đầu tiên là bản thử kỹ thuật**, không phải tính năng.

## Đưa hình của mpv vào wgpu

libmpv chỉ vẽ qua OpenGL hoặc phần mềm, còn app vẽ bằng Metal và DX12. `mpv-engine` (feature `wgpu`) lo phần nối: `attach_exported_render` → `acquire_frame` → `ExportedFrame::into_wgpu_texture`. Đọc README và `examples/winit_player.rs` của đúng bản 0.2.1 trước khi viết.

- **Windows phải dùng DX12.** egui-wgpu mặc định cho phép nhiều backend và có thể chọn Vulkan; khi đó đường nhập khung hình không dùng được. Đặt `Backends::DX12` trên Windows và `Backends::METAL` trên macOS.
- Trên Windows, crate cần tiện ích driver `WGL_NV_DX_interop2`. Máy có hai GPU có thể chọn lệch card.
- Đường dự phòng: `attach_sw_render` + `render_sw`, chép RGBA lên texture. Tốn CPU hơn nhưng chạy ở mọi nơi. Tự chuyển khi đường chính lỗi và ghi log.

**Bản thử đạt khi**, trên máy Windows và máy Mac thật: file 1080p60 phát mượt trong cửa sổ egui có nút đè lên hình, đổi kích thước và toàn màn hình không lỗi, mở đóng 50 lần không rò rỉ bộ nhớ. Kết quả ghi vào `docs/spikes/video.md`.

Nếu không đạt: thử nhúng mpv vào cửa sổ con riêng (`wid`), rồi hỏi chủ dự án trước khi đổi kiến trúc. `mpv-engine` còn mới và ít người dùng, nên mọi lời gọi tới nó phải nằm trong `hq-video`.

## Hành vi

- Bật `hwdec=auto-safe`. Không đọc cấu hình mpv có sẵn của người dùng.
- `Player` chọn engine: file có hình, HE-AAC hoặc định dạng symphonia không nhận thì qua libmpv; còn lại qua `hq-audio`. Chỉ một engine được giữ loa; engine cũ dừng hẳn rồi engine mới mới mở.
- Lệnh gửi mpv luôn là mảng tham số, không ghép chuỗi.
- Với âm thanh phát qua libmpv, spectrum hiện trạng thái "không có dữ liệu". Không vẽ chuyển động giả.

## Equalizer cho video

Dùng chuỗi bộ lọc `equalizer` của FFmpeg qua thuộc tính `af`, cùng tần số, Q và mức tăng, thêm preamp và limiter. Kiểm chứng: phát sóng sin 1 kHz với băng 1 kHz ở +6 dB, so mức ra của hai engine, lệch dưới 0.5 dB. Khi kéo thanh trượt, gộp cập nhật lại và chỉ gửi giá trị mới nhất.

## Online

- **Radio và link âm thanh trực tiếp:** `HttpSource` cài `MediaSource` của symphonia, đệm 5 giây, tự kết nối lại có giãn cách, đọc tên bài từ metadata ICY. Vẫn có EQ và spectrum.
- **HLS, DASH và link video:** libmpv.
- **Link trang video và playlist công khai** (đã làm trước M4 theo yêu cầu của chủ dự án, chưa cần libmpv): `yt-dlp -j --flat-playlist` liệt kê bài; khi tới lượt, `yt-dlp` tải phần tiếng (ưu tiên m4a, rồi WebM/Opus) vào thư mục cache `online/` (trần 2 GB, xóa file cũ nhất) và engine phát như file thường, nên có đủ EQ, spectrum, waveform, tua. Bài kế được tải sẵn. Đổi lại: bài đầu chờ vài giây, không phát được livestream. m4a phân mảnh thiếu `sidx` bị symphonia báo độ dài của một phân đoạn, nên với bài online độ dài do trang công bố được ưu tiên. Mở app không tự tải gì.
- **`yt-dlp` và Deno đóng gói sẵn** theo quyết định của chủ dự án (bật lên là chạy), trong `tools/` cạnh exe hoặc `Contents/Resources/tools`. Thứ tự tìm: `yt_dlp` trong `settings.toml`, bản đã tự cập nhật, bản đi kèm, `PATH`. Khi `yt-dlp` báo lỗi, app chép bản đi kèm sang cache, chạy `-U` một lần mỗi phiên rồi thử lại. Giấy phép ở `packaging/THIRD_PARTY.md`. Không tải gì khi người dùng chưa dán link. Truyền link bằng tham số riêng sau `--`, không qua shell. Có hạn chờ và nút hủy. Thông báo rằng người dùng tự chịu trách nhiệm tuân thủ điều khoản của trang.
- Chỉ nhận `http` và `https`. Playlist tải từ mạng không được trỏ tới file trên máy. Không tắt kiểm tra chứng chỉ TLS.

## Đóng gói

- Windows: bộ cài kèm `libmpv-2.dll`.
- macOS: `.app` kèm `libmpv.dylib` và mọi thư viện nó cần, sửa đường dẫn sang `@rpath`, ký từng thư viện rồi ký app, notarize.
- Mỗi bản libmpv ghi rõ nguồn, phiên bản, checksum và giấy phép trong `THIRD_PARTY.md`.
- Khóa ký chỉ nằm trong GitHub Secrets. Không có khóa thì CI vẫn tạo bản chưa ký.
