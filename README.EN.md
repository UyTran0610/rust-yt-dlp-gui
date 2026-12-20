<h1 align="center">
  <img src="assets/icon.ico" width="26" height="26" alt="Rust yt-dlp GUI icon">
  Rust yt-dlp GUI
</h1>

<p align="center">
  <img src="https://img.shields.io/badge/rust-1.95%2B-orange" alt="Rust">
  <img src="https://img.shields.io/badge/license-MIT-green" alt="License">
</p>

<p align="center"><a href="README.md">Tiếng Việt</a> · <b>English</b></p>

<p align="center">
A desktop app for downloading video and audio from over 1,000 websites: YouTube, TikTok, Instagram, X/Twitter, Reddit, Facebook, Vimeo, Twitch and many more (every site yt-dlp supports).
</p>

<p align="center">
  <strong>No installation.</strong> Unzip and run, no administrator rights needed.<br>
  <strong>Easy to use.</strong> Paste a link, pick a quality, click download.
</p>

![Settings panel](assets/screenshot-settings.png)

![Video card after fetching info](assets/screenshot-ui.png)

> **Note:** the app's interface is in **Vietnamese**. In this document, buttons and menus are written in English
> followed by the original Vietnamese label in italics, e.g. **Get info** (*Lấy thông tin*), so you can find them on screen.

## Table of contents

- [Requirements](#requirements)
- [Installation](#installation)
- [How to use](#how-to-use)
- [Features](#features)
- [Advanced options](#advanced-options)
- [Bundled tools and how to update them](#bundled-tools-and-how-to-update-them)
- [Where your data is stored](#where-your-data-is-stored)
- [Usage notes](#usage-notes)
- [License](#license)
- [For developers](#for-developers)

## Requirements

- A computer running Windows 10 or 11, 64-bit.
- An Internet connection.
- You do not need to install yt-dlp, ffmpeg, Deno or Python beforehand. yt-dlp and ffmpeg are downloaded on first
  launch, and Deno is downloaded with a button in Settings (see [Bundled tools](#bundled-tools-and-how-to-update-them)).

The official release is Windows-only for now. The source code has partial support for macOS and Linux, but on those
systems you have to install ffmpeg yourself.

## Installation

1. Go to `Releases` and download `RustYtDlpGui-0.7.6-win64.zip`.
2. Unzip it to any folder.
3. Run `rust-yt-dlp-gui.exe`.

On first launch the app downloads yt-dlp and ffmpeg if they are missing. ffmpeg alone is about 114 MB.

The zip contains:

| File | Purpose |
| --- | --- |
| `rust-yt-dlp-gui.exe` | The main app |
| `ytdlp-check.exe` | Command-line check tool (regular users do not need it) |
| `README.md`, `LICENSE` | Guide and license |

## How to use

1. **Paste links** into the input box. If you have several, put one link per line.
2. **Choose the file type:** **MP4** (video) or **MP3** (audio only). The second button is renamed after the audio
   format you pick in **Settings** (*Cài đặt*).
3. **Get info.** The app does this automatically when you paste links. You can also click **Get info**
   (*Lấy thông tin*).
4. **Choose a quality** if you want, then click the download button on a video, or the **Download … selected**
   (*Tải … đã chọn*) button at the bottom of the list to download several videos at once.
5. **Open the file.** When a download finishes, click **Open folder** (*Mở thư mục*) to see the file, or
   **Save as...** (*Lưu thành...*) to save a copy elsewhere.

Videos are saved to your Downloads folder (or to the Desktop if there is none). You can change the save folder in
**Settings**.

To remove a video from the list, click the X button at its top-right corner. **Clear list** (*Xoá danh sách*) removes
every video that is not currently downloading.

### Working with the link box

- Use the **Paste link** (*Dán link*), **Clear all** (*Xoá hết*) and **Import .txt file** (*Nhập file .txt*) buttons,
  or right-click to paste, copy, cut, select all and clear.
- Shortcuts: `Ctrl+V` (paste), `Ctrl+C` (copy), `Ctrl+X` (cut), `Ctrl+A` (select all).
- `Ctrl+Enter` fetches info manually.

### Search for videos inside the app

No link? Type `ytsearch5:song name` to get 5 YouTube search results. Put each search on its own line, and every line
must start with `ytsearch`.

## Features

### Video and audio

- **MP4 video** with picture and sound already merged.
- **Audio** in MP3, M4A, Opus, FLAC, WAV, or the original format kept as-is (no conversion).
- **MP3 quality:** best, 320, 192 or 128 kbps.
- **Video resolution:** 2160p, 1440p, 1080p, 720p... Each level shows an estimated file size. Videos at 50 frames per
  second or higher also show the frame rate, e.g. `1080p60`.
- **Two codec modes:**
  - *Highest quality* (*Chất lượng cao nhất*): the best picture, but it may use AV1 or VP9, which some devices
    cannot play.
  - *Compatibility first (H.264)* (*Ưu tiên tương thích (H.264)*): prefers H.264 and AAC so files play on iPhone,
    smart TVs, Premiere and so on. In return, YouTube usually only offers H.264 up to 1080p.

### Downloading many videos at once

- Paste many links at once; duplicate links are removed automatically.
- Load a list of links from a `.txt` file with the **Import .txt file** button.
- Supports **playlists, YouTube channels, albums and profile pages**: the app lists the videos inside. You can pick
  individual videos, select all, or select a range (e.g. `2-5` means video 2 to video 5). Each batch fetches at most
  500 videos.
- There are three ways to handle links (choose in **Settings > Playlist & livestream**):
  - *Auto by link* (*Tự động theo link*): a single-video link fetches only that video, while a channel or playlist
    link fetches everything. For a video link that sits inside a playlist, the video card gets an extra
    **Get whole playlist** (*Lấy cả playlist*) button.
  - *Download whole playlist/channel* (*Tải cả playlist/kênh*): always fetches the full list.
  - *Single video only* (*Chỉ một video*): fetches only one video.
- Up to 3 videos download at the same time. The rest wait in a queue and can still be cancelled.

### Tracking downloads

- See progress, speed and time remaining.
- Cancel, retry or re-download each video.
- Review finished files in the **Downloaded** (*Đã tải*) panel.

## Advanced options

These options are in **Settings**. You do not need to change anything for ordinary downloads.

### Login and connection

| Option | When to use |
| --- | --- |
| Cookies from browser | When a site requires login. Supports Firefox, Chrome, Edge, Chromium, Brave, Opera, Vivaldi. |
| `cookies.txt` file | When the app cannot read Chrome or Edge cookies (newer versions may lock them). |
| Proxy | When you need to go through an intermediate server, e.g. `socks5://127.0.0.1:1080`. |
| Speed limit | When you do not want downloads to use all your bandwidth, e.g. `2M`. |
| Concurrent fragments (per video) (*Số mảnh tải cùng lúc (mỗi video)*) | Speeds up videos that are split into many fragments. |

### Subtitles and file info

- **Subtitles:** embed them in the video or save them as separate files; YouTube auto-generated subtitles are
  supported too. The default languages are Vietnamese and English (`vi,en.*`). Separate files keep the site's
  original format; to get `.srt` files, enter `srt` in the format conversion box (needs ffmpeg).
- **Song and video info:** writes the title, artist, album and so on, plus cover art, into the file, and keeps the
  chapter list.

### Cutting and splitting videos

- **SponsorBlock** (YouTube only, needs ffmpeg): cuts out or marks sponsored segments. To also handle intros and
  outros, enter `sponsor,intro,outro` in the segment-type box.
- **Download a section:** enter a time range, e.g. `*01:20-03:45` to download from 1 minute 20 seconds to 3 minutes
  45 seconds (needs ffmpeg). This value applies to every video downloaded afterwards, so remember to clear it when
  you are done.
- **Split by chapters:** splits a long video into several files, one per chapter (needs ffmpeg).

### Large playlists and livestreams

- **Skip previously downloaded videos** (*Bỏ qua video đã tải trước đây*): does not re-download old videos when you
  download the same playlist or channel again.
- **Video filter:** useful for large playlists.
- **Livestreams:** download from the start of the broadcast (only some sites support this), or wait until the
  broadcast begins (the app retries automatically every 10 to 60 seconds).

### File naming

The default file name consists of the (shortened) title and the video ID, so names are not too long and do not
collide.

You can set your own template using yt-dlp's syntax:

| Template | Result |
| --- | --- |
| `%(title).100B [%(id)s].%(ext)s` | Default: title (up to 100 bytes) plus video ID |
| `%(uploader)s - %(title)s.%(ext)s` | Uploader name, then title |
| `%(uploader)s/%(title)s.%(ext)s` | A separate folder per uploader |

Templates with subfolders keep their folder structure when saved.

### Appearance

Choose a light theme, a dark theme, or follow the system setting. You can also change the text and button size
(90–150%) or reduce motion effects.

## Bundled tools and how to update them

The app uses a few free tools to do its work:

| Tool | Purpose | How you get it |
| --- | --- | --- |
| yt-dlp | Downloads videos from websites | Downloaded automatically if missing |
| ffmpeg | Merges picture and sound, converts audio formats, embeds subtitles and cover art | Downloaded automatically on first launch (Windows) |
| Deno (or Node.js, QuickJS, Bun) | Required to download from YouTube | Click **Download Deno** (*Tải Deno*) in Settings if missing |

> **Downloads failing?** Update yt-dlp first. Websites change often, and many errors are only fixed by updating.

### Updating yt-dlp

1. Go to **Settings > Tools & updates** (*Cài đặt > Công cụ & cập nhật*).
2. Click **Check for updates** (*Kiểm tra cập nhật*).
3. If a new version is available, click **Update to …** (*Cập nhật lên …*).

On startup the app also checks by itself (at most once a day); if a new version exists it downloads it from GitHub,
shows the progress and replaces the old one. Automatic updates only apply to the yt-dlp copy the app downloaded.

There are two update channels to choose from in Settings:

- **Stable** (*Ổn định*): official releases, roughly once a month. Suitable for most users.
- **Nightly** (*Thử nghiệm*): builds made every night, with faster fixes. Use it when YouTube has just changed and
  the stable version is broken.

### Setup for YouTube (JavaScript runtime)

YouTube requires a helper program, called a JavaScript runtime, for yt-dlp to read videos. Without it, some videos
lose their high-quality options or report errors.

If your computer does not have one, just open **Settings** and click **Download Deno** (*Tải Deno*). The app does the
rest.

### Updating ffmpeg

In **Settings**, under **ffmpeg**:

- When it is missing, click **Download ffmpeg** (*Tải ffmpeg*). If the previous download failed, the button changes
  to **Retry download** (*Thử tải lại*).
- When it is installed, click **Check for updates**. If a new version exists, an **Update to …** button appears.

If ffmpeg is missing, downloads that need it (video downloads, audio conversion, embedding subtitles, cover art or
file info, cutting sections...) wait in the queue. On Windows, click **Install ffmpeg now** (*Cài ffmpeg ngay*) in
the notice; once it is installed, the app resumes the downloads by itself.

### Using tools already on your computer

If you want to use a yt-dlp or ffmpeg you already installed, enter the path in **Custom yt-dlp path**
(*Đường dẫn yt-dlp riêng*; a `pip` install works too) or **Custom ffmpeg path** (*Đường dẫn ffmpeg riêng*) in
**Settings**. Once a custom path is set, the app no longer downloads or updates that tool. For safety, the app does
not run files at custom paths on startup: after each launch, click **Verify path** (*Kiểm tra đường dẫn*) before
downloading.

## Where your data is stored

The app is **portable**: its data sits next to the `.exe` file. You can copy the whole folder to another computer
and use it right away.

| Name | Contents |
| --- | --- |
| `tools\` | yt-dlp, ffmpeg and Deno downloaded by the app |
| `tmp\` | Partial downloads, deleted automatically after the move to the save folder. Files that failed to move are kept in `tmp\recovered\` |
| `download-archive.txt` | List of downloaded videos (when "Skip previously downloaded videos" is on) |
| `settings.json` | Your options |
| `history.json` | List of downloaded files, shown in the **Downloaded** panel |

If the app's folder is not writable (for example inside `Program Files`), data is stored in
`%APPDATA%\rust-yt-dlp-gui` instead. You can see the path in use under **Settings > Technical info**
(*Cài đặt > Thông tin kỹ thuật*). If a `settings.json` already exists in `%APPDATA%`, the app copies it to the
portable folder on first run.

## Usage notes

- **Safety:** the app runs programs found in the `tools\` folder and at the custom paths you set in Settings.
  Therefore only open or copy the app folder from sources you trust.
- **Copyright:** this tool is intended for personal use. Please respect the copyright and terms of service of the
  platforms you download from. The author is not responsible for misuse.

## License

The source code is released under the [MIT](LICENSE) license.

| Component | License | Notes |
| --- | --- | --- |
| Inter (font) | SIL Open Font License 1.1 | Embedded in the app |
| DejaVu Sans (font) | DejaVu license (Bitstream Vera family) | Embedded in the app |
| yt-dlp | Unlicense (source code); prebuilt executable: GPLv3+ | Downloaded at runtime |
| ffmpeg (gyan.dev, BtbN fallback) | GPLv3 (gyan.dev), LGPL (BtbN) | Downloaded at runtime, invoked as a separate program, not embedded in the app |
| Deno | MIT | Downloaded when you click **Download Deno** |

---

## For developers

This section is for people who want to explore, modify or package the app themselves.

### Overview

A native desktop app written in Rust and [egui](https://github.com/emilk/egui), using
[yt-dlp](https://github.com/yt-dlp/yt-dlp) to download content. The project was ported from
[ReClip](https://github.com/averygan/reclip) (Python/Flask) to Rust.

User-facing text, code comments and docs in this repository are written in **Vietnamese**; this English README is a
translation of `README.md`. For project conventions, see `AGENTS.md`.

### Build from source

Requires Rust 1.95 or later (required by egui/eframe 0.37).

```bash
git clone <repo>
cd rust-yt-dlp-gui
cargo build --release          # produces target\release\rust-yt-dlp-gui.exe
pwsh -File build-release.ps1   # produces dist\RustYtDlpGui-0.7.6-win64.zip
```

### Building an NSIS installer (optional)

Install [NSIS](https://nsis.sourceforge.io/) first:

```bash
winget install --id NSIS.NSIS -e
pwsh -File build-installer.ps1     # produces dist\RustYtDlpGui-0.7.6-setup.exe
```

The installer installs per user into `%LOCALAPPDATA%\Programs\RustYtDlpGui`, creates Desktop and Start Menu
shortcuts, and can be uninstalled from *Settings > Apps*.

### Checking the core

```bash
ytdlp-check.exe                              # check yt-dlp and ffmpeg
ytdlp-check.exe <url>                        # read the metadata of one video
ytdlp-check.exe <url> --download             # trial download
ytdlp-check.exe <url> --download --template "%(uploader)s/%(title)s.%(ext)s"
ytdlp-check.exe --install-ffmpeg             # download ffmpeg (Windows)
```

### How the app finds and downloads tools

- **yt-dlp and ffmpeg** are looked up in this order: the path set in Settings, the `tools\` folder inside the data
  folder, the data folder itself (next to the `.exe` for the portable build), then the `PATH` environment variable.
  If not found and no custom path is set, the app downloads them into `tools\` (ffmpeg: Windows only).
- **yt-dlp** is downloaded and updated from GitHub Releases into `tools\`, on the stable (`yt-dlp/yt-dlp`) or nightly
  (`yt-dlp/yt-dlp-nightly-builds`) channel. Downloaded files are checked against SHA-256.
- **Playlists and channels** are detected by asking yt-dlp directly, so detection is not limited to URLs containing
  `list=`.
- **ffmpeg** is the Windows "essentials" build from gyan.dev; if that source fails, the LGPL build from BtbN on
  GitHub is used. The app verifies SHA-256, then extracts `ffmpeg.exe` into `tools\`.
- **JavaScript runtime** is mandatory for YouTube since yt-dlp **2025.11.12**, to decipher video signatures. The app
  probes in yt-dlp's priority order: Deno, Node.js, QuickJS, Bun (in `tools\`, next to the `.exe`, then `PATH`) and
  passes `--js-runtimes` automatically. The flag is only passed for yt-dlp 2025.11.12 or newer, so older versions
  keep working as before. The **Download Deno** button fetches the latest release from GitHub Releases and extracts
  `deno.exe` into `tools\`.

### Matching yt-dlp arguments

| App option | yt-dlp argument |
| --- | --- |
| Concurrent fragments (per video) | `-N` |
| Skip previously downloaded videos | `--download-archive` |
| Download livestream from the start | `--live-from-start` |
| Wait if a livestream/premiere has not started | `--wait-for-video` |
| Video filter | `--match-filters` |

### Source layout

```
src/
  lib.rs        exports all crate modules; UI-free core modules (download, info, selftest...) are shared by the
                GUI app and the CLI; app and clipboard depend on egui, window on eframe
  main.rs       GUI entry point (egui and a tokio runtime)
  bin/
    ytdlp-check.rs   command-line tool: check yt-dlp/ffmpeg, read metadata, trial download
  app.rs        UI shell (egui): URL input, progress, window, event wiring
  app/
    cards.rs          draws the video card list and the progress area
    history_panel.rs  the "Đã tải" (Downloaded) panel
    settings_ui.rs    the Settings panel and tool sections
  download.rs   JobManager: builds yt-dlp arguments, reads progress, queue, cancel, moves the output file
  info.rs       fetches metadata (title, thumbnail, quality list), detects playlists/channels, translates error messages
  ytdlp.rs      finds, downloads and updates the yt-dlp binary from GitHub Releases (stable/nightly channels)
  ffmpeg.rs     detects, downloads and updates ffmpeg
  jsruntime.rs  detects the JavaScript runtime (Deno/Node/QuickJS/Bun) and installs Deno for yt-dlp
  clipboard.rs  clipboard access (arboard) and selection/cursor helpers for the input box (depends on egui)
  window.rs     native window centering and light/dark title-bar sync (Windows; depends on eframe)
  paths.rs      data folders, safe file names, opening the file manager
  proc.rs       runs child processes without opening a console window on Windows
  settings.rs   saves and loads user settings (settings.json)
  selftest.rs   headless self-test logic for the core, used by the command-line tool
  history.rs    list of finished downloads (history.json), shown in the left panel
  tools.rs      UI-free status, install and update logic for yt-dlp/ffmpeg/JS runtime, shared by GUI and CLI
  thumb.rs      thumbnail download and cache (external URLs; blocks private/local addresses); partly depends on egui
  urls.rs       parses pasted/imported URLs, detects playlists and range selection
assets/
  fonts/        Inter (Regular, Bold) and DejaVu Sans (Regular, Bold, Mono), embedded
                to render Vietnamese diacritics and symbols correctly
  icon.ico      app icon (generated by assets/make-icon.ps1)
installer/      NSIS scripts for the Windows installer (optional)
```

The code has branches for macOS and Linux (binary file names, opening the file manager), but the official build and
the **Download ffmpeg** button currently support Windows only.

### Android version

Not released yet. The current architecture separates the core (`info`, `download`, `ytdlp`) from the UI layer, so an
Android version can reuse the core and replace only the UI. Note that yt-dlp is a Python program, so Android needs a
compatible yt-dlp binary (Termux/proot or a dedicated package). This will be handled at a later stage.

### Distribution notes

The Rust libraries used are under open licenses (MIT, Apache-2.0 and equivalents). If you ship ffmpeg inside your
installation package, include ffmpeg's GPL license and source information.
