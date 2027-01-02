<h1 align="center">
  <img src="assets/icon.ico" width="26" height="26" alt="Icon Rust yt-dlp GUI">
  Rust yt-dlp GUI
</h1>

<p align="center">
  <img src="https://img.shields.io/badge/rust-1.95%2B-orange" alt="Rust">
  <img src="https://img.shields.io/badge/license-MIT-green" alt="License">
</p>

<p align="center"><a href="README.md">English</a> · <b>Tiếng Việt</b></p>

<p align="center">
Ứng dụng trên máy tính giúp bạn tải video và âm thanh từ hơn 1000 trang web: YouTube, TikTok, Instagram, X/Twitter, Reddit, Facebook, Vimeo, Twitch và nhiều trang khác (mọi trang mà yt-dlp hỗ trợ).
</p>

<p align="center">
  <strong>Không cần cài đặt.</strong> Giải nén là dùng được, không cần quyền quản trị.<br>
  <strong>Dễ dùng.</strong> Dán link, chọn chất lượng, bấm tải.
</p>

![Phần Cài đặt](assets/screenshot-settings.png)

![Thẻ video sau khi lấy thông tin](assets/screenshot-ui.png)

## Mục lục

- [Yêu cầu](#yêu-cầu)
- [Cài đặt](#cài-đặt)
- [Cách sử dụng](#cách-sử-dụng)
- [Tính năng](#tính-năng)
- [Tuỳ chọn nâng cao](#tuỳ-chọn-nâng-cao)
- [Các công cụ đi kèm và cách cập nhật](#các-công-cụ-đi-kèm-và-cách-cập-nhật)
- [Dữ liệu được lưu ở đâu](#dữ-liệu-được-lưu-ở-đâu)
- [Lưu ý sử dụng](#lưu-ý-sử-dụng)
- [Giấy phép](#giấy-phép)
- [Dành cho nhà phát triển](#dành-cho-nhà-phát-triển)

## Yêu cầu

- Máy tính chạy Windows 10 hoặc 11, 64-bit.
- Có kết nối Internet.
- Không cần cài sẵn yt-dlp, ffmpeg, Deno hay Python. yt-dlp và ffmpeg tự tải ở lần mở đầu, Deno tải bằng một nút
  trong Cài đặt (xem phần [Các công cụ đi kèm](#các-công-cụ-đi-kèm-và-cách-cập-nhật)).

Bản chính thức hiện chỉ dành cho Windows. Mã nguồn có hỗ trợ một phần cho macOS và Linux, nhưng trên các hệ điều
hành này bạn phải tự cài ffmpeg.

## Cài đặt

1. Vào phần `Releases` và tải file `RustYtDlpGui-1.1.0-win64.zip`.
2. Giải nén vào một thư mục bất kỳ.
3. Chạy `rust-yt-dlp-gui.exe`.

Ở lần mở đầu tiên, ứng dụng sẽ tự tải yt-dlp và ffmpeg nếu máy chưa có. Riêng ffmpeg nặng khoảng 114 MB.

Trong gói zip có:

| File | Công dụng |
| --- | --- |
| `rust-yt-dlp-gui.exe` | Ứng dụng chính |
| `ytdlp-check.exe` | Công cụ kiểm tra chạy bằng dòng lệnh (người dùng thông thường không cần dùng) |
| `README.md`, `README.VI.md`, `LICENSE` | Hướng dẫn (tiếng Anh, tiếng Việt) và giấy phép |

## Cách sử dụng

1. **Dán link** vào ô nhập. Nếu có nhiều link, mỗi link một dòng (hoặc cách nhau bằng dấu cách / dấu phẩy).
2. **Chọn loại file:** **MP4** (video) hoặc **MP3** (chỉ âm thanh). Nút thứ hai đổi tên theo định dạng âm thanh chọn
   trong **Cài đặt**. Bạn cũng có thể đổi định dạng container video (MP4, MKV hoặc WebM) trong **Cài đặt** (nhãn nút
   chính hiện vẫn hiển thị **MP4**).
3. **Lấy thông tin.** Khi bạn dán link, ứng dụng tự làm bước này. Bạn cũng có thể bấm nút **Lấy thông tin**.
4. **Chọn chất lượng** nếu muốn, rồi bấm nút tải trên từng video, hoặc nút **Tải … đã chọn** ở cuối danh sách để
   tải nhiều video một lượt.
5. **Mở file.** Khi tải xong, bấm **Mở thư mục** để xem file, hoặc **Lưu thành...** để lưu bản sao sang nơi khác.

Video được lưu vào thư mục Downloads (nếu không có thì lưu ra Desktop, hoặc thư mục dữ liệu của ứng dụng nếu không có
cả hai). Bạn có thể đổi thư mục lưu trong **Cài đặt**.

Muốn bỏ một video khỏi danh sách, bấm nút X ở góc phải của video đó. Nút **Xoá danh sách** dọn tất cả video
không ở trạng thái chờ, đang tải hay đang xử lý.

### Thao tác với ô nhập link

- Dùng các nút **Dán link**, **Nhập file .txt** và **Xoá hết**, hoặc bấm chuột phải để dán, chép, cắt, chọn tất cả
  và xoá hết.
- Phím tắt: `Ctrl+V` (dán), `Ctrl+C` (chép), `Ctrl+X` (cắt), `Ctrl+A` (chọn tất cả).
- `Ctrl+Enter` để lấy thông tin thủ công.

### Tìm video ngay trong ứng dụng

Không có link? Gõ theo dạng `ytsearch5:tên bài hát` để lấy 5 kết quả tìm kiếm từ YouTube. Mỗi lượt tìm viết trên
một dòng riêng. Các tiền tố tìm kiếm được hỗ trợ gồm `ytsearch`, `ytmsearch`, `scsearch`, `bbsearch`, `itunes`,
`book` và `generic`, theo sau là `:` hoặc chữ số (ví dụ `ytsearch5:…`, `scsearch:…`).

## Tính năng

### Video và âm thanh

- **Video (MP4, MKV hoặc WebM)** đã ghép sẵn hình và tiếng. Lựa chọn container chỉ áp dụng khi app phải ghép luồng
  video và âm thanh rời nhau; định dạng đã có sẵn cả hình và tiếng thì giữ nguyên đuôi gốc. (Nút gạt chính và nút tải
  trên thẻ hiện vẫn hiển thị `MP4`.)
- **Âm thanh** ở các định dạng MP3, M4A, Opus, FLAC, WAV, hoặc giữ nguyên bản gốc (không chuyển đổi).
- **Chất lượng MP3:** tốt nhất, 320, 192 hoặc 128 kbps.
- **Độ phân giải video:** 2160p, 1440p, 1080p, 720p... Mỗi mức có kèm dung lượng ước tính (hoặc `—` nếu không tính
  được). Video từ 50 khung hình trên giây trở lên được ghi thêm số khung hình, ví dụ `1080p60`.
- **Hai chế độ định dạng nén (codec):**
  - *Chất lượng cao nhất:* hình ảnh tốt nhất, nhưng có thể dùng AV1 hoặc VP9 mà một số thiết bị không mở được.
  - *Ưu tiên tương thích (H.264):* ưu tiên H.264 và AAC để mở được trên iPhone, Smart TV, Premiere… Đổi lại,
    YouTube thường chỉ có H.264 tới 1080p.

### Tải nhiều video cùng lúc

- Dán nhiều link một lần, link trùng tự được loại bỏ.
- Nạp danh sách link từ file `.txt` (tối đa 2 MB; hỗ trợ UTF-8 và UTF-16 có BOM) bằng nút **Nhập file .txt**.
- Hỗ trợ **playlist, kênh YouTube, album, trang cá nhân**: ứng dụng tự liệt kê các video bên trong. Bạn có thể
  chọn từng video, chọn tất cả hoặc chọn theo khoảng (ví dụ `2-5` là từ video thứ 2 đến thứ 5). Mỗi đợt lấy mặc định
  **500 video** (tuỳ chỉnh từ **1 đến 2.000** trong **Cài đặt > Playlist & livestream**). Một đợt lấy thông tin nhận
  tối đa 1.000 link mới và danh sách giữ tối đa 2.000 thẻ (thẻ đã lưu được dọn trước, sau đó là thẻ rảnh cũ nhất).
- Có ba cách xử lý link (chọn trong **Cài đặt > Playlist & livestream**):
  - *Tự động theo link:* link của một video thì chỉ lấy video đó, link kênh hoặc playlist thì lấy toàn bộ. Với link
    video nằm trong playlist, thẻ video có thêm nút **Lấy cả playlist**.
  - *Tải cả playlist/kênh:* luôn lấy toàn bộ danh sách.
  - *Chỉ một video:* chỉ lấy một video.
- Tải cùng lúc tối đa 3 video. Các video còn lại xếp hàng chờ và vẫn huỷ được.

### Theo dõi quá trình tải

- Xem tiến trình, tốc độ và thời gian còn lại.
- Huỷ, thử lại hoặc tải lại từng video.
- Xem lại các file đã tải trong bảng **Đã tải**.

## Tuỳ chọn nâng cao

Các tuỳ chọn sau nằm trong **Cài đặt**. Bạn không cần thay đổi gì nếu chỉ tải video thông thường.

### Đăng nhập và kết nối

| Tuỳ chọn | Khi nào dùng |
| --- | --- |
| Cookie từ trình duyệt | Khi trang web yêu cầu đăng nhập. Hỗ trợ Firefox, Chrome, Edge, Chromium, Brave, Opera, Vivaldi. |
| File `cookies.txt` | Khi ứng dụng không đọc được cookie của Chrome hoặc Edge (các bản mới có thể khoá cookie). |
| Proxy | Khi cần đi qua máy chủ trung gian, ví dụ `socks5://127.0.0.1:1080`. |
| Giới hạn tốc độ | Khi không muốn việc tải chiếm hết đường truyền, ví dụ `2M`. |
| Tham số yt-dlp bổ sung | Cờ bổ sung dùng chung cho cả dò thông tin lẫn tải, ví dụ `--impersonate chrome --format-sort "res,fps"`. Các cờ app đã quản lý hoặc chặn (gồm `-o`/`--output`, `--paths`, `--exec`, `--batch-file`, `--print`, `--print-to-file`, `--progress-template`, `--config-locations`, `--netrc-cmd`, `--ffmpeg-location`, `--js-runtimes`/`--no-js-runtimes`, `--downloader`/`--external-downloader` cùng cờ `-args` đi kèm, `--plugin-dirs`/`--no-plugin-dirs`, `--download-archive`/`--no-download-archive`, `--exec-before-download`, `--use-postprocessor`, `--alias`, `--enable-file-urls`, `--postprocessor-args`, `--load-info-json`, `--yes-playlist`, `--flat-playlist`/`--no-flat-playlist`, `--update`/`-U`, `-P`/`-a`/`-O`, `-s`/`--simulate`/`--skip-download`/`--no-download`, `--` đứng một mình, và dạng viết tắt không mơ hồ) sẽ bị bỏ qua. |
| Số mảnh tải cùng lúc (mỗi video) | Tăng tốc với những video được chia thành nhiều mảnh. |

### Phụ đề và thông tin file

- **Phụ đề:** nhúng vào video hoặc lưu thành file riêng; lấy được cả phụ đề tự động của YouTube. Ngôn ngữ mặc định
  là tiếng Việt và tiếng Anh (`vi,en.*`). File riêng giữ định dạng gốc của trang; muốn có file `.srt`, điền `srt` vào
  ô chuyển định dạng (cần ffmpeg).
- **Thông tin bài hát, video:** ghi tên bài, ca sĩ, album… và ảnh bìa vào file, giữ danh sách chương (chapter).

### Cắt và chia video

- **SponsorBlock** (chỉ cho YouTube, cần ffmpeg): cắt bỏ hoặc đánh dấu đoạn quảng cáo tài trợ. Muốn xử lý cả đoạn
  mở đầu, đoạn kết thì điền `sponsor,intro,outro` vào ô loại đoạn.
- **Tải một đoạn:** nhập khoảng thời gian, ví dụ `*01:20-03:45` để tải từ 1 phút 20 giây đến 3 phút 45 giây (cần ffmpeg).
  Giá trị này áp dụng cho mọi video tải sau đó, nên nhớ xoá khi xong.
- **Tách theo chương:** chia video dài thành nhiều file, mỗi chương một file (cần ffmpeg).

### Playlist lớn và livestream

- **Số video lấy mỗi đợt thông tin:** mặc định 500, chỉnh được từ 1 đến 2.000.
- **Bỏ qua video đã tải trước đây:** không tải lại video cũ khi bạn tải lại cùng một playlist hoặc kênh.
- **Bộ lọc video:** hữu ích khi tải playlist lớn.
- **Livestream:** tải từ đầu buổi phát (chỉ một số trang hỗ trợ), hoặc chờ đến khi buổi phát bắt đầu (ứng dụng tự thử lại sau mỗi
  10 đến 60 giây).

### Đặt tên file

Tên file mặc định gồm tiêu đề (được cắt ngắn) và mã số của video, để tên không quá dài và không bị trùng.

Bạn có thể tự đặt mẫu tên theo cú pháp của yt-dlp:

| Mẫu | Kết quả |
| --- | --- |
| `%(title).100B [%(id)s].%(ext)s` | Mặc định: tiêu đề (tối đa 100 byte) kèm mã video |
| `%(uploader)s - %(title)s.%(ext)s` | Tên người đăng, rồi đến tiêu đề |
| `%(uploader)s/%(title)s.%(ext)s` | Mỗi người đăng một thư mục riêng |

Mẫu có thư mục con được giữ nguyên cấu trúc thư mục khi lưu.

### Giao diện

Chọn giao diện sáng, tối hoặc theo cài đặt của hệ thống. Bạn cũng có thể đổi cỡ chữ và nút (90–150%) hoặc giảm
hiệu ứng chuyển động.

Ứng dụng có hai ngôn ngữ giao diện: **tiếng Việt** và **tiếng Anh**. Bấm nút chuyển ngôn ngữ (hiển thị `EN` hoặc
`VI`) để đổi qua lại.

## Các công cụ đi kèm và cách cập nhật

Ứng dụng dùng một số công cụ miễn phí để làm việc:

| Công cụ | Để làm gì | Cách có |
| --- | --- | --- |
| yt-dlp | Tải video từ các trang web | Tự tải nếu máy chưa có |
| ffmpeg | Ghép hình và tiếng, đổi định dạng âm thanh, nhúng phụ đề và ảnh bìa | Tự tải ở lần mở đầu trên Windows |
| Deno (hoặc Node.js, QuickJS, Bun) | Cần thiết để tải từ YouTube | Bấm **Tải Deno** trong Cài đặt nếu máy chưa có |

> **Gặp lỗi không tải được?** Hãy cập nhật yt-dlp trước tiên. Các trang web thay đổi thường xuyên và nhiều lỗi
> chỉ được khắc phục khi cập nhật.

### Cập nhật yt-dlp

1. Vào **Cài đặt > Công cụ & cập nhật**.
2. Bấm **Kiểm tra** (rê chuột lên nút sẽ hiện "Kiểm tra cập nhật").
3. Nếu có bản mới, bấm **Cập nhật** (rê chuột hiện "Cập nhật lên …").

Khi khởi động, ứng dụng cũng tự kiểm tra (tối đa một lần mỗi ngày); nếu có bản mới thì tải từ GitHub, hiển thị tiến
trình và thay thế bản cũ. Việc tự cập nhật chỉ áp dụng cho bản yt-dlp do ứng dụng tải về.

Có hai kênh cập nhật để chọn trong Cài đặt, ở mục **Nâng cao**:

- **Ổn định:** bản chính thức, khoảng một tháng ra một lần. Phù hợp với đa số người dùng.
- **Thử nghiệm** (nightly): bản mới dựng hằng đêm, sửa lỗi nhanh hơn. Nên dùng khi YouTube vừa thay đổi và bản ổn định bị lỗi.

### Cài đặt cho YouTube (JavaScript runtime)

YouTube yêu cầu một chương trình phụ trợ, gọi là JavaScript runtime, thì yt-dlp mới đọc được video. Nếu thiếu,
một số video sẽ mất các mức chất lượng cao hoặc báo lỗi.

Nếu máy bạn chưa có, chỉ cần vào **Cài đặt** và bấm **Tải Deno**. Ứng dụng sẽ tự làm phần còn lại.

### Cập nhật ffmpeg

Trong **Cài đặt**, mục **ffmpeg**:

- Khi chưa có, bấm **Tải ffmpeg**. Nếu lần tải trước lỗi, nút đổi thành **Thử tải lại**.
- Khi đã cài, bấm **Kiểm tra**. Nếu có bản mới, nút **Cập nhật** sẽ hiện ra.

Nếu thiếu ffmpeg, lượt tải cần đến nó (tải video, đổi định dạng âm thanh, nhúng phụ đề, ảnh bìa, thông tin file,
cắt đoạn…) sẽ xếp hàng chờ. Trên Windows, bấm **Cài ffmpeg ngay** trên thông báo, cài xong ứng dụng tự tải tiếp.

### Dùng công cụ có sẵn trên máy

Nếu muốn dùng yt-dlp hoặc ffmpeg đã cài sẵn, điền đường dẫn vào ô **Đường dẫn yt-dlp riêng** (dùng được cả bản cài
bằng `pip`) hoặc **Đường dẫn ffmpeg riêng** — cả hai ô đều trong **Cài đặt**, ở mục **Nâng cao**. Khi đã đặt đường dẫn riêng, ứng dụng không tự tải
hay cập nhật công cụ đó (và trong GUI cũng không lùi về `tools\` hay `PATH` nếu file ở đường dẫn riêng không tồn
tại). Vì lý do an toàn, ứng dụng không tự chạy file ở đường dẫn riêng khi khởi động: sau mỗi lần mở, hãy bấm
**Kiểm tra đường dẫn** trước khi tải.

## Dữ liệu được lưu ở đâu

Ứng dụng chạy theo kiểu **portable**: dữ liệu của ứng dụng nằm cạnh file `.exe`. Bạn có thể chép nguyên thư mục
sang máy khác và dùng ngay.

| Tên | Nội dung |
| --- | --- |
| `tools\` | yt-dlp, ffmpeg và Deno do ứng dụng tải về |
| `tmp\` | File đang tải dở (`resume-<hash>\`). Tự xoá sau khi chuyển sang thư mục lưu; nếu lỗi hoặc thiếu ffmpeg thì giữ lại tối đa 7 ngày để tải nối tiếp. File chuyển thất bại được giữ ở `tmp\recovered\` tối đa 30 ngày |
| `download-archive.txt` | Danh sách video đã tải (khi bật "Bỏ qua video đã tải trước đây") |
| `settings.json` | Các tuỳ chọn của bạn |
| `history.json` | Danh sách file đã tải, hiển thị trong bảng **Đã tải** |

Khi **thư mục lưu nằm ở ổ đĩa khác** với ứng dụng, file tạm/resume và file lỗi được đặt trong
`<thư mục lưu>\.yt-dlp-gui-tmp\` (và `...\recovered\`) thay vì `tmp\` để chuyển file xong chỉ là đổi tên, không phải
chép lại qua ổ khác (nếu thư mục đó không ghi được thì lùi về `tmp\`).

Nếu thư mục chứa ứng dụng không cho phép ghi (ví dụ đặt trong `Program Files`), dữ liệu sẽ được lưu ở
`%APPDATA%\rust-yt-dlp-gui`. Bạn xem đường dẫn đang dùng tại **Cài đặt > Thông tin kỹ thuật**. Nếu trước đó đã có
`settings.json` trong `%APPDATA%`, ứng dụng tự chép sang thư mục portable ở lần chạy đầu.

## Lưu ý sử dụng

- **An toàn:** ứng dụng sẽ chạy các chương trình nằm trong thư mục `tools\` và ở các đường dẫn riêng bạn đặt
  trong Cài đặt. Vì vậy, chỉ mở hoặc chép thư mục ứng dụng từ nguồn bạn tin cậy.
- **Bản quyền:** công cụ này dành cho mục đích cá nhân. Vui lòng tôn trọng bản quyền và điều khoản dịch vụ của các
  nền tảng mà bạn tải nội dung. Tác giả không chịu trách nhiệm đối với việc sử dụng sai mục đích.

## Giấy phép

Mã nguồn được phát hành theo giấy phép [MIT](LICENSE).

| Thành phần | Giấy phép | Ghi chú |
| --- | --- | --- |
| Inter (phông chữ) | SIL Open Font License 1.1 | Nhúng trong ứng dụng |
| DejaVu Sans (phông chữ) | Giấy phép DejaVu (dòng Bitstream Vera) | Nhúng trong ứng dụng |
| yt-dlp | Unlicense (mã nguồn); file chạy đóng gói sẵn: GPLv3+ | Tải về khi chạy |
| ffmpeg (gyan.dev, dự phòng BtbN) | GPLv3 (gyan.dev), LGPL (BtbN) | Tải về khi chạy, được gọi như một chương trình riêng, không nhúng vào ứng dụng |
| Deno | MIT | Tải về khi bấm **Tải Deno** |

---

## Dành cho nhà phát triển

Phần này dành cho người muốn tìm hiểu, sửa đổi hoặc tự đóng gói ứng dụng.

### Tổng quan

Đây là ứng dụng desktop native viết bằng Rust và [egui](https://github.com/emilk/egui), sử dụng
[yt-dlp](https://github.com/yt-dlp/yt-dlp) để tải nội dung. Dự án được chuyển thể từ
[ReClip](https://github.com/averygan/reclip) (Python/Flask) sang Rust.

### Build từ mã nguồn

Yêu cầu Rust 1.95 trở lên (theo yêu cầu của egui/eframe 0.37).

```bash
git clone <repo>
cd rust-yt-dlp-gui
cargo build --release          # tạo target\release\rust-yt-dlp-gui.exe
pwsh -File build-release.ps1   # tạo dist\RustYtDlpGui-1.1.0-win64.zip
```

### Đóng gói installer NSIS (tuỳ chọn)

Cần cài [NSIS](https://nsis.sourceforge.io/) trước:

```bash
winget install --id NSIS.NSIS -e
pwsh -File build-installer.ps1     # tạo dist\RustYtDlpGui-1.1.0-setup.exe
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
ytdlp-check.exe <url> --allow-custom-tools   # chạy đường dẫn yt-dlp/ffmpeg riêng trong settings.json (bắt buộc nếu đã đặt đường dẫn riêng)
```

### Cách ứng dụng tìm và tải công cụ

- **yt-dlp và ffmpeg:** khi không đặt đường dẫn riêng, ứng dụng tìm theo thứ tự thư mục `tools\` trong thư mục dữ
  liệu, chính thư mục dữ liệu (cạnh file `.exe` với bản portable), rồi biến môi trường `PATH`; nếu vẫn thiếu thì tự
  tải về `tools\` (ffmpeg: chỉ trên Windows; CLI chỉ tải ffmpeg khi có `--install-ffmpeg`). Trong GUI, khi đã đặt đường dẫn riêng thì chỉ dùng đúng đường dẫn đó và
  tắt fallback lẫn tự tải/cập nhật (kể cả khi file không tồn tại). Trong CLI (`ytdlp-check`), đường dẫn riêng không
  tồn tại vẫn lùi về `tools\`, thư mục dữ liệu, rồi `PATH`; đường dẫn riêng đã tồn tại chỉ chạy khi có `--allow-custom-tools`.
- **yt-dlp** được tải và cập nhật từ GitHub Releases vào `tools\`, theo kênh stable (`yt-dlp/yt-dlp`) hoặc nightly
  (`yt-dlp/yt-dlp-nightly-builds`). File tải về được kiểm tra SHA-256.
- **Playlist và kênh** được nhận diện bằng cách hỏi trực tiếp yt-dlp, nên không chỉ giới hạn ở URL có `list=`.
- **ffmpeg** là bản Windows "essentials" từ gyan.dev; nếu nguồn này lỗi thì dùng bản LGPL của BtbN trên GitHub. Ứng
  dụng kiểm tra SHA-256 rồi giải nén `ffmpeg.exe` vào `tools\`.
- **JavaScript runtime** là bắt buộc với YouTube từ yt-dlp **2025.11.12** để giải mã chữ ký video. Ứng dụng dò
  theo thứ tự ưu tiên của yt-dlp: Deno, Node.js, QuickJS, Bun (trong `tools\`, cạnh file `.exe`, rồi `PATH`) và
  tự truyền `--js-runtimes`. Cờ này chỉ được truyền khi yt-dlp từ 2025.11.12 trở lên, nên bản cũ hơn vẫn chạy
  bình thường. Nút **Tải Deno** tải bản mới nhất từ GitHub Releases và giải nén `deno.exe` vào `tools\`.

### Tham số yt-dlp tương ứng

| Tuỳ chọn trong ứng dụng | Tham số yt-dlp |
| --- | --- |
| Định dạng file video (container) | `--merge-output-format` |
| Số mảnh tải cùng lúc (mỗi video) | `-N` |
| Bỏ qua video đã tải trước đây | `--download-archive` |
| Tải livestream từ đầu | `--live-from-start` |
| Chờ nếu livestream/premiere chưa bắt đầu | `--wait-for-video` |
| Bộ lọc video | `--match-filters` |
| Tham số yt-dlp bổ sung | Truyền thẳng sau khi lọc các cờ bị chặn |

### Cấu trúc mã nguồn

```
src/
  lib.rs        khai báo toàn bộ module; các module lõi không phụ thuộc giao diện (download, info, selftest...)
                dùng chung cho ứng dụng GUI và công cụ dòng lệnh; app và clipboard phụ thuộc egui, thumb phụ thuộc
                một phần vào egui, window phụ thuộc eframe
  main.rs       điểm vào của ứng dụng GUI (egui và tokio runtime)
  bin/
    ytdlp-check.rs   công cụ dòng lệnh: kiểm tra yt-dlp/ffmpeg, đọc metadata, tải thử
  app.rs        khung giao diện (egui): ô nhập URL, tiến trình, cửa sổ, điều phối
  app/
    cards.rs          vẽ danh sách thẻ video và vùng tiến trình
    history_panel.rs  panel "Đã tải"
    settings_ui.rs    panel Cài đặt và các mục công cụ
  download.rs   quản lý phiên tải: dựng tham số yt-dlp, đọc tiến trình, hàng chờ, huỷ, chuyển file kết quả
  info.rs       lấy metadata (tiêu đề, thumbnail, danh sách chất lượng), dò playlist/kênh, dịch thông báo lỗi
  ytdlp.rs      tìm, tải và cập nhật binary yt-dlp từ GitHub Releases (kênh stable/nightly)
  ffmpeg.rs     phát hiện, tải và cập nhật ffmpeg
  jsruntime.rs  phát hiện JavaScript runtime (Deno/Node/QuickJS/Bun) và cài Deno cho yt-dlp
  clipboard.rs  clipboard hệ thống (arboard) và thao tác con trỏ/vùng chọn trong ô nhập (phụ thuộc egui)
  window.rs     căn giữa cửa sổ và đồng bộ màu thanh tiêu đề sáng/tối (Windows; phụ thuộc eframe)
  paths.rs      thư mục dữ liệu, tên file an toàn, mở trình quản lý file
  proc.rs       chạy tiến trình con không bật cửa sổ console trên Windows
  settings.rs   lưu và đọc cấu hình người dùng (settings.json)
  i18n.rs       ngôn ngữ giao diện (tiếng Việt/tiếng Anh): phần lớn chuỗi tĩnh tập trung ở đây (hằng VI/EN);
                nhãn enum/trạng thái nằm cạnh type trong settings.rs, download.rs, tools.rs, urls.rs,
                history.rs, info.rs — mọi chuỗi hiển thị phải có đủ cả hai ngôn ngữ (không phụ thuộc giao diện)
  selftest.rs   logic tự kiểm tra phần lõi (metadata, tải thử) không cần giao diện, dùng cho công cụ dòng lệnh
  history.rs    danh sách file đã tải xong (history.json), hiển thị ở panel bên trái
  tools.rs      trạng thái, cài đặt và cập nhật yt-dlp/ffmpeg/JS runtime, không phụ thuộc giao diện (dùng cho GUI)
  thumb.rs      tải và lưu đệm thumbnail (URL bên ngoài; chặn địa chỉ nội bộ); một phần phụ thuộc egui
  urls.rs       phân tích URL dán/nhập file, nhận diện playlist và phạm vi chọn
assets/
  fonts/        Inter (Regular, Bold) và DejaVu Sans (Regular, Bold, Mono), nhúng sẵn
                để hiển thị đúng dấu tiếng Việt và các ký hiệu
  icon.ico      icon của ứng dụng (sinh bằng assets/make-icon.ps1)
installer/      script NSIS cho bản cài Windows (tuỳ chọn)
```

Mã nguồn có nhánh xử lý cho macOS và Linux (tên file binary, mở trình quản lý file), nhưng bản dựng chính thức và
nút **Tải ffmpeg** hiện chỉ hỗ trợ Windows.

### Bản Android

Chưa phát hành. Kiến trúc hiện tại đã tách phần lõi (`info`, `download`, `ytdlp`) khỏi lớp giao diện, nên khi làm
bản Android có thể dùng lại phần lõi và chỉ thay lớp UI. Cần lưu ý yt-dlp là chương trình Python, nên trên Android
phải có binary yt-dlp tương thích (Termux/proot hoặc bản đóng gói riêng). Phần này sẽ được xử lý ở giai đoạn sau.

### Lưu ý khi phân phối

Các thư viện Rust được dùng đều theo giấy phép mở (MIT, Apache-2.0 và tương đương). Nếu phân phối kèm ffmpeg trong
gói cài đặt, hãy đính kèm giấy phép GPL và thông tin nguồn của ffmpeg.