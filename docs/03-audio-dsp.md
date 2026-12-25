# 3. Âm thanh và DSP

Bên trong app chỉ có một định dạng: `f32` xen kẽ, 2 kênh, theo tần số lấy mẫu của thiết bị. Nguồn mono nhân đôi; nguồn 5.1 trộn xuống theo hệ số ITU-R BS.775. Chuyển sang kiểu mẫu của thiết bị ở bước cuối cùng.

### Hạn chế đã biết của symphonia 0.6.1

- AAC trong MP4/M4A: symphonia không cắt phần đệm của bộ mã hóa (khoảng 1024 đến 2112 khung ở đầu và cuối), nên đầu ra dài hơn nguồn một chút và chưa liền mạch tuyệt đối.
- WAV: tag trong chunk `INFO` bị bỏ qua; M2 đọc tag bằng `lofty`.
- MP4: sau khi đọc hết file, reader không trả thêm gói dù đã tua lại, nên `hq-audio` mở lại file trước khi tua.
- Opus trong Ogg: mốc thời gian gói còn tính cả pre-skip; `hq-audio` trừ đi khi tua.

## Vòng đời stream

- Mở thiết bị mặc định theo `default_output_config()`. Resample mọi bài về tần số đó; bỏ qua resample khi đã trùng.
- Ring buffer `rtrb` dài 500 ms. Bắt đầu phát khi đã đầy ít nhất 100 ms.
- Tạm dừng: callback giảm dần âm lượng trong 10 ms rồi xuất im lặng, **không** tiêu thụ ring buffer. Sau 10 giây tạm dừng thì hủy stream để máy có thể ngủ, lưu vị trí và dựng lại khi phát tiếp.
- Hết dữ liệu (underrun): xuất im lặng, tăng bộ đếm atomic. Không ghi log trong callback; luồng engine đọc bộ đếm và ghi.

## Tua

Xóa ring buffer phải do bên đọc (callback) làm:

1. Engine tăng `flush_generation`, ngừng nạp.
2. Callback thấy số mới thì giảm âm trong vài ms, bỏ hết mẫu đang có, ghi số đó vào `flushed_generation`.
3. Engine chờ xác nhận tối đa 200 ms. Quá hạn thì coi như thiết bị lỗi và dựng lại stream.
4. Engine tua bộ giải mã, `reset()` decoder và resampler, bỏ phần thừa để tới đúng khung cần, rồi nạp lại.

Khi kéo thanh tua liên tục, chỉ xử lý yêu cầu mới nhất.

## Vị trí và liền mạch

Callback đếm số khung **thực sự đã phát**. Engine giữ danh sách mốc `(khung bắt đầu, TrackId)`; vị trí trong bài bằng khung đã phát trừ mốc gần nhất. Nhờ vậy tên bài đổi đúng lúc nghe thấy, không phải lúc giải mã xong. Có thể trừ thêm độ trễ thiết bị mà cpal cung cấp.

Khi bài hiện tại còn dưới 5 giây chưa giải mã, mở sẵn bài sau và nạp nối tiếp. Dùng thông tin gapless của symphonia để cắt phần đệm của MP3. Crossfade trộn ở luồng engine với đường cong công suất không đổi (`cos`/`sin`).

## Chuỗi xử lý trong callback

```
ring → preamp → EQ 10 băng → limiter → balance → volume → loa
                                     └→ ring phân tích (trước volume)
```

Lấy mẫu phân tích trước volume để hiệu ứng vẫn chuyển động khi vặn nhỏ. Ring phân tích đầy thì bỏ mẫu, không chờ.

## Equalizer

- Tần số tâm: 31.25, 62.5, 125, 250, 500, 1k, 2k, 4k, 8k, 16k Hz.
- Mỗi băng là biquad peaking, công thức RBJ Audio EQ Cookbook, **Q = 1.41**, dải ±12 dB. Preamp ±12 dB.
- Tự viết biquad (Direct Form II Transposed) trong `hq-dsp`: chỉ vài chục dòng và test được trọn vẹn. Tính bằng `f64` cho băng thấp ổn định.
- Bỏ qua băng có tần số tâm từ 0.45 × tần số lấy mẫu trở lên.
- Cả 10 băng bằng 0 và preamp bằng 0 thì đi thẳng, đầu ra giống đầu vào từng bit.

```
A = 10^(gain_db/40)   w = 2π·f0/fs   α = sin(w)/(2Q)
b0 = 1+α·A   b1 = -2cos(w)   b2 = 1-α·A
a0 = 1+α/A   a1 = -2cos(w)   a2 = 1-α/A      (chia tất cả cho a0)
```

**Các băng chồng lên nhau.** Tính ở 48 kHz với Q = 1.41: riêng băng 1 kHz ở +12 dB cho đúng 12.0 dB tại tâm và khoảng 2.5 dB tại hai băng kề; cả 10 băng ở +12 dB cho đỉnh khoảng 18.4 dB. Vì vậy:

- Có tùy chọn "Tự động giảm preamp", mặc định bật: tính đỉnh của đáp ứng tổng trên lưới tần số logarit rồi hạ preamp bấy nhiêu dB.
- Đường cong vẽ trên giao diện là đáp ứng tổng thật, không phải nối các thanh trượt.

**Đổi tham số không gây tiếng nổ.** Hệ số tính ngoài callback, chuyển qua `triple_buffer`. Callback chạy song song bộ lọc cũ và mới, trộn chuyển trong 20 ms. Cấp phát sẵn cả hai bộ. Thay đổi đến giữa lúc đang trộn thì chờ xong lượt.

Preset đi kèm (dB, từ 31 Hz đến 16 kHz), tự soạn và có thể chỉnh:

| Tên | 31 | 62 | 125 | 250 | 500 | 1k | 2k | 4k | 8k | 16k |
|---|---|---|---|---|---|---|---|---|---|---|
| Flat | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| Rock | 4 | 3 | 2 | 0 | -1 | -1 | 1 | 2 | 3 | 4 |
| Bass | 6 | 5 | 4 | 2 | 0 | 0 | 0 | 0 | 0 | 0 |
| Vocal | -2 | -2 | -1 | 1 | 3 | 4 | 3 | 2 | 0 | -1 |
| Treble | 0 | 0 | 0 | 0 | 0 | 1 | 2 | 4 | 5 | 6 |
| Night | -4 | -3 | -1 | 0 | 1 | 2 | 2 | 1 | -1 | -3 |

## Limiter

Đỉnh nhìn trước 5 ms, trần -1 dBFS, thả 100 ms, hai kênh giảm cùng nhau để không lệch hình ảnh âm thanh. Bộ đệm trễ cấp phát sẵn. Khi EQ và ReplayGain đều tắt thì bỏ qua limiter nhưng giữ nguyên độ trễ, để bật tắt không gây tiếng nổ.

## Spectrum và oscilloscope

- FFT 4096 mẫu, cửa sổ Hann, trộn hai kênh, tính lại mỗi khung hình trên luồng UI, bộ đệm dùng lại.
- Chuẩn hóa để sóng sin toàn thang ở giữa bin cho 0 dBFS (nhân 2, chia tổng cửa sổ).
- Đỉnh cục bộ được nội suy parabol (trên thang dB) với hai bin kề. Không có bước này, sin nằm giữa hai bin đọc hụt tới 1.4 dB (1 kHz ở 48 kHz hụt khoảng 0.6 dB), trượt test ±0.5 dB.
- Số cột 20 đến 64, chia theo logarit 40 Hz đến 16 kHz, mỗi cột lấy giá trị lớn nhất. Cột tần thấp hẹp hơn một bin thì nội suy.
- Thang hiển thị -70 đến 0 dB. Cột lên ngay, xuống 30 dB/giây; vạch đỉnh giữ 0.5 giây rồi rơi nhanh dần. Tính theo thời gian thực trôi qua, không theo số khung hình.
- Oscilloscope: căn theo điểm cắt 0 đi lên để hình đứng yên hơn.

## Waveform cả bài

Luồng riêng giải mã cả bài, chia tối đa 4000 đoạn, mỗi đoạn lưu min, max và RMS dạng `i16`. Vẽ dần khi có dữ liệu. Lưu cache theo đường dẫn, kích thước và thời gian sửa file. Đổi bài thì hủy việc đang làm.

## Test bắt buộc

| Thứ | Kiểm tra |
|---|---|
| Biquad | Tăng ích đo tại tần số tâm đúng ±0.1 dB cho mọi băng, ở 44.1, 48, 96 kHz |
| EQ phẳng | Đầu ra giống đầu vào từng bit |
| EQ bất kỳ (`proptest`) | Không sinh NaN hay vô cực; im lặng vào thì ra im lặng |
| Đổi EQ giữa sóng sin | Không có bước nhảy lớn bất thường giữa hai mẫu kề |
| Limiter | Không mẫu nào vượt trần, kể cả khi đầu vào +18 dB |
| FFT | Sin 1 kHz toàn thang cho đỉnh đúng cột, 0 dBFS ±0.5 dB |
| Callback | Chạy dưới `assert_no_alloc` qua phát, tạm dừng, tua, đổi EQ |
| Tua | FLAC tới đúng khung yêu cầu |
| Liền mạch | Hai WAV cắt từ một sóng sin, phát nối không thừa thiếu mẫu |

File test sinh bằng code. Định dạng nén thì tạo từ sóng sin bằng `ffmpeg`, commit file nhỏ kèm script tạo.
