# Quy tắc cho người viết code

Đọc `docs/01` đến `docs/06` trước khi viết dòng code đầu tiên. Làm theo thứ tự trong `docs/06-milestones.md`. Nếu tài liệu mâu thuẫn với thực tế (API đã đổi, thư viện không chạy), sửa tài liệu trong cùng PR và nêu lý do, đừng lặng lẽ làm khác.

## Lệnh kiểm tra

Cả bốn lệnh phải qua trước mỗi commit:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo doc --workspace --no-deps
```

CI chạy thêm trên máy Windows và macOS. PR chỉ xong khi CI xanh trên cả hai. PR chỉ sửa tài liệu (`docs/`, `*.md`) thì không chạy CI. Job macOS Intel và workflow `Package` chỉ chạy khi đẩy lên `main`; muốn thử đóng gói một nhánh thì chạy tay `Package`.

## Luật cứng

1. **Audio callback là vùng realtime.** Trong đó cấm: cấp phát hoặc giải phóng bộ nhớ, khóa mutex, đọc ghi file, ghi log, gọi hệ thống có thể chờ, `unwrap`/`expect`/panic. Test bằng `assert_no_alloc`.
2. **Giao diện không bao giờ chờ.** Không đọc file, truy vấn SQLite hay giải mã trên luồng UI. Gửi lệnh, nhận sự kiện.
3. **Chiều phụ thuộc giữa các crate** theo `docs/02-architecture.md`. `hq-core` và `hq-dsp` không biết gì về cpal, egui, SQLite hay mpv.
4. **Không `unwrap()`/`expect()`** ngoài test và `main`. Một file hỏng không được làm sập app.
5. **`unsafe` bị cấm** ở mọi crate trừ `hq-video`. Ở đó mỗi khối phải có comment `// SAFETY:`.
6. **Đọc mã nguồn hoặc docs.rs của đúng phiên bản đã khóa trước khi gọi API.** symphonia 0.6, cpal 0.18, rubato 5 và egui 0.38 khác nhiều so với các bản cũ hay gặp trong ví dụ trên mạng.
7. **Không chép skin, logo, icon hay tên** của Winamp, jetAudio hoặc sản phẩm khác.

## Phong cách code

- Mỗi module một trách nhiệm. File vượt khoảng 400 dòng hoặc hàm vượt khoảng 50 dòng là dấu hiệu nên tách.
- Kiểu dữ liệu mang nghĩa: `TrackId(i64)`, `Decibels(f32)`, `FramePos(u64)`, thay cho số trần ở API công khai.
- Trạng thái là `enum`, không phải nhiều `bool` rời.
- Lỗi thư viện dùng `thiserror`, mỗi crate một `Error`. Chỉ `hq-app` dùng `anyhow`.
- Phụ thuộc truyền qua hàm tạo. Không dùng biến toàn cục hay singleton.
- Chỉ tạo trait khi có ít nhất hai cài đặt thật (tính cả bản giả cho test).
- Hằng số có tên và có đơn vị: `RING_CAPACITY_MS`, `EQ_MAX_GAIN_DB`.
- Tối ưu sau khi đo. PR nói "nhanh hơn" phải kèm số từ `criterion`.

## Comment

Định danh, comment và rustdoc viết **tiếng Anh**; tài liệu trong `docs/` viết tiếng Việt.

- Mỗi crate và module mở đầu bằng `//!`: phần này làm gì, chạy trên luồng nào.
- Mọi mục công khai có `///`; hàm trả `Result` có mục `# Errors`.
- Trong thân hàm, giải thích **vì sao**, không kể lại code đang làm gì.
- Công thức DSP ghi nguồn và đơn vị.

```rust
// Good: states the reason a reader cannot see.
// Keep the stream alive for a few seconds after pausing: reopening a WASAPI
// device costs far more than feeding it silence.

// Bad: repeats the code.
// Set paused to true.
```

## Git

- Nhánh `feat/m1-equalizer`, `fix/seek-click`. Không đẩy thẳng lên `main`.
- Commit theo Conventional Commits: `feat(dsp): add ten-band equalizer`.
- Mỗi PR ứng với một việc trong `docs/06-milestones.md`, gồm: đã làm gì, đã kiểm tra thế nào, **chưa kiểm tra được gì**.
- Không commit file nhạc hay phim có bản quyền. File test được sinh bằng code.

## Trung thực khi báo cáo

Máy chạy AI thường không có loa, GPU hay màn hình. Nếu chưa nghe hoặc chưa nhìn thấy kết quả thì ghi rõ "cần người kiểm tra trên máy thật" và nêu từng bước. Không viết "chạy tốt" cho thứ mới chỉ biên dịch được. Không xóa, nới lỏng hay bỏ qua test để CI xanh.
