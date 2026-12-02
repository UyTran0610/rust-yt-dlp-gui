# Rust yt-dlp GUI

Ứng dụng desktop native (Rust + [egui](https://github.com/emilk/egui)) tải video/audio từ 1000+ nguồn
(Youtube, TikTok, Instagram, X/Twitter, Reddit, Facebook, Vimeo, Twitch…) — chuyển thể hoàn toàn từ
[ReClip](https://github.com/averygan/reclip) (Python/Flask) sang Rust.

Không cần Docker, không cần Python. Một file `.exe`, cài xong là chạy.

![Rust](https://img.shields.io/badge/rust-1.80%2B-orange)
![License](https://img.shields.io/badge/license-MIT-green)

![Giao diện chính](assets/screenshot-main.png)

![Thẻ video sau khi lấy thông tin](assets/screenshot-ui.png)

![Phần Cài đặt](assets/screenshot-settings.png)

## Tính năng

- Tải video từ mọi trang mà yt-dlp hỗ trợ
- Xuất **MP4** (ghép video + audio) hoặc **MP3** (trích audio)
- Chọn chất lượng theo độ phân giải (2160p / 1440p / 1080p / 720p …)
- Dán nhiều URL cùng lúc, tự bỏ trùng lặp
- Ô nhập URL hỗ trợ **dán / chép / cắt**: chuột phải → menu ngữ cảnh, hoặc phím tắt
  `Ctrl+V` / `Ctrl+C` / `Ctrl+X` / `Ctrl+A`
- Tự động mở rộng **playlist YouTube** (URL có `list=`)
- Thanh tiến trình, tốc độ, ETA theo thời gian thực; huỷ tải giữa chừng
- Lưu file tự động vào thư mục Downloads (đổi được trong phần Cài đặt)
- App **tự tải và cập nhật yt-dlp** — có nút bấm cập nhật, không cần cài Python/pip
- Tải kèm ffmpeg khi cần (để ghép video và chuyển MP3), cũng có nút **Cập nhật ffmpeg**

## Yêu cầu

- Windows 10/11, 64-bit
- Không cần cài sẵn `yt-dlp`, `ffmpeg` hay Python — app tải về giúp bạn

## Cài đặt

Tải `RustYtDlpGui-0.1.0-win64.zip` trong thư mục `dist/`, giải nén ra bất kỳ đâu rồi chạy
`rust-yt-dlp-gui.exe` (không cài đặt, không cần quyền admin).

Trong gói zip có:

| File | Mô tả |
| --- | --- |
| `rust-yt-dlp-gui.exe` | ứng dụng chính |
| `ytdlp-check.exe` | công cụ dòng lệnh kiểm tra yt-dlp/ffmpeg và đọc metadata |
| `README.md`, `LICENSE` | tài liệu |

Muốn có shortcut trên Desktop và gỡ cài đặt từ *Settings › Apps* thì dùng bản installer
(.exe) — xem mục *Đóng gói installer NSIS* bên dưới.

Lần chạy đầu tiên, app sẽ tự tải `yt-dlp.exe` bản mới nhất từ GitHub Releases vào
thư mục `tools\` ngay cạnh file `.exe` — app chạy hoàn toàn portable, copy nguyên
thư mục sang máy khác là dùng được ngay (xem mục *Chế độ portable* bên dưới).

## Sử dụng

1. Dán một hoặc nhiều URL vào ô nhập (ngăn cách bằng dấu phẩy hoặc xuống dòng)
2. Chọn **MP4** (video) hoặc **MP3** (audio)
3. Bấm **Lấy thông tin**
4. Chọn chất lượng nếu muốn, bấm **Tải** trên từng thẻ hoặc **Tải tất cả**
5. Khi xong, bấm **Mở thư mục** để mở vị trí file, hoặc **Lưu as…** để chọn nơi khác

## Cập nhật yt-dlp

Mở **⚙ Cài đặt** → **Cập nhật yt-dlp**. App tải bản release mới nhất từ
`github.com/yt-dlp/yt-dlp` và thay thế bản cũ (hiển thị tiến trình tải).

App cũng tự cập nhật ở lần chạy đầu tiên nếu máy chưa có `yt-dlp`. Nếu bạn muốn dùng bản
`yt-dlp` cài sẵn của hệ thống (ví dụ bản cài bằng `pip`), bấm **Chọn file…** trong phần Cài đặt.

> Vì sao cần cập nhật thường xuyên? yt-dlp phải theo kịp thay đổi của từng nền tảng; nhiều
> lỗi "không tải được" chỉ được giải quyết bằng cách cập nhật extractor.

## Cập nhật ffmpeg

Cùng trong **⚙ Cài đặt**, mục **ffmpeg** có nút **Cập nhật ffmpeg** (hiển thị là
**Tải ffmpeg** nếu máy chưa có). App tải bản Windows essentials (~114 MB) từ gyan.dev rồi
giải nén `ffmpeg.exe` vào thư mục `tools\` cạnh file `.exe`.

ffmpeg chỉ cần khi ghép video+audio (MP4) hoặc chuyển sang MP3 — nên nếu bạn chỉ tải MP4
một luồng sẵn có thì không cần cài.

## Ô nhập URL: dán / chép / cắt

| Thao tác | Cách dùng |
| --- | --- |
| Dán | `Ctrl+V` hoặc chuột phải → **Dán** |
| Chép | `Ctrl+C` (chép phần đang bôi đen) hoặc chuột phải → **Chép** (chép cả nội dung nếu chưa bôi đen) |
| Cắt | `Ctrl+X` hoặc chuột phải → **Cắt** |
| Chọn tất cả | `Ctrl+A` hoặc chuột phải → **Chọn tất cả** |
| Xoá hết | chuột phải → **Xoá hết** |

Mọi chữ hiển thị trong app (tên video, thông báo lỗi, đường dẫn…) cũng bôi đen
bằng chuột rồi copy bằng `Ctrl+C` được.

## Chế độ portable

App không cài gì vào hệ thống: mọi dữ liệu nằm cạnh file `.exe`.

```
RustYtDlpGui-0.1.0-win64\
├─ rust-yt-dlp-gui.exe
├─ ytdlp-check.exe
├─ tools\          ← yt-dlp.exe + ffmpeg.exe do app tải về
├─ tmp\            ← file tải dở, tự xoá sau khi chuyển sang thư mục lưu
└─ settings.json   ← tuỳ chọn của bạn
```

Chép nguyên thư mục này sang máy khác là chạy được ngay. Nếu thư mục chứa file
`.exe` không ghi được (ví dụ đặt trong `Program Files`), app tự chuyển sang dùng
`%APPDATA%\rust-yt-dlp-gui` — đường dẫn đang dùng luôn hiện ở mục
**⚙ Cài đặt**.

## Build từ mã nguồn

```bash
git clone <repo>
cd rust-yt-dlp-gui
cargo build --release          # -> target\release\rust-yt-dlp-gui.exe
pwsh -File build-release.ps1   # -> dist\RustYtDlpGui-0.1.0-win64.zip
```

### Đóng gói installer NSIS (tuỳ chọn)

Cần cài [NSIS](https://nsis.sourceforge.io/) trước:

```bash
winget install --id NSIS.NSIS -e
pwsh -File build-installer.ps1     # -> dist\RustYtDlpGui-0.1.0-setup.exe
```

Installer cài theo user vào `%LOCALAPPDATA%\Programs\RustYtDlpGui`, có shortcut Desktop +
Start Menu và gỡ cài đặt được từ *Settings › Apps*.

### Kiểm tra phần lõi

```bash
ytdlp-check.exe              # kiểm tra yt-dlp + ffmpeg
ytdlp-check.exe <url>        # đọc metadata của một video
```

## Cấu trúc mã nguồn

```
src/
  lib.rs       khai báo module dùng chung cho app GUI và công cụ dòng lệnh
  main.rs      điểm vào app GUI (egui + tokio runtime)
  bin/
    ytdlp-check.rs  công cụ dòng lệnh kiểm tra yt-dlp/ffmpeg, đọc metadata, tải thử
  app.rs       toàn bộ giao diện (egui): URL, thẻ video, tiến trình, phần Cài đặt
  download.rs  quản lý phiên tải: chạy yt-dlp, đọc tiến trình, huỷ, đổi tên file
  info.rs      lấy metadata (title/thumbnail/danh sách chất lượng) + mở rộng playlist
  ytdlp.rs     tìm/tải/cập nhật binary yt-dlp từ GitHub Releases
  ffmpeg.rs    phát hiện, tải & cập nhật ffmpeg
  clipboard.rs đọc/ghi clipboard hệ thống + thao tác vùng bôi đen trong ô nhập
  paths.rs     thư mục dữ liệu, tên file an toàn, mở Explorer
  settings.rs  lưu cấu hình (thư mục lưu, đường dẫn yt-dlp/ffmpeg tuỳ chỉnh)
assets/
  fonts/       DejaVu Sans (+Bold, Mono) nhúng sẵn để hiển thị đúng dấu tiếng Việt
  icon.ico     icon của app (sinh bằng assets/make-icon.ps1)
installer/     script NSIS cho bản cài Windows (tuỳ chọn)
```

## Bản Android

Chưa phát hành. Kiến trúc hiện tại đã tách phần lõi (`info`, `download`, `ytdlp`) khỏi lớp giao
diện, nên khi làm bản Android sẽ dùng lại nguyên phần lõi và chỉ thay lớp UI.
Lưu ý kỹ thuật: `yt-dlp` là Python, trên Android cần binary `yt-dlp` tương thích
(termux/proot hoặc bản đóng gói riêng) — phần này sẽ xử lý ở giai đoạn sau.

## Disclaimer

Công cụ này dành cho mục đích cá nhân. Vui lòng tôn trọng bản quyền và điều khoản dịch vụ của
các nền tảng mà bạn tải nội dung. Người phát triển không chịu trách nhiệm cho việc sử dụng sai mục đích.

## License

[MIT](LICENSE)
