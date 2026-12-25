# 2. Kiến trúc

## Tổng quan

```mermaid
flowchart LR
  UI[hq-app<br/>egui + wgpu] -- PlayerCommand --> P[Player<br/>điều phối]
  P -- PlayerEvent --> UI
  P --> A[hq-audio<br/>symphonia + cpal]
  P --> V[hq-video<br/>libmpv]
  A --> D[hq-dsp]
  UI --> D
  UI -- LibraryCommand --> L[hq-library<br/>SQLite + lofty]
```

Hai engine vì spectrum và waveform cần mẫu âm thanh thô, còn libmpv không có đường công khai thuận tiện để lấy ra. `Player` che sự khác biệt đó: giao diện không biết engine nào đang chạy.

## Crate

```
Cargo.toml               workspace, khóa phiên bản tại [workspace.dependencies]
rust-toolchain.toml
crates/
  hq-core/      Kiểu nghiệp vụ, Playlist, Settings, lệnh, sự kiện, trait. Không I/O.
  hq-dsp/       Equalizer, limiter, FFT, tính đỉnh waveform. Hàm thuần, không I/O.
  hq-audio/     Giải mã, resample, luồng engine, thiết bị ra.
  hq-library/   Quét thư mục, tag, SQLite, cache waveform.
  hq-video/     Bọc libmpv. Từ M3, sau feature `video`.
  hq-cli/       Render offline ra WAV; dùng để test cả chuỗi mà không cần loa.
  hq-app/       main, Player, giao diện, skin.
```

Phụ thuộc chỉ đi một chiều: `hq-app` → {`hq-audio`, `hq-library`, `hq-video`} → {`hq-core`, `hq-dsp`}. Ba crate ở giữa không gọi nhau. `hq-cli` dùng `hq-audio`. `hq-app` cũng dùng trực tiếp `hq-core` và `hq-dsp` cho phần hiển thị (đường đáp ứng của equalizer, spectrum).

## Thư viện

Các phiên bản dưới đây đã được Cargo phân giải chung trong một dự án thử ngày 24/12/2026. Việc đó cho biết chúng không xung đột phiên bản, **chưa** chứng minh chúng chạy đúng trên Windows và macOS.

| Việc | Crate |
|---|---|
| Cửa sổ, giao diện | `eframe` 0.38.1 (feature `wgpu`) |
| Vẽ | `wgpu` **30** |
| Giải mã | `symphonia` 0.6.1 + `symphonia-adapter-libopus` 0.3.0 |
| Loa | `cpal` 0.18.2 |
| Resample | `rubato` 5.1.1 |
| Hàng đợi realtime | `rtrb` 0.4.1 |
| Tham số sang callback | `triple_buffer` 9.0.1 |
| FFT | `realfft` 3.5.1 |
| Tag | `lofty` 0.26.0 |
| CSDL | `rusqlite` 0.44.0 (feature `bundled`) |
| Phím media | `souvlaki` 0.9.3 |
| Video | `mpv-engine` 0.2.1 (feature `wgpu`) |
| Khác | `crossbeam-channel`, `serde`, `toml`, `directories`, `rfd`, `tracing`, `thiserror`, `anyhow` |
| Test | `proptest`, `criterion`, `assert_no_alloc`, `tempfile` |

Bẫy cần tránh:

- **wgpu phải là 30, không phải 31.** eframe 0.38.1 và mpv-engine 0.2.1 cùng dùng 30. Lệch bản thì texture video không đưa vào giao diện được. CI kiểm tra bằng `cargo tree -i wgpu`: chỉ được có một phiên bản.
- eframe 0.38.1 cần Rust 1.95 trở lên. Dùng edition 2024 và khóa `1.100.1` trong `rust-toolchain.toml`.
- Opus dùng thư viện C, CI cần trình biên dịch C và CMake.

## Luồng

| Luồng | Việc | Được chờ? |
|---|---|---|
| UI | Vẽ, nhận thao tác, tính FFT từ mẫu đã nhận | Không |
| `audio-engine` | Nhận lệnh, giải mã, resample, nạp ring buffer; tạo và giữ `cpal::Stream` | Có |
| Audio callback (hệ điều hành tạo) | Lấy mẫu, EQ, limiter, âm lượng, ghi ra loa | **Tuyệt đối không** |
| `library` | Quét, SQLite; giữ kết nối ghi duy nhất | Có |
| `waveform` | Giải mã cả bài để lấy đỉnh, hủy được | Có |

```mermaid
flowchart LR
  F[File] --> DEC[Giải mã] --> RS[Resample] --> RB[(ring buffer<br/>500 ms)]
  RB --> CB[Callback:<br/>EQ → limiter → âm lượng] --> SPK[Loa]
  CB --> TAP[(ring phân tích)] --> FFT[FFT trên luồng UI]
  UI[UI] -- triple_buffer --> CB
```

EQ nằm trong callback để kéo thanh trượt là nghe thay đổi ngay, không phải chờ 500 ms dữ liệu đã đệm.

## Giao diện giữa các phần

Đây là hình dạng mong muốn; được chỉnh chi tiết khi viết.

```rust
// hq-core
pub enum PlayerCommand {
    Load(MediaSource), Play, Pause, Stop, Next, Previous,
    Seek(Duration), SetVolume(Volume), SetBalance(Balance),
    SetEqualizer(EqualizerSettings),
}

pub enum PlayerEvent {
    StateChanged(PlaybackState),
    TrackChanged { id: TrackId, info: TrackInfo },
    PositionChanged(Duration),
    TrackFailed { id: TrackId, reason: String },
    OutputDeviceLost,
}

pub enum PlaybackState { Stopped, Loading, Playing, Paused }

/// Implemented by the audio engine, the video engine, and a test fake.
pub trait PlaybackEngine {
    fn send(&self, command: EngineCommand) -> Result<(), EngineError>;
    fn try_recv(&self) -> Option<EngineEvent>;
    /// Position within the audible track, read from an atomic.
    fn position(&self) -> Duration;
}
```

- Lệnh và sự kiện đi qua `crossbeam-channel`. Engine gọi callback `wake` do UI cung cấp (`egui::Context::request_repaint`) sau mỗi sự kiện quan trọng.
- Vị trí phát lấy từ biến atomic mỗi khung hình (`PlaybackEngine::position`), không gửi thành sự kiện dày đặc.
- `EngineCommand::SetNext` cho engine biết trước bài kế tiếp để phát liền mạch; `Player` gửi lại mỗi khi playlist đổi.
- `Playlist` là cấu trúc thuần trong `hq-core`: thứ tự xáo trộn tính trước bằng hạt giống truyền vào, nên test được và "bài trước" quay về đúng bài vừa nghe.

## Pattern dùng ở đâu

| Pattern | Chỗ dùng |
|---|---|
| Command / Event | UI ↔ Player ↔ engine |
| State machine | `PlaybackState`; chuyển trạng thái tập trung trong một hàm |
| Strategy | `PlaybackEngine`, `AudioOutput` (cpal hoặc giả), `Visualizer` (cột hoặc sóng) |
| Pipeline | Chuỗi DSP, thứ tự cố định |
| Repository | `TrackRepository` bọc SQLite |

Không thêm pattern khi chưa có vấn đề cần nó.

## Lỗi

| Tình huống | Hành vi |
|---|---|
| File hỏng, không hỗ trợ | Đánh dấu bài, tự sang bài sau. Quá 5 bài lỗi liên tiếp thì dừng |
| Gói dữ liệu hỏng giữa bài | Bỏ qua gói, phát tiếp |
| Rút tai nghe | Tạm dừng, báo người dùng, không tự bật ra loa ngoài |
| Settings hỏng | Đổi tên thành `.bak`, dùng mặc định |
| SQLite hỏng | Tương tự; vẫn phát được file |

cpal 0.18 phân biệt `DeviceChanged` (stream vẫn sống), `StreamInvalidated` và `DeviceNotAvailable` (phải dựng lại). Cả ba đều dẫn tới tạm dừng và chỉ mở thiết bị mới khi người dùng bấm phát: trên macOS, `DeviceChanged` nghĩa là stream đã tự chuyển sang thiết bị khác (ví dụ loa ngoài sau khi rút tai nghe), còn WASAPI báo việc đổi thiết bị mặc định bằng `StreamInvalidated`. Đổi lại, chủ động đổi thiết bị mặc định hay cắm tai nghe cũng làm nhạc tạm dừng.

## Dữ liệu trên đĩa

Đường dẫn lấy từ `directories`. Settings là TOML có trường `version`; ghi ra file tạm rồi đổi tên để không hỏng khi mất điện. SQLite dùng WAL, migration theo `user_version`. Log xoay vòng, không ghi link có token.

Bên cạnh `settings.toml` còn `session.toml` (danh sách phát, bài đang nghe, vị trí), ghi khi đóng app; mở lại thì bài đó ở trạng thái tạm dừng. `window.ron` do eframe ghi (kích thước, vị trí cửa sổ; eframe tự kéo cửa sổ về trong màn hình). Cache waveform nằm trong thư mục cache của hệ.
