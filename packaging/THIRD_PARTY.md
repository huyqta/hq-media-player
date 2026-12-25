# Chương trình đi kèm

Hai chương trình này chạy riêng, app chỉ gọi chúng qua dòng lệnh. Phiên bản và checksum ở `packaging/tools.env` trong mã nguồn.

| Chương trình | Giấy phép | Mã nguồn |
|---|---|---|
| yt-dlp (bản chạy đóng gói sẵn) | GPLv3+ (mã yt-dlp theo Unlicense, bản đóng gói có thành phần GPL); chi tiết trong `yt-dlp-licenses.txt` | https://github.com/yt-dlp/yt-dlp, tag đúng phiên bản |
| Deno | MIT, © the Deno authors | https://github.com/denoland/deno |

Khi một lần tải lỗi, app chép yt-dlp sang thư mục cache và cho bản chép đó tự cập nhật.
