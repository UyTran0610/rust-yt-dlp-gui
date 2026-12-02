# Rust yt-dlp GUI

Ứng dụng desktop native viết bằng Rust và [egui](https://github.com/emilk/egui), dùng để tải video và âm thanh
từ hơn 1000 nguồn (YouTube, TikTok, Instagram, X/Twitter, Reddit, Facebook, Vimeo, Twitch và nhiều trang khác)
thông qua [yt-dlp](https://github.com/yt-dlp/yt-dlp). Dự án được chuyển thể từ
[ReClip](https://github.com/averygan/reclip) (Python/Flask) sang Rust.

Ứng dụng không cần Docker hay Python và chạy ở chế độ portable: giải nén là dùng được, không cần cài đặt
hay quyền quản trị.

![Rust](https://img.shields.io/badge/rust-1.95%2B-orange)
![License](https://img.shields.io/badge/license-MIT-green)

![Giao diện chính](assets/screenshot-main.png)

![Thẻ video sau khi lấy thông tin](assets/screenshot-ui.png)

![Phần Cài đặt](assets/screenshot-settings.png)

## Tính năng

**Tải xuống**

- Tải video từ mọi trang mà yt-dlp hỗ trợ.
- Xuất **MP4** (ghép video và âm thanh) hoặc **MP3** (trích âm thanh). Chất lượng MP3 chọn được: tốt nhất, 320, 192 hoặc 128 kbps.
- Chọn chất lượng theo độ phân giải (2160p, 1440p, 1080p, 720p...). Mỗi mức hiển thị kèm dung lượng ước tính, và hậu tố fps khi video từ 50 fps trở lên (ví dụ `1080p60`).
- Dán nhiều URL cùng lúc, tự loại bỏ URL trùng.
- Tự mở rộng **playlist** khi URL có tham số `list=`. Có thể chọn từng video, chọn tất cả hoặc tải theo phạm vi (ví dụ `2-5`).
- Tải đồng thời tối đa 3 video, các video còn lại xếp hàng chờ và vẫn hủy được.
- Hiển thị tiến trình, tốc độ và thời gian còn lại theo thời gian thực. Có thể hủy, thử lại hoặc tải lại từng video.
- Sau khi tải xong, mở thư mục chứa file hoặc lưu bản sao sang vị trí khác.

**Tùy chọn nâng cao (trong Cài đặt)**

- Dùng cookie từ Firefox, Chrome hoặc Edge để xem các video yêu cầu đăng nhập.
- Mẫu tên file theo cú pháp yt-dlp, ví dụ `%(uploader)s - %(title)s.%(ext)s`.
- Proxy (ví dụ `socks5://127.0.0.1:1080`) và giới hạn tốc độ tải (ví dụ `2M`).
- Nhúng phụ đề và ảnh thumbnail vào file (cần ffmpeg).
- Giao diện sáng hoặc tối.

**Công cụ đi kèm**

- Tự tải và cập nhật yt-dlp, có nút cập nhật trong Cài đặt.
- Tự tải ffmpeg khi cần (để ghép video, chuyển MP3, nhúng phụ đề và thumbnail), có nút **Cập nhật ffmpeg**.

**Thao tác ô nhập URL**

- Dán, chép, cắt, chọn tất cả và xóa hết bằng menu chuột phải hoặc nút **Dán** / **Xoá**.
- Phím tắt: `Ctrl+V`, `Ctrl+C`, `Ctrl+X`, `Ctrl+A`.
- Dán link sẽ tự lấy thông tin. Có thể bấm `Ctrl+Enter` để lấy thông tin thủ công.

## Yêu cầu

- Windows 10/11, 64-bit.
- Không cần cài sẵn yt-dlp, ffmpeg hay Python: ứng dụng tự tải về khi cần.
- Kết nối Internet để tải công cụ và truy cập GitHub Releases.

Mã nguồn có nhánh xử lý cho macOS và Linux (tên file binary, mở trình quản lý file), nhưng bản dựng chính thức
và việc tự tải ffmpeg hiện chỉ hỗ trợ Windows. Trên hệ điều hành khác, hãy cài ffmpeg thủ công.

## Cài đặt

Tải `RustYtDlpGui-0.1.0-win64.zip` trong thư mục `dist/`, giải nén vào bất kỳ thư mục nào rồi chạy
`rust-yt-dlp-gui.exe`.

Gói zip gồm:

| File | Mô tả |
| --- | --- |
| `rust-yt-dlp-gui.exe` | Ứng dụng chính |
| `ytdlp-check.exe` | Công cụ dòng lệnh kiểm tra yt-dlp, ffmpeg và đọc metadata |
| `README.md`, `LICENSE` | Tài liệu và giấy phép |

Nếu cần shortcut trên Desktop và muốn gỡ cài đặt từ *Settings > Apps*, hãy dùng bản installer
(xem mục *Đóng gói installer NSIS*).

Khi khởi động, ứng dụng tìm yt-dlp theo thứ tự sau: đường dẫn bạn chỉ định trong Cài đặt, thư mục `tools\` cạnh
file `.exe`, rồi biến môi trường `PATH`. Nếu không tìm thấy, ứng dụng tự tải bản mới nhất từ GitHub Releases vào
`tools\`. ffmpeg được tìm theo cùng thứ tự nhưng không tự tải; bạn chủ động tải bằng nút **Tải ffmpeg** trong Cài đặt.

## Sử dụng

1. Dán một hoặc nhiều URL vào ô nhập (ngăn cách bằng dấu phẩy hoặc xuống dòng).
2. Chọn **Video MP4** hoặc **Âm thanh MP3**.
3. Bấm **Lấy thông tin** (hoặc dán link để ứng dụng tự lấy).
4. Chọn chất lượng nếu cần, rồi bấm nút tải trên từng thẻ hoặc **Tải tất cả**.
5. Khi hoàn tất, bấm **Mở thư mục** để xem file hoặc **Lưu thành...** để lưu sang nơi khác.

Có thể xóa từng video khỏi danh sách bằng nút X ở góc phải thẻ, hoặc dùng **Xoá danh sách** để dọn các video
không còn đang tải.

## Cập nhật yt-dlp

Vào **Cài đặt** và bấm **Cập nhật yt-dlp**. Ứng dụng tải bản release mới nhất từ
`github.com/yt-dlp/yt-dlp` vào thư mục `tools\`, hiển thị tiến trình và thay thế bản cũ.

Nếu muốn dùng bản yt-dlp có sẵn trên máy (ví dụ bản cài bằng `pip`), bấm **Chọn file...** trong phần Cài đặt.

> yt-dlp cần được cập nhật thường xuyên để theo kịp thay đổi của từng nền tảng. Nhiều lỗi "không tải được"
> chỉ được khắc phục bằng cách cập nhật extractor.

## Cập nhật ffmpeg

Trong **Cài đặt**, mục **ffmpeg** có nút **Tải ffmpeg** (hiển thị là **Cập nhật ffmpeg** nếu đã cài).
Ứng dụng tải bản Windows "essentials" (khoảng 114 MB) từ gyan.dev, rồi giải nén `ffmpeg.exe` vào `tools\`.

ffmpeg cần cho các tác vụ sau: ghép luồng video và âm thanh thành MP4, chuyển sang MP3, nhúng phụ đề và nhúng
thumbnail. Nếu thiếu ffmpeg, các tác vụ này sẽ báo lỗi kèm hướng dẫn cài đặt.

## Chế độ portable

Ứng dụng không ghi gì vào hệ thống. Mọi dữ liệu nằm cạnh file `.exe`:

```
RustYtDlpGui-0.1.0-win64\
├─ rust-yt-dlp-gui.exe
├─ ytdlp-check.exe
├─ tools\            yt-dlp.exe và ffmpeg.exe do ứng dụng tải về
├─ tmp\              file đang tải dở, tự xóa sau khi chuyển sang thư mục lưu
└─ settings.json     tùy chọn của bạn
```

Có thể sao chép nguyên thư mục này sang máy khác để dùng ngay. Nếu thư mục chứa file `.exe` không ghi được
(ví dụ đặt trong `Program Files`), ứng dụng chuyển sang dùng `%APPDATA%\rust-yt-dlp-gui`. Đường dẫn đang dùng
được hiển thị trong **Cài đặt > Thông tin kỹ thuật**. Nếu có sẵn cấu hình cũ trong `%APPDATA%`, ứng dụng tự
chép sang thư mục portable ở lần chạy đầu.

Thư mục lưu video mặc định là Downloads (nếu không có thì dùng Desktop) và có thể đổi trong Cài đặt.

## Build từ mã nguồn

Yêu cầu Rust 1.95 trở lên (theo yêu cầu của egui/eframe 0.38).

```bash
git clone <repo>
cd rust-yt-dlp-gui
cargo build --release          # tạo target\release\rust-yt-dlp-gui.exe
pwsh -File build-release.ps1   # tạo dist\RustYtDlpGui-0.1.0-win64.zip
```

### Đóng gói installer NSIS (tùy chọn)

Cần cài [NSIS](https://nsis.sourceforge.io/) trước:

```bash
winget install --id NSIS.NSIS -e
pwsh -File build-installer.ps1     # tạo dist\RustYtDlpGui-0.1.0-setup.exe
```

Installer cài theo từng người dùng vào `%LOCALAPPDATA%\Programs\RustYtDlpGui`, tạo shortcut trên Desktop và
Start Menu, và có thể gỡ từ *Settings > Apps*.

### Kiểm tra phần lõi

```bash
ytdlp-check.exe              # kiểm tra yt-dlp và ffmpeg
ytdlp-check.exe <url>        # đọc metadata của một video
```

## Cấu trúc mã nguồn

```
src/
  lib.rs        khai báo module dùng chung cho ứng dụng GUI và công cụ dòng lệnh
  main.rs       điểm vào của ứng dụng GUI (egui và tokio runtime)
  bin/
    ytdlp-check.rs   công cụ dòng lệnh: kiểm tra yt-dlp/ffmpeg, đọc metadata, tải thử
  app.rs        toàn bộ giao diện (egui): ô nhập URL, thẻ video, tiến trình, Cài đặt
  download.rs   quản lý phiên tải: chạy yt-dlp, đọc tiến trình, hàng chờ, hủy, đổi tên file
  info.rs       lấy metadata (tiêu đề, thumbnail, danh sách chất lượng), mở rộng playlist, dịch thông báo lỗi
  ytdlp.rs      tìm, tải và cập nhật binary yt-dlp từ GitHub Releases
  ffmpeg.rs     phát hiện, tải và cập nhật ffmpeg
  clipboard.rs  đọc/ghi clipboard và thao tác vùng bôi đen trong ô nhập
  paths.rs      thư mục dữ liệu, tên file an toàn, mở trình quản lý file
  proc.rs       chạy tiến trình con không bật cửa sổ console trên Windows
  settings.rs   lưu và đọc cấu hình người dùng (settings.json)
  selftest.rs   logic tự kiểm tra phần lõi, dùng cho công cụ dòng lệnh
assets/
  fonts/        Inter (Regular, Bold) và DejaVu Sans (Regular, Bold, Mono), nhúng sẵn
                để hiển thị đúng dấu tiếng Việt và các ký hiệu
  icon.ico      icon của ứng dụng (sinh bằng assets/make-icon.ps1)
installer/      script NSIS cho bản cài Windows (tùy chọn)
```

## Bản Android

Chưa phát hành. Kiến trúc hiện tại đã tách phần lõi (`info`, `download`, `ytdlp`) khỏi lớp giao diện, nên khi
làm bản Android có thể dùng lại phần lõi và chỉ thay lớp UI. Cần lưu ý yt-dlp là chương trình Python, nên trên
Android phải có binary yt-dlp tương thích (Termux/proot hoặc bản đóng gói riêng). Phần này sẽ được xử lý ở
giai đoạn sau.

## Giấy phép và thành phần bên thứ ba

Mã nguồn của dự án được phát hành theo giấy phép [MIT](LICENSE).

| Thành phần | Giấy phép | Ghi chú |
| --- | --- | --- |
| Inter | SIL Open Font License 1.1 | Nhúng trong ứng dụng |
| DejaVu Sans | Giấy phép DejaVu (dòng Bitstream Vera) | Nhúng trong ứng dụng |
| yt-dlp | Unlicense | Tải về khi chạy |
| ffmpeg (bản gyan.dev) | GPLv3 | Tải về khi chạy, được gọi như một chương trình riêng, không nhúng vào ứng dụng |

Các thư viện Rust được dùng đều theo giấy phép mở (MIT, Apache-2.0 và tương đương). Nếu phân phối kèm
ffmpeg trong gói cài đặt, hãy đính kèm giấy phép GPL và thông tin nguồn của ffmpeg.

## Lưu ý sử dụng

Công cụ này dành cho mục đích cá nhân. Vui lòng tôn trọng bản quyền và điều khoản dịch vụ của các nền tảng mà
bạn tải nội dung. Tác giả không chịu trách nhiệm đối với việc sử dụng sai mục đích.