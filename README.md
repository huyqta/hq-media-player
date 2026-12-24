# HQ Media Player

Trình phát nhạc và video cho Windows và macOS, viết bằng Rust, lấy cảm hứng từ tinh thần của các trình phát kinh điển cuối thập niên 90: cửa sổ gọn, equalizer thật, spectrum và waveform chuyển động.

**Trạng thái:** đang làm mốc M1 (nghe nhạc offline).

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
