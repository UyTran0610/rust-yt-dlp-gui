# Rust yt-dlp GUI

Ứng dụng desktop native viết bằng Rust và [egui](https://github.com/emilk/egui), dùng để tải video và âm thanh
từ hơn 1000 nguồn (YouTube, TikTok, Instagram, X/Twitter, Reddit, Facebook, Vimeo, Twitch và nhiều trang khác)
thông qua [yt-dlp](https://github.com/yt-dlp/yt-dlp). Dự án được chuyển thể từ
[ReClip](https://github.com/averygan/reclip) (Python/Flask) sang Rust.

Ứng dụng không cần Docker hay Python và chạy ở chế độ portable: giải nén là dùng được, không cần cài đặt
hay quyền quản trị.

![Rust](https://img.shields.io/badge/rust-1.95%2B-orange)
![License](https://img.shields.io/badge/license-MIT-green)

![Phần Cài đặt](assets/screenshot-settings.png)

![Thẻ video sau khi lấy thông tin](assets/screenshot-ui.png)

## Tính năng

**Tải xuống**

- Tải video từ mọi trang mà yt-dlp hỗ trợ.
- Xuất **MP4** (ghép video và âm thanh) hoặc âm thanh ở nhiều định dạng: **MP3**, M4A, Opus, FLAC, WAV, hoặc giữ nguyên bản gốc (không mã hoá lại). Chất lượng MP3 chọn được: tốt nhất, 320, 192 hoặc 128 kbps.
- Chọn chất lượng theo độ phân giải (2160p, 1440p, 1080p, 720p...). Mỗi mức hiển thị kèm dung lượng ước tính, và hậu tố fps khi video từ 50 fps trở lên (ví dụ `1080p60`).
- Chế độ codec: **chất lượng cao nhất** (có thể AV1/VP9) hoặc **tương thích** (H.264 + AAC) để mở được trên iPhone, Smart TV, Premiere…
- Dán nhiều URL cùng lúc, tự loại bỏ URL trùng. Nhập danh sách URL từ file `.txt` bằng nút **Nhập file .txt**.
- Tìm kiếm trực tiếp bằng cú pháp của yt-dlp, ví dụ `ytsearch5:tên bài hát` (mỗi từ khoá một dòng).
- Tự mở rộng **playlist, kênh YouTube, album, trang cá nhân** — app hỏi trực tiếp yt-dlp nên không chỉ nhận diện được URL có `list=`. Có thể chọn từng video, chọn tất cả hoặc tải theo phạm vi (ví dụ `2-5`).
- Chế độ xử lý URL: **tự động** (URL có mã video → đúng video đó; kênh/playlist → bung toàn bộ), **luôn bung** hoặc **chỉ video này**.
- Tải đồng thời tối đa 3 video, các video còn lại xếp hàng chờ và vẫn hủy được.
- Hiển thị tiến trình, tốc độ và thời gian còn lại theo thời gian thực. Có thể hủy, thử lại hoặc tải lại từng video.
- Sau khi tải xong, mở thư mục chứa file hoặc lưu bản sao sang vị trí khác.

**Tùy chọn nâng cao (trong Cài đặt)**

- Cookie từ Firefox, Chrome, Edge, Chromium, Brave, Opera hoặc Vivaldi; hoặc trỏ tới file `cookies.txt` (hữu ích khi Chrome/Edge mới khoá cookie).
- Mẫu tên file theo cú pháp yt-dlp, ví dụ `%(uploader)s - %(title)s.%(ext)s`. Mặc định là `%(title).100B [%(id)s].%(ext)s`: tiêu đề cắt còn 100 byte và kèm id của video để tên file không quá dài và không trùng nhau. Mẫu có thư mục con (ví dụ `%(uploader)s/%(title)s.%(ext)s`) cũng được giữ nguyên cấu trúc khi lưu.
- Phụ đề: nhúng vào file, tải file `.srt` rời, lấy cả phụ đề tự động của YouTube, chọn ngôn ngữ (mặc định `vi,en.*`) và chuyển đổi định dạng (ví dụ `srt`).
- Nhúng metadata (tên bài, ca sĩ, album…) và giữ danh sách chapter trong file.
- **SponsorBlock**: cắt bỏ hoặc đánh dấu chapter các đoạn quảng cáo tài trợ, intro/outro (cần ffmpeg).
- Cắt tải một đoạn theo thời gian (ví dụ `*01:20-03:45`) hoặc tách video dài thành nhiều file theo chapter.
- Tải nhanh nhiều luồng (`-N`) cho video chia mảnh.
- Bộ nhớ video đã tải (`--download-archive`) để bỏ qua video cũ khi tải lại cùng playlist/kênh.
- Livestream: tải từ đầu buổi phát (`--live-from-start`) hoặc chờ tới khi livestream mở màn (`--wait-for-video`, tự thử lại mỗi 10-60 giây).
- Nghỉ giữa các video (`--sleep-interval`) và bộ lọc video (`--match-filters`) khi tải playlist lớn.
- Proxy (ví dụ `socks5://127.0.0.1:1080`) và giới hạn tốc độ tải (ví dụ `2M`).
- Giao diện sáng, tối hoặc theo hệ thống.

**Công cụ đi kèm**

- Tự tải và cập nhật yt-dlp, có mục kiểm tra cập nhật trong Cài đặt. Chọn được kênh **ổn định** hoặc **nightly** (vá lỗi trong ngày khi YouTube đổi thuật toán).
- Tự tải ffmpeg lần đầu mở app trên Windows (khoảng 114 MB, tắt bằng đường dẫn ffmpeg riêng trong Cài đặt); nút **Tải ffmpeg** trong Cài đặt để tải lại khi cần. Dùng cho ghép video, chuyển đổi âm thanh, nhúng phụ đề và thumbnail.
- Quản lý **JavaScript runtime** (Deno, Node.js, QuickJS, Bun) — bắt buộc với yt-dlp từ 2025.11.12 để giải mã chữ ký YouTube. Ứng dụng tự dò runtime có sẵn và có nút **Tải Deno** để cài vào thư mục `tools\`.
- Chỉ định đường dẫn yt-dlp / ffmpeg tuỳ chỉnh trong Cài đặt.

**Thao tác ô nhập URL**

- Dán, chép, cắt, chọn tất cả và xóa hết bằng menu chuột phải hoặc nút **Dán link** / **Xoá hết** / **Nhập file .txt**.
- Phím tắt: `Ctrl+V`, `Ctrl+C`, `Ctrl+X`, `Ctrl+A`.
- Dán link sẽ tự lấy thông tin. Có thể bấm `Ctrl+Enter` để lấy thông tin thủ công.

## Yêu cầu

- Windows 10/11, 64-bit.
- Không cần cài sẵn yt-dlp, ffmpeg, Deno hay Python: yt-dlp và ffmpeg tự tải lần đầu mở app; Deno tải bằng nút trong Cài đặt.
- Kết nối Internet để tải công cụ và truy cập GitHub Releases.

Mã nguồn có nhánh xử lý cho macOS và Linux (tên file binary, mở trình quản lý file), nhưng bản dựng chính thức
và nút **Tải ffmpeg** hiện chỉ hỗ trợ Windows. Trên hệ điều hành khác, hãy cài ffmpeg thủ công.

## Cài đặt

Tải `RustYtDlpGui-0.1.0-win64.zip` trong phần `Releases`, giải nén vào bất kỳ thư mục nào rồi chạy
`rust-yt-dlp-gui.exe`.

Gói zip gồm:

| File | Mô tả |
| --- | --- |
| `rust-yt-dlp-gui.exe` | Ứng dụng chính |
| `ytdlp-check.exe` | Công cụ dòng lệnh kiểm tra yt-dlp, ffmpeg và đọc metadata |
| `README.md`, `LICENSE` | Tài liệu và giấy phép |

Khi khởi động, ứng dụng tìm yt-dlp theo thứ tự sau: đường dẫn bạn chỉ định trong Cài đặt, thư mục `tools\` trong
thư mục dữ liệu (cạnh file `.exe` với bản portable), rồi biến môi trường `PATH`. Nếu không tìm thấy, ứng dụng tự tải bản mới nhất từ GitHub Releases vào
`tools\`. ffmpeg được tìm theo cùng thứ tự và tự tải lần đầu mở app nếu chưa có (trừ khi bạn đặt đường dẫn ffmpeg riêng trong Cài đặt); nút **Tải ffmpeg** dùng để tải lại.

## Sử dụng

1. Dán một hoặc nhiều URL vào ô nhập (mỗi dòng một mục). Ô nhập cũng nhận từ khoá tìm kiếm kiểu
   `ytsearch5:...` và có nút **Nhập file .txt** để nạp danh sách URL từ file.
2. Chọn **Video MP4** hoặc **Âm thanh MP3**.
3. Bấm **Lấy thông tin** (hoặc dán link để ứng dụng tự lấy).
4. Chọn chất lượng nếu cần, rồi bấm nút tải trên từng thẻ hoặc **Tải tất cả**.
5. Khi hoàn tất, bấm **Mở thư mục** để xem file hoặc **Lưu thành...** để lưu sang nơi khác.

Có thể xóa từng video khỏi danh sách bằng nút X ở góc phải thẻ, hoặc dùng **Xoá danh sách** để dọn các video
không còn đang tải.

## Cập nhật yt-dlp

Vào **Cài đặt > Công cụ & cập nhật** và bấm **Kiểm tra cập nhật**; nếu có bản mới, bấm **Cập nhật lên …**. Ứng dụng
cũng tự kiểm tra khi khởi động, tải bản release mới nhất từ
`github.com/yt-dlp/yt-dlp` vào thư mục `tools\`, hiển thị tiến trình và thay thế bản cũ.

Bạn có thể chọn kênh cập nhật trong Cài đặt:

- **Ổn định** — bản release chính thức, ra khoảng một tháng một lần.
- **Nightly** — bản dựng hằng đêm từ nhánh `master`, vá lỗi trong ngày. Nên dùng khi YouTube vừa đổi thuật toán
  và bản ổn định bị lỗi.

Nếu muốn dùng bản yt-dlp có sẵn trên máy (ví dụ bản cài bằng `pip`), điền đường dẫn vào ô **yt-dlp.exe** trong Cài đặt.

> yt-dlp cần được cập nhật thường xuyên để theo kịp thay đổi của từng nền tảng. Nhiều lỗi "không tải được"
> chỉ được khắc phục bằng cách cập nhật extractor.

## JavaScript runtime cho YouTube

Từ yt-dlp **2025.11.12**, YouTube cần một JavaScript runtime bên ngoài để giải mã chữ ký video. Thiếu runtime thì
một số video sẽ thiếu định dạng chất lượng cao hoặc báo lỗi trích xuất.

Ứng dụng tự dò các runtime theo thứ tự ưu tiên của yt-dlp: **Deno → Node.js → QuickJS → Bun** (tìm trong
thư mục `tools\`, cạnh file `.exe`, rồi `PATH`) và tự truyền `--js-runtimes` cho yt-dlp. Nếu máy chưa có runtime
nào, bấm **Tải Deno** trong phần Cài đặt — ứng dụng tải bản Deno mới nhất từ GitHub Releases và giải nén
`deno.exe` vào `tools\` (cùng thư mục với `yt-dlp.exe`).

Cờ `--js-runtimes` chỉ được truyền khi yt-dlp từ 2025.11.12 trở lên, nên bản cũ hơn vẫn chạy bình thường.

## Cập nhật ffmpeg

Lần đầu mở app, ứng dụng tự tải ffmpeg nếu chưa có (trừ khi đã đặt đường dẫn riêng). Trong **Cài đặt**, mục **ffmpeg** có nút **Tải ffmpeg** để tải lại. Khi đã cài, bấm **Kiểm tra cập nhật** để xem bản mới;
nếu có, nút **Cập nhật lên …** hiện ra.
Ứng dụng tải bản Windows "essentials" (khoảng 114 MB) từ gyan.dev, rồi giải nén `ffmpeg.exe` vào `tools\`.

ffmpeg cần cho các tác vụ sau: ghép luồng video và âm thanh thành MP4, chuyển đổi âm thanh, nhúng phụ đề,
nhúng thumbnail, nhúng metadata và cắt đoạn SponsorBlock. Nếu thiếu ffmpeg, các tác vụ này sẽ báo lỗi kèm
hướng dẫn cài đặt.

## Chế độ portable

Ứng dụng không ghi gì vào hệ thống. Mọi dữ liệu nằm cạnh file `.exe`:

```
RustYtDlpGui-0.1.0-win64\
├─ rust-yt-dlp-gui.exe
├─ ytdlp-check.exe
├─ tools\            yt-dlp.exe, ffmpeg.exe và deno.exe do ứng dụng tải về
├─ tmp\              file đang tải dở, tự xóa sau khi chuyển sang thư mục lưu
├─ download-archive.txt   danh sách video đã tải (nếu bật "Nhớ video đã tải")
├─ settings.json     tùy chọn của bạn
└─ history.json      danh sách file đã tải (panel "Đã tải")
```

Có thể sao chép nguyên thư mục này sang máy khác để dùng ngay. Nếu thư mục chứa file `.exe` không ghi được
(ví dụ đặt trong `Program Files`), ứng dụng chuyển sang dùng `%APPDATA%\rust-yt-dlp-gui`. Đường dẫn đang dùng
được hiển thị trong **Cài đặt > Thông tin kỹ thuật**. Nếu có sẵn cấu hình cũ trong `%APPDATA%`, ứng dụng tự
chép sang thư mục portable ở lần chạy đầu.

Thư mục lưu video mặc định là Downloads (nếu không có thì dùng Desktop) và có thể đổi trong Cài đặt.

## Build từ mã nguồn

Yêu cầu Rust 1.95 trở lên (theo yêu cầu của egui/eframe 0.37).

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
ytdlp-check.exe                              # kiểm tra yt-dlp và ffmpeg
ytdlp-check.exe <url>                        # đọc metadata của một video
ytdlp-check.exe <url> --download             # tải thử
ytdlp-check.exe <url> --download --template "%(uploader)s/%(title)s.%(ext)s"
ytdlp-check.exe --install-ffmpeg             # tải ffmpeg (Windows)
```

## Cấu trúc mã nguồn

```
src/
  lib.rs        khai báo module dùng chung cho ứng dụng GUI và công cụ dòng lệnh
  main.rs       điểm vào của ứng dụng GUI (egui và tokio runtime)
  bin/
    ytdlp-check.rs   công cụ dòng lệnh: kiểm tra yt-dlp/ffmpeg, đọc metadata, tải thử
  app.rs        toàn bộ giao diện (egui): ô nhập URL, thẻ video, tiến trình, Cài đặt
  download.rs   quản lý phiên tải: dựng tham số yt-dlp, đọc tiến trình, hàng chờ, hủy, đổi tên file
  info.rs       lấy metadata (tiêu đề, thumbnail, danh sách chất lượng), dò playlist/kênh, dịch thông báo lỗi
  ytdlp.rs      tìm, tải và cập nhật binary yt-dlp từ GitHub Releases (kênh stable/nightly)
  ffmpeg.rs     phát hiện, tải và cập nhật ffmpeg
  jsruntime.rs  phát hiện JavaScript runtime (Deno/Node/QuickJS/Bun) và cài Deno cho yt-dlp
  clipboard.rs  đọc/ghi clipboard và thao tác vùng bôi đen trong ô nhập
  paths.rs      thư mục dữ liệu, tên file an toàn, mở trình quản lý file
  proc.rs       chạy tiến trình con không bật cửa sổ console trên Windows
  settings.rs   lưu và đọc cấu hình người dùng (settings.json)
  selftest.rs   logic tự kiểm tra phần lõi, dùng cho công cụ dòng lệnh
  history.rs    danh sách file đã tải xong (history.json)
  tools.rs      trạng thái và cài đặt yt-dlp/ffmpeg/JS runtime dùng chung GUI/CLI
  urls.rs       phân tích URL dán/nhập file, nhận diện playlist và phạm vi chọn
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

- Thư mục portable là mã được tin cậy: app chạy yt-dlp/ffmpeg trong `tools\` và đường dẫn công cụ riêng
  trong Cài đặt khi lấy thông tin/tải. Chỉ mở hoặc chép thư mục từ nguồn tin cậy; đường dẫn công cụ riêng
  được kiểm tra thủ công bằng nút **Kiểm tra đường dẫn** trong Cài đặt.

Công cụ này dành cho mục đích cá nhân. Vui lòng tôn trọng bản quyền và điều khoản dịch vụ của các nền tảng mà
bạn tải nội dung. Tác giả không chịu trách nhiệm đối với việc sử dụng sai mục đích.