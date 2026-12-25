# HQ Media Player

Trình phát nhạc và video cho Windows và macOS, viết bằng Rust, lấy cảm hứng từ tinh thần của các trình phát kinh điển cuối thập niên 90: cửa sổ gọn, equalizer thật, spectrum và waveform chuyển động.

**Trạng thái:** mốc M1 (nghe nhạc offline) đã xong phần mã; còn chờ [kiểm tra trên máy thật](docs/m1-kiem-tra.md).

## Bản chạy thử

Vào [Actions → Package](https://github.com/huyqta/hq-media-player/actions/workflows/package.yml), mở lần chạy mới nhất trên `main`, tải ở mục **Artifacts** (cần đăng nhập GitHub). Bản build **chưa ký**, nên hệ điều hành sẽ cảnh báo:

- **Windows 10/11 (x64):** giải nén **cả thư mục** (giữ `tools\\` cạnh file exe), chạy `hq-media-player.exe`. Nếu SmartScreen chặn, bấm *More info* → *Run anyway*.
- **macOS 11 trở lên (Apple Silicon và Intel):** giải nén hai lần (GitHub bọc thêm một lớp zip), kéo app vào Applications, mở một lần, rồi vào *System Settings → Privacy & Security* → *Open Anyway*.

## Phát từ link YouTube

Mở app, bấm `+URL` trên thanh playlist, dán link playlist hoặc video công khai. Bản chạy thử đã kèm `yt-dlp` và Deno nên không phải cài thêm ([giấy phép](packaging/THIRD_PARTY.md)). Tải nội dung từ YouTube bằng công cụ ngoài trái điều khoản dịch vụ của YouTube; bạn tự chịu trách nhiệm khi dùng.

Khi build từ mã nguồn thì tự cài `yt-dlp` và [Deno](https://deno.com), hoặc ghi đường dẫn vào `yt_dlp = '...'` trong `settings.toml`.

## Build

Cần [rustup](https://rustup.rs) (tự cài đúng phiên bản trong `rust-toolchain.toml`), trình biên dịch C và CMake. Linux cần thêm `libasound2-dev libwayland-dev libxkbcommon-dev libdbus-1-dev pkg-config`.

```sh
cargo run --release -p hq-app
```

| Tài liệu | Nội dung |
|---|---|
| [CLAUDE.md](CLAUDE.md) | Quy tắc bắt buộc cho AI (và người) viết code |
| [docs/01-spec.md](docs/01-spec.md) | Sản phẩm làm gì, không làm gì |
| [docs/02-architecture.md](docs/02-architecture.md) | Crate, luồng, giao diện giữa các phần, thư viện |
| [docs/03-audio-dsp.md](docs/03-audio-dsp.md) | Phát nhạc, equalizer, limiter, spectrum, waveform |
| [docs/04-ui.md](docs/04-ui.md) | Bố cục, skin, hiệu ứng, phím tắt |
| [docs/05-video-online.md](docs/05-video-online.md) | libmpv, phụ đề, stream |
| [docs/06-milestones.md](docs/06-milestones.md) | Thứ tự việc và tiêu chí nghiệm thu |
