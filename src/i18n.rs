//! Ngôn ngữ giao diện (VI/EN): mọi chuỗi hiển thị tập trung ở đây để compiler
//! bắt buộc đủ cả hai ngôn ngữ cho mỗi trường/khâu tham số.

use serde::{Deserialize, Serialize};
use std::fmt::Display;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    #[default]
    En,
    Vi,
}

impl Lang {
    pub fn toggle(self) -> Self {
        match self {
            Lang::En => Lang::Vi,
            Lang::Vi => Lang::En,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "EN",
            Lang::Vi => "VI",
        }
    }

    pub fn strings(self) -> &'static Strings {
        match self {
            Lang::En => &EN,
            Lang::Vi => &VI,
        }
    }

    // --- Chuỗi có tham số: method nhỏ theo lang ---

    pub fn cannot_run(self, path: impl Display) -> String {
        match self {
            Lang::Vi => format!("Không chạy được {path}"),
            Lang::En => format!("Couldn't run {path}"),
        }
    }

    pub fn cannot_open(self, path: impl Display) -> String {
        match self {
            Lang::Vi => format!("Không mở được {path}"),
            Lang::En => format!("Couldn't open {path}"),
        }
    }

    pub fn cannot_create(self, path: impl Display) -> String {
        match self {
            Lang::Vi => format!("Không tạo được {path}"),
            Lang::En => format!("Couldn't create {path}"),
        }
    }

    pub fn cannot_create_file(self, path: impl Display) -> String {
        match self {
            Lang::Vi => format!("Không tạo được file {path}"),
            Lang::En => format!("Couldn't create the file {path}"),
        }
    }

    pub fn cannot_install(self, path: impl Display) -> String {
        match self {
            Lang::Vi => format!("Không cài được {path}"),
            Lang::En => format!("Couldn't install {path}"),
        }
    }

    pub fn cannot_install_new(self, path: impl Display) -> String {
        match self {
            Lang::Vi => format!("Không cài được file mới: {path}"),
            Lang::En => format!("Couldn't install the new file: {path}"),
        }
    }

    pub fn tool_output_too_big(self, path: impl Display) -> String {
        match self {
            Lang::Vi => format!("{path} trả về dữ liệu quá lớn"),
            Lang::En => format!("{path} returned too much data"),
        }
    }

    pub fn tool_no_response_15(self, path: impl Display) -> String {
        match self {
            Lang::Vi => format!("{path} không phản hồi trong 15 giây"),
            Lang::En => format!("{path} didn't respond within 15 seconds"),
        }
    }

    pub fn tool_exit_error_version(self, path: impl Display) -> String {
        match self {
            Lang::Vi => format!("{path} thoát với lỗi khi đọc phiên bản"),
            Lang::En => format!("{path} exited with an error while reading the version"),
        }
    }

    pub fn zip_entry_too_big(self, exe: impl Display, size: impl Display, max: impl Display) -> String {
        match self {
            Lang::Vi => format!("File {exe} trong zip quá lớn ({size} byte, giới hạn {max} byte)"),
            Lang::En => format!("File {exe} in the zip is too large ({size} bytes, limit {max} bytes)"),
        }
    }

    pub fn zip_entry_too_big_limit(self, exe: impl Display, max: impl Display) -> String {
        match self {
            Lang::Vi => format!("File {exe} trong zip quá lớn (giới hạn {max} byte)"),
            Lang::En => format!("File {exe} in the zip is too large (limit {max} bytes)"),
        }
    }

    pub fn exe_not_in_download(self, exe: impl Display) -> String {
        match self {
            Lang::Vi => format!("Không tìm thấy {exe} trong file tải về"),
            Lang::En => format!("{exe} was not found in the downloaded file"),
        }
    }

    pub fn asset_not_found(self, wanted: impl Display) -> String {
        match self {
            Lang::Vi => format!("Không tìm thấy {wanted} trong release"),
            Lang::En => format!("{wanted} was not found in the release"),
        }
    }

    pub fn release_missing_url(self, name: impl Display) -> String {
        match self {
            Lang::Vi => format!("Release thiếu đường dẫn tải {name}"),
            Lang::En => format!("Release is missing the download link for {name}"),
        }
    }

    pub fn release_missing_digest(self, name: impl Display) -> String {
        match self {
            Lang::Vi => format!("Release thiếu digest SHA-256 cho {name}"),
            Lang::En => format!("Release is missing the SHA-256 digest for {name}"),
        }
    }

    pub fn ytdlp_binary_not_in_release(self, tag: impl Display) -> String {
        match self {
            Lang::Vi => format!("Không tìm thấy binary yt-dlp trong release {tag}"),
            Lang::En => format!("yt-dlp binary not found in release {tag}"),
        }
    }

    pub fn download_url_failed(self, url: impl Display) -> String {
        match self {
            Lang::Vi => format!("Tải thất bại: {url}"),
            Lang::En => format!("Download failed: {url}"),
        }
    }

    pub fn downloaded_too_big(self, total: impl Display, max: impl Display) -> String {
        match self {
            Lang::Vi => format!("File tải về quá lớn ({total} byte, giới hạn {max} byte)"),
            Lang::En => format!("Downloaded file is too large ({total} bytes, limit {max} bytes)"),
        }
    }

    pub fn downloaded_too_big_limit(self, max: impl Display) -> String {
        match self {
            Lang::Vi => format!("File tải về quá lớn (giới hạn {max} byte)"),
            Lang::En => format!("Downloaded file is too large (limit {max} bytes)"),
        }
    }

    pub fn download_timed_out(self, secs: impl Display) -> String {
        match self {
            Lang::Vi => format!("Quá thời gian tải file ({secs} giây)"),
            Lang::En => format!("File download timed out ({secs}s)"),
        }
    }

    pub fn publisher_sha_mismatch(self, actual: impl Display) -> String {
        match self {
            Lang::Vi => format!("File tải về không khớp SHA-256 do nhà phát hành công bố (nhận được: {actual})"),
            Lang::En => format!("Downloaded file's SHA-256 doesn't match the publisher's (got: {actual})"),
        }
    }

    pub fn cannot_overwrite_running(self, path: impl Display) -> String {
        match self {
            Lang::Vi => format!("Không ghi đè được {path}. Hãy đóng ứng dụng hoặc tắt tiến trình yt-dlp đang chạy"),
            Lang::En => format!("Couldn't overwrite {path}. Close the app or stop the running yt-dlp process"),
        }
    }

    pub fn asset_download_failed(self, name: impl Display) -> String {
        match self {
            Lang::Vi => format!("Tải {name} thất bại"),
            Lang::En => format!("Failed to download {name}"),
        }
    }

    pub fn ffmpeg_server_status_latest(self, status: impl Display) -> String {
        match self {
            Lang::Vi => format!("Máy chủ ffmpeg trả {status} khi lấy phiên bản mới nhất"),
            Lang::En => format!("The ffmpeg server returned {status} when fetching the latest version"),
        }
    }

    pub fn ffmpeg_server_status_sha(self, status: impl Display) -> String {
        match self {
            Lang::Vi => format!("Máy chủ ffmpeg trả {status} khi lấy SHA-256"),
            Lang::En => format!("The ffmpeg server returned {status} when fetching the SHA-256"),
        }
    }

    pub fn ffmpeg_install_both_failed(self, primary: impl Display, fallback: impl Display) -> String {
        match self {
            Lang::Vi => format!("Cài ffmpeg thất bại từ cả hai nguồn — gyan.dev: {primary}; GitHub: {fallback}"),
            Lang::En => format!("ffmpeg install failed from both sources — gyan.dev: {primary}; GitHub: {fallback}"),
        }
    }

    pub fn ffmpeg_build_download_failed(self, url: impl Display) -> String {
        match self {
            Lang::Vi => format!("Tải bản dựng ffmpeg từ {url} thất bại"),
            Lang::En => format!("Failed to download the ffmpeg build from {url}"),
        }
    }

    pub fn probe_data_too_big(self, mb: impl Display) -> String {
        match self {
            Lang::Vi => format!("yt-dlp trả về dữ liệu quá lớn (hơn {mb} MB)"),
            Lang::En => format!("yt-dlp returned too much data (over {mb} MB)"),
        }
    }

    pub fn save_file_failed(self, e: impl Display) -> String {
        match self {
            Lang::Vi => format!("Không lưu được file: {e}"),
            Lang::En => format!("Couldn't save the file: {e}"),
        }
    }

    pub fn create_output_dir_failed(self, e: impl Display) -> String {
        match self {
            Lang::Vi => format!("Không tạo được thư mục lưu: {e}"),
            Lang::En => format!("Couldn't create the save folder: {e}"),
        }
    }

    pub fn kept_at(self, base: impl Display, kept: impl Display) -> String {
        match self {
            Lang::Vi => format!("{base}. File đã tải về được giữ tại {kept}"),
            Lang::En => format!("{base}. Downloaded file kept at {kept}"),
        }
    }

    pub fn error_kept_at(self, error: impl Display, kept: impl Display) -> String {
        match self {
            Lang::Vi => format!("{error}. File lỗi được giữ tại {kept}"),
            Lang::En => format!("{error}. Failed file kept at {kept}"),
        }
    }

    pub fn output_dir_create_failed_kept(self, e: impl Display, kept: impl Display) -> String {
        match self {
            Lang::Vi => format!("Không tạo được thư mục lưu: {e}. File đã tải về được giữ tại {kept}"),
            Lang::En => format!("Couldn't create the save folder: {e}. Downloaded file kept at {kept}"),
        }
    }

    pub fn download_dir_create_failed(self, e: impl Display) -> String {
        match self {
            Lang::Vi => format!("Không tạo được thư mục lưu: {e}"),
            Lang::En => format!("Couldn't create the save folder: {e}"),
        }
    }

    pub fn run_ytdlp_failed(self, e: impl Display) -> String {
        match self {
            Lang::Vi => format!("Không chạy được yt-dlp: {e}"),
            Lang::En => format!("Couldn't run yt-dlp: {e}"),
        }
    }

    pub fn settings_file_corrupt_notice(self, path: impl Display) -> String {
        match self {
            Lang::Vi => format!("File cài đặt bị hỏng, đã giữ lại ở {path}. Đã đặt lại cài đặt mặc định"),
            Lang::En => format!("The settings file is corrupt; kept a copy at {path}. Settings were reset to defaults"),
        }
    }

    pub fn file_outside_temp_dir(self) -> String {
        match self {
            Lang::Vi => "File kết quả nằm ngoài thư mục tạm, không di chuyển được".to_string(),
            Lang::En => "Result file is outside the temp folder; cannot move it".to_string(),
        }
    }

    pub fn settings_fields_reset_notice(self, fields: impl Display) -> String {
        match self {
            Lang::Vi => format!("Một số cài đặt không hợp lệ đã đặt lại mặc định: {fields}"),
            Lang::En => format!("Some invalid settings were reset to defaults: {fields}"),
        }
    }

    pub fn selected_of(self, chosen: impl Display, total: impl Display) -> String {
        match self {
            Lang::Vi => format!("Đã chọn {chosen}/{total}"),
            Lang::En => format!("Selected {chosen}/{total}"),
        }
    }

    pub fn download_audio_button(self, audio: impl Display) -> String {
        match self {
            Lang::Vi => format!("⬇  Tải âm thanh {audio}"),
            Lang::En => format!("⬇  Download {audio} audio"),
        }
    }

    pub fn open_file_failed(self, e: impl Display) -> String {
        match self {
            Lang::Vi => format!("Không mở được file: {e}"),
            Lang::En => format!("Couldn't open the file: {e}"),
        }
    }

    pub fn downloading_tool_progress(self, name: impl Display, done: impl Display, total: impl Display) -> String {
        match self {
            Lang::Vi => format!("Đang tải {name}… {done} / {total}"),
            Lang::En => format!("Downloading {name}… {done} / {total}"),
        }
    }

    pub fn error_with(self, e: impl Display) -> String {
        match self {
            Lang::Vi => format!("Lỗi: {e}"),
            Lang::En => format!("Error: {e}"),
        }
    }

    pub fn download_named(self, name: impl Display) -> String {
        match self {
            Lang::Vi => format!("Tải {name}"),
            Lang::En => format!("Download {name}"),
        }
    }

    pub fn update_to(self, v: impl Display) -> String {
        match self {
            Lang::Vi => format!("Cập nhật lên {v}"),
            Lang::En => format!("Update to {v}"),
        }
    }

    pub fn update_check_failed(self, e: impl Display) -> String {
        match self {
            Lang::Vi => format!("Không kiểm tra được: {e}"),
            Lang::En => format!("Couldn't check: {e}"),
        }
    }

    pub fn fragments_count(self, n: impl Display) -> String {
        let n = n.to_string();
        let s = plural_s(&n);
        match self {
            Lang::Vi => format!("{n} mảnh"),
            Lang::En => format!("{n} fragment{s}"),
        }
    }

    pub fn tool_source(self, source: impl Display, from: impl Display) -> String {
        match self {
            Lang::Vi => format!("Nguồn: {source} · cập nhật từ {from}"),
            Lang::En => format!("Source: {source} · updates from {from}"),
        }
    }

    pub fn ffmpeg_windows_size_hint(self, mb: impl Display) -> String {
        match self {
            Lang::Vi => format!("Bản cho Windows khoảng {mb} MB. Cần để ghép video và đổi định dạng âm thanh."),
            Lang::En => format!("Windows build is about {mb} MB. Needed to merge video and convert audio."),
        }
    }

    pub fn temp_dir_failed(self, path: impl Display, e: impl Display) -> String {
        match self {
            Lang::Vi => format!("Không tạo được thư mục dữ liệu tạm ({path}): {e}"),
            Lang::En => format!("Couldn't create the temp data folder ({path}): {e}"),
        }
    }

    pub fn settings_unreadable_no_overwrite(self, e: impl Display) -> String {
        match self {
            Lang::Vi => format!("Không đọc được cài đặt, sẽ không ghi đè: {e}"),
            Lang::En => format!("Couldn't read settings; changes won't overwrite them: {e}"),
        }
    }

    pub fn history_unreadable(self, e: impl Display) -> String {
        match self {
            Lang::Vi => format!("Không đọc được danh sách đã tải: {e}"),
            Lang::En => format!("Couldn't read the downloaded list: {e}"),
        }
    }

    pub fn downloaded_one(self, title: impl Display) -> String {
        match self {
            Lang::Vi => format!("Đã tải xong “{title}”. Đã thêm vào mục Đã tải"),
            Lang::En => format!("Downloaded “{title}”. Added to Downloaded"),
        }
    }

    pub fn downloaded_many(self, n: impl Display) -> String {
        match self {
            Lang::Vi => format!("Đã tải xong {n} file. Đã thêm vào mục Đã tải"),
            Lang::En => format!("Downloaded {n} files. Added to Downloaded"),
        }
    }

    pub fn history_save_failed(self, e: impl Display) -> String {
        match self {
            Lang::Vi => format!("Không lưu được danh sách đã tải: {e}"),
            Lang::En => format!("Couldn't save the downloaded list: {e}"),
        }
    }

    pub fn settings_save_failed(self, e: impl Display) -> String {
        match self {
            Lang::Vi => format!("Không lưu được cài đặt: {e}"),
            Lang::En => format!("Couldn't save settings: {e}"),
        }
    }

    pub fn saved_to(self, path: impl Display) -> String {
        match self {
            Lang::Vi => format!("Đã lưu: {path}"),
            Lang::En => format!("Saved: {path}"),
        }
    }

    pub fn imported_urls(self, n: impl Display) -> String {
        let n = n.to_string();
        let s = plural_s(&n);
        match self {
            Lang::Vi => format!("Đã nhập {n} link từ file"),
            Lang::En => format!("Imported {n} link{s} from the file"),
        }
    }

    pub fn skipped_urls_note(self, n: impl Display, limit: impl Display) -> String {
        let n = n.to_string();
        let s = plural_s(&n);
        match self {
            Lang::Vi => format!(", bỏ qua {n} link vượt giới hạn {limit}"),
            Lang::En => format!(", skipped {n} link{s} over the {limit} limit"),
        }
    }

    pub fn skipped_videos_note(self, n: impl Display, limit: impl Display) -> String {
        let n = n.to_string();
        let s = plural_s(&n);
        match self {
            Lang::Vi => format!(", bỏ qua {n} video vượt giới hạn {limit} thẻ mỗi đợt"),
            Lang::En => format!(", skipped {n} video{s} over the limit of {limit} cards per batch"),
        }
    }

    pub fn fetched_ok(self, ok: impl Display, note: impl Display) -> String {
        let ok = ok.to_string();
        let s = plural_s(&ok);
        match self {
            Lang::Vi => format!("Đã lấy thông tin {ok} video{note}"),
            Lang::En => format!("Fetched info for {ok} video{s}{note}"),
        }
    }

    pub fn fetched_mixed(self, ok: impl Display, failed: impl Display, note: impl Display) -> String {
        let ok = ok.to_string();
        let failed = failed.to_string();
        let s = plural_s(&ok);
        let sf = plural_s(&failed);
        match self {
            Lang::Vi => format!("Đã lấy thông tin {ok} video, {failed} video lỗi{note}"),
            Lang::En => format!("Fetched info for {ok} video{s}, {failed} video{sf} failed{note}"),
        }
    }

    pub fn refresh_formats_capped(self, limit: impl Display, skipped: impl Display) -> String {
        match self {
            Lang::Vi => format!("Chỉ làm mới định dạng {limit} thẻ đầu, bỏ qua {skipped} thẻ vượt giới hạn"),
            Lang::En => format!("Only refreshed formats for the first {limit} cards; skipped {skipped} over the limit"),
        }
    }

    pub fn refresh_formats_failed(self, n: impl Display) -> String {
        let n = n.to_string();
        let s = plural_s(&n);
        match self {
            Lang::Vi => format!("Không làm mới được định dạng cho {n} thẻ theo codec mới"),
            Lang::En => format!("Couldn't refresh formats for {n} card{s} with the new codec"),
        }
    }

    pub fn ytdlp_downloading_label(self, done: impl Display, total: impl Display) -> String {
        match self {
            Lang::Vi => format!("yt-dlp: đang tải {done}/{total}"),
            Lang::En => format!("yt-dlp: downloading {done}/{total}"),
        }
    }

    pub fn list_status(self, total: impl Display, active: impl Display, waiting: impl Display, failed: Option<usize>) -> String {
        let failed_part = match (self, failed) {
            (Lang::Vi, Some(n)) => format!(" · {n} lỗi"),
            (Lang::En, Some(n)) => format!(" · {n} error{}", plural_s(&n.to_string())),
            (_, None) => String::new(),
        };
        match self {
            Lang::Vi => format!("{total} trong danh sách · {active} đang tải · {waiting} chờ{failed_part}"),
            Lang::En => format!("{total} in list · {active} downloading · {waiting} waiting{failed_part}"),
        }
    }

    pub fn save_location(self, path: impl Display) -> String {
        match self {
            Lang::Vi => format!("Lưu tại: {path}"),
            Lang::En => format!("Save folder: {path}"),
        }
    }

    pub fn save_location_hover(self, path: impl Display) -> String {
        match self {
            Lang::Vi => format!("{path}\n(bấm để mở thư mục)"),
            Lang::En => format!("{path}\n(click to open folder)"),
        }
    }

    pub fn ffmpeg_queue_suffix(self, waiting: impl Display) -> String {
        let waiting = waiting.to_string();
        let s = plural_s(&waiting);
        match self {
            Lang::Vi => format!(" {waiting} mục sẽ tự tải khi cài xong."),
            Lang::En => format!(" {waiting} item{s} will download automatically once installed."),
        }
    }

    pub fn ffmpeg_once_suffix(self, queued: impl Display) -> String {
        match self {
            Lang::Vi => format!("Chỉ cần cài một lần.{queued}"),
            Lang::En => format!("Only needed once.{queued}"),
        }
    }

    pub fn ffmpeg_banner_size(self, mb: impl Display, queued: impl Display) -> String {
        match self {
            Lang::Vi => format!("Bộ ghép hình và tiếng, khoảng {mb} MB, chỉ cài một lần.{queued}"),
            Lang::En => format!("Merges video and audio, about {mb} MB, one-time install.{queued}"),
        }
    }

    pub fn ffmpeg_manual_hint(self, queued: impl Display) -> String {
        match self {
            Lang::Vi => format!("Cài ffmpeg rồi trỏ đường dẫn trong Cài đặt.{queued}"),
            Lang::En => format!("Install ffmpeg, then point to it in Settings.{queued}"),
        }
    }

    pub fn delete_history_confirm(self, n: impl Display) -> String {
        let n = n.to_string();
        let s = plural_s(&n);
        match self {
            Lang::Vi => format!("Xoá {n} mục khỏi danh sách Đã tải? File trên máy vẫn được giữ."),
            Lang::En => format!("Remove {n} item{s} from Downloaded? Files on disk are kept."),
        }
    }

    pub fn delete_list_confirm(self, n: impl Display) -> String {
        let n = n.to_string();
        let s = plural_s(&n);
        match self {
            Lang::Vi => format!("Xoá {n} thẻ khỏi danh sách? Thẻ đang tải vẫn được giữ."),
            Lang::En => format!("Remove {n} card{s} from the list? Cards still downloading are kept."),
        }
    }

    pub fn eta_seconds(self, n: impl Display) -> String {
        match self {
            Lang::Vi => format!("còn {n} giây"),
            Lang::En => format!("{n}s left"),
        }
    }

    pub fn eta_minutes(self, n: impl Display) -> String {
        match self {
            Lang::Vi => format!("còn {n} phút"),
            Lang::En => format!("{n} min left"),
        }
    }

    pub fn eta_hours(self, h: impl Display, m: impl Display) -> String {
        match self {
            Lang::Vi => format!("còn {h} giờ {m} phút"),
            Lang::En => format!("{h}h {m}m left"),
        }
    }

    pub fn list_too_many_videos(self, limit: impl Display) -> String {
        match self {
            Lang::Vi => format!("Danh sách vượt giới hạn {limit} video mỗi đợt"),
            Lang::En => format!("The list exceeds the limit of {limit} videos per batch"),
        }
    }

    pub fn only_audio_download(self, audio: impl Display) -> String {
        match self {
            Lang::Vi => format!("Chỉ tải âm thanh ({audio})"),
            Lang::En => format!("Audio only ({audio})"),
        }
    }

    pub fn batch_limit_card_error(self, limit: impl Display) -> String {
        match self {
            Lang::Vi => format!("Đợt này chỉ lấy thông tin {limit} video đầu. Hãy thu hẹp danh sách rồi lấy tiếp phần còn lại"),
            Lang::En => format!("This batch only fetches info for the first {limit} videos. Narrow the list, then fetch the rest"),
        }
    }
}

// Tiếng Anh cần số ít/số nhiều; số đến dưới dạng Display nên so theo chuỗi.
pub(crate) fn plural_s(n: &str) -> &'static str {
    if n == "1" { "" } else { "s" }
}

/// Chuỗi tĩnh (không tham số) cho một ngôn ngữ.
pub struct Strings {
    pub switch_language: &'static str,
    pub fetching_wait_retry: &'static str,
    pub fetching_wait_continue: &'static str,
    pub select_all: &'static str,
    pub deselect: &'static str,
    pub clear_done: &'static str,
    pub clear_list: &'static str,
    pub advanced_select: &'static str,
    pub only_by_number_hint: &'static str,
    pub select: &'static str,
    pub no_videos_yet: &'static str,
    pub no_videos_waiting: &'static str,
    pub step1_paste: &'static str,
    pub step2_format: &'static str,
    pub step3_download: &'static str,
    pub supported_sites: &'static str,
    pub fetching_info: &'static str,
    pub fetch_video_failed: &'static str,
    pub fetch_info_failed_short: &'static str,
    pub playlist_entry_blocked: &'static str,
    pub retry: &'static str,
    pub untitled: &'static str,
    pub playlist_single_note: &'static str,
    pub fetch_whole_playlist: &'static str,
    pub only_this_video: &'static str,
    pub wait_ffmpeg_autodownload: &'static str,
    pub cancel: &'static str,
    pub download_video_mp4: &'static str,
    pub download_video_short: &'static str,
    pub preparing: &'static str,
    pub open_folder: &'static str,
    pub save_as: &'static str,
    pub redownload_other: &'static str,
    pub choose_quality_again: &'static str,
    pub cancelled: &'static str,
    pub redownload: &'static str,
    pub downloaded: &'static str,
    pub hide_panel_hint: &'static str,
    pub history_empty_hint: &'static str,
    pub search_by_name: &'static str,
    pub open_library_folder: &'static str,
    pub clear_history: &'static str,
    pub clear_history_hint: &'static str,
    pub no_files_found: &'static str,
    pub file_missing: &'static str,
    pub open_file: &'static str,
    pub folder: &'static str,
    pub more: &'static str,
    pub copy_link: &'static str,
    pub remove_from_list: &'static str,
    pub file_kept_hint: &'static str,
    pub installed: &'static str,
    pub checking: &'static str,
    pub node_missing_hint: &'static str,
    pub custom_path_missing_hint: &'static str,
    pub custom_path_used_hint: &'static str,
    pub check_path: &'static str,
    pub retry_download_tool: &'static str,
    pub download_deno: &'static str,
    pub custom_path_missing_found_hint: &'static str,
    pub custom_path_used_manual_hint: &'static str,
    pub check_updates: &'static str,
    pub check_short: &'static str,
    pub update_short: &'static str,
    pub advanced: &'static str,
    pub tool_missing: &'static str,
    pub tool_unchecked: &'static str,
    pub tool_error: &'static str,
    pub tool_downloading: &'static str,
    pub tool_off: &'static str,
    pub up_to_date: &'static str,
    pub new_version_hint: &'static str,
    pub settings_title: &'static str,
    pub close_esc: &'static str,
    pub technical_info: &'static str,
    pub settings_path_prefix: &'static str,
    pub tools_path_prefix: &'static str,
    pub app_version_prefix: &'static str,
    pub section_storage: &'static str,
    pub save_files_to: &'static str,
    pub choose_folder: &'static str,
    pub filename_template_label: &'static str,
    pub filename_template_hint: &'static str,
    pub video_codec_hint: &'static str,
    pub video_container_label: &'static str,
    pub video_container_hint: &'static str,
    pub extra_args_label: &'static str,
    pub extra_args_hint: &'static str,
    pub download_section_hint: &'static str,
    pub cookies_file_hint: &'static str,
    pub proxy_hint: &'static str,
    pub rate_limit_hint: &'static str,
    pub concurrent_fragments_hint: &'static str,
    pub tools_intro_hint: &'static str,
    pub video_priority_label: &'static str,
    pub audio_format_label: &'static str,
    pub audio_button_hint: &'static str,
    pub mp3_quality_label: &'static str,
    pub playlist_link_label: &'static str,
    pub playlist_auto_hint: &'static str,
    pub playlist_video_limit_label: &'static str,
    pub playlist_video_limit_hint: &'static str,
    pub skip_downloaded_label: &'static str,
    pub skip_downloaded_hint: &'static str,
    pub video_filters_label: &'static str,
    pub video_filters_hint: &'static str,
    pub live_from_start: &'static str,
    pub wait_for_video_label: &'static str,
    pub live_from_start_hint: &'static str,
    pub subs_section: &'static str,
    pub embed_subs: &'static str,
    pub subs_separate: &'static str,
    pub auto_subs: &'static str,
    pub subtitle_langs_label: &'static str,
    pub subtitle_langs_hint: &'static str,
    pub convert_subs_label: &'static str,
    pub convert_subs_hint: &'static str,
    pub side_info_label: &'static str,
    pub embed_thumbnail: &'static str,
    pub embed_metadata: &'static str,
    pub clip_section: &'static str,
    pub sponsorblock_label: &'static str,
    pub sponsorblock_hint: &'static str,
    pub sponsorblock_cats_label: &'static str,
    pub sponsorblock_cats_hint: &'static str,
    pub download_section_label: &'static str,
    pub keep_chapters: &'static str,
    pub split_chapters: &'static str,
    pub network_section: &'static str,
    pub browser_cookies_label: &'static str,
    pub browser_cookies_hint: &'static str,
    pub or_cookies_file: &'static str,
    pub rate_limit_label: &'static str,
    pub concurrent_fragments_label: &'static str,
    pub fragments_default: &'static str,
    pub tools_section: &'static str,
    pub ytdlp_channel_label: &'static str,
    pub ytdlp_channel_hint: &'static str,
    pub custom_ytdlp_path_label: &'static str,
    pub empty_auto_hint: &'static str,
    pub custom_ffmpeg_path_label: &'static str,
    pub js_runtime_label: &'static str,
    pub js_disabled_hint: &'static str,
    pub js_auto_hint: &'static str,
    pub appearance_section: &'static str,
    pub theme_label: &'static str,
    pub theme_system_hint: &'static str,
    pub ui_scale_label: &'static str,
    pub reduce_motion: &'static str,
    pub reduce_motion_hint: &'static str,
    pub show_hide_downloaded: &'static str,
    pub app_title: &'static str,
    pub app_subtitle: &'static str,
    pub ytdlp_missing_label: &'static str,
    pub settings_button: &'static str,
    pub url_placeholder: &'static str,
    pub fetching: &'static str,
    pub fetch_info: &'static str,
    pub fetch_info_hint: &'static str,
    pub hide_notice: &'static str,
    pub installing_ffmpeg_banner: &'static str,
    pub ffmpeg_install_failed_short: &'static str,
    pub need_ffmpeg_to_download: &'static str,
    pub need_ffmpeg_short: &'static str,
    pub retry_install: &'static str,
    pub install_ffmpeg_now: &'static str,
    pub open_settings: &'static str,
    pub continue_without: &'static str,
    pub paste: &'static str,
    pub copy_word: &'static str,
    pub cut: &'static str,
    pub clear_all: &'static str,
    pub paste_link: &'static str,
    pub import_txt_file: &'static str,
    pub clear_all_x: &'static str,
    pub file_txt_label: &'static str,
    pub paste_hover: &'static str,
    pub import_hover: &'static str,
    pub input_clear_hover: &'static str,
    pub choose_file: &'static str,
    pub delete_history_title: &'static str,
    pub delete: &'static str,
    pub url_list_filter: &'static str,
    pub history_save_failed_plain: &'static str,
    pub save_file_failed_plain: &'static str,
    pub url_list_too_big: &'static str,
    pub url_list_unreadable: &'static str,
    pub no_valid_url_in_file: &'static str,
    pub no_valid_url: &'static str,
    pub preparing_ytdlp_wait: &'static str,
    pub ytdlp_not_ready_install: &'static str,
    pub custom_ytdlp_unchecked: &'static str,
    pub urls_already_in_list: &'static str,
    pub list_full_cards_loading: &'static str,
    pub ytdlp_not_ready_retry: &'static str,
    pub invalid_range: &'static str,
    pub list_no_videos: &'static str,
    pub added_none_from_list: &'static str,
    pub download_failed: &'static str,
    pub ffmpeg_needed_merge_mp3: &'static str,
    pub ffmpeg_missing_merge: &'static str,
    pub result_not_found: &'static str,
    pub save_file_temp_replace_failed: &'static str,
    pub dest_same_as_source: &'static str,
    pub probe_queue_timeout: &'static str,
    pub probe_slot_failed: &'static str,
    pub ytdlp_no_response_120: &'static str,
    pub ytdlp_bad_json: &'static str,
    pub playlist_single_failed: &'static str,
    pub downloaded_sha_mismatch: &'static str,
    pub extract_stream_cancelled: &'static str,
    pub invalid_zip: &'static str,
    pub ytdlp_no_version: &'static str,
    pub github_unreachable: &'static str,
    pub github_release_error: &'static str,
    pub release_data_invalid: &'static str,
    pub github_no_version: &'static str,
    pub file_download_failed_plain: &'static str,
    pub download_stalled_60: &'static str,
    pub download_data_error: &'static str,
    pub ytdlp_sha_mismatch_downloaded: &'static str,
    pub ytdlp_downloaded_unrunnable: &'static str,
    pub ffmpeg_no_version: &'static str,
    pub ffmpeg_server_unreachable: &'static str,
    pub ffmpeg_version_data_invalid: &'static str,
    pub ffmpeg_latest_unreadable: &'static str,
    pub ffmpeg_sha_data_invalid: &'static str,
    pub ffmpeg_sha_invalid: &'static str,
    pub ffmpeg_lgpl_not_found: &'static str,
    pub ffmpeg_downloaded_unrunnable: &'static str,
    pub ffmpeg_windows_only_hint: &'static str,
    pub js_no_version: &'static str,
    pub deno_github_no_version: &'static str,
    pub deno_build_download_failed: &'static str,
    pub deno_downloaded_unrunnable: &'static str,
    pub deno_asset_not_found: &'static str,
    pub app_already_running_notice: &'static str,
    pub example_prefix: &'static str,
}

const VI: Strings = Strings {
    switch_language: "Chuyển sang tiếng Anh",
    fetching_wait_retry: "Đang lấy thông tin. Đợi đợt này xong rồi thử lại",
    fetching_wait_continue: "Đang lấy thông tin. Đợi đợt này xong rồi lấy tiếp",
    select_all: "Chọn tất cả",
    deselect: "Bỏ chọn",
    clear_done: "Xoá mục đã xong",
    clear_list: "Xoá danh sách",
    advanced_select: "Chọn nâng cao…",
    only_by_number_hint: "Chỉ chọn video theo số thứ tự",
    select: "Chọn",
    no_videos_yet: "Chưa có video nào",
    no_videos_waiting: "Không còn video nào chờ tải",
    step1_paste: "Dán link video hoặc playlist vào ô phía trên",
    step2_format: "Chọn MP4 (video) hoặc âm thanh, rồi bấm “Lấy thông tin”",
    step3_download: "Bấm “Tải”. File tải xong được lưu vào mục “Đã tải”",
    supported_sites: "Hỗ trợ: YouTube · TikTok · Instagram · Facebook · X · SoundCloud",
    fetching_info: "Đang lấy thông tin…",
    fetch_video_failed: "Không lấy được video",
    fetch_info_failed_short: "Không lấy được thông tin video",
    playlist_entry_blocked: "Link trong danh sách trỏ tới địa chỉ nội bộ nên bị chặn",
    retry: "Thử lại",
    untitled: "Không tên",
    playlist_single_note: "Link này nằm trong một playlist, đang lấy 1 video.",
    fetch_whole_playlist: "Lấy cả playlist",
    only_this_video: "Chỉ video này",
    wait_ffmpeg_autodownload: "Sẽ tự động tải khi có ffmpeg",
    cancel: "Huỷ",
    download_video_mp4: "⬇  Tải video MP4",
    download_video_short: "Tải video",
    preparing: "Đang chuẩn bị…",
    open_folder: "Mở thư mục",
    save_as: "Lưu thành…",
    redownload_other: "Tải bản khác",
    choose_quality_again: "Chọn lại chất lượng hoặc đổi MP4/âm thanh rồi tải",
    cancelled: "Đã huỷ",
    redownload: "Tải lại",
    downloaded: "Đã tải",
    hide_panel_hint: "Ẩn panel (bấm “Đã tải” để mở lại)",
    history_empty_hint: "File tải xong sẽ nằm ở đây.",
    search_by_name: "Tìm theo tên…",
    open_library_folder: "Mở thư mục lưu",
    clear_history: "Xoá lịch sử…",
    clear_history_hint: "Làm trống danh sách này, file trên máy vẫn giữ nguyên",
    no_files_found: "Không tìm thấy file nào",
    file_missing: "Không còn thấy file",
    open_file: "Mở",
    folder: "Thư mục",
    more: "Khác…",
    copy_link: "Chép link",
    remove_from_list: "Bỏ khỏi danh sách",
    file_kept_hint: "File trên máy vẫn được giữ",
    installed: "Đã cài",
    checking: "Đang kiểm tra…",
    node_missing_hint: "Chưa tìm thấy Node.js. Cài từ nodejs.org hoặc chọn Tự động",
    custom_path_missing_hint: "Không tìm thấy file ở đường dẫn riêng. Sửa hoặc xoá đường dẫn đó để ứng dụng tự tải",
    custom_path_used_hint: "Đang dùng đường dẫn riêng. Sửa hoặc xoá đường dẫn đó để ứng dụng tự tải",
    check_path: "Kiểm tra đường dẫn",
    retry_download_tool: "Thử tải lại",
    download_deno: "Tải Deno",
    custom_path_missing_found_hint: "Không tìm thấy file ở đường dẫn riêng; đang dùng bản ứng dụng tự tìm thấy",
    custom_path_used_manual_hint: "Đang dùng đường dẫn riêng. Hãy tự cập nhật file đó",
    check_updates: "Kiểm tra cập nhật",
    check_short: "Kiểm tra",
    update_short: "Cập nhật",
    advanced: "Nâng cao",
    tool_missing: "Chưa có",
    tool_unchecked: "Chưa thử",
    tool_error: "Lỗi",
    tool_downloading: "Đang tải…",
    tool_off: "Đã tắt",
    up_to_date: "✓ Đang dùng bản mới nhất",
    new_version_hint: "Có bản mới. Bấm để cập nhật",
    settings_title: "Cài đặt",
    close_esc: "Đóng (Esc)",
    technical_info: "Thông tin kỹ thuật",
    settings_path_prefix: "Cài đặt: ",
    tools_path_prefix: "Công cụ: ",
    app_version_prefix: "Phiên bản: ",
    section_storage: "Nơi lưu & định dạng",
    save_files_to: "Lưu file vào",
    choose_folder: "Chọn thư mục…",
    filename_template_label: "Mẫu đặt tên file",
    filename_template_hint: "Để trống dùng mẫu mặc định. Có thể dùng %(title)s, %(uploader)s, %(id)s; nên giữ .%(ext)s ở cuối.",
    video_codec_hint: "Chọn “Ưu tiên tương thích” nếu video không mở được trên TV hoặc điện thoại cũ. Đổi lại, YouTube thường chỉ có H.264 tới 1080p.",
    video_container_label: "Định dạng file video (container)",
    video_container_hint: "MP4 phổ biến nhất. MKV giữ AV1/VP9 + Opus nguyên bản; WebM hợp với luồng gốc của YouTube. Chỉ áp dụng khi app phải ghép luồng video và âm thanh rời nhau; định dạng đã có sẵn cả hình và tiếng thì giữ nguyên đuôi gốc.",
    extra_args_label: "Tham số yt-dlp bổ sung",
    extra_args_hint: "Ví dụ --impersonate chrome --format-sort \"res,fps\" — dùng cho cả dò thông tin lẫn tải. Cờ app đã quản lý (-o, --paths, --exec, --batch-file, --print, -s) bị bỏ qua.",
    download_section_hint: "Dấu * ở đầu nghĩa là khoảng thời gian. Áp dụng cho mọi video tải sau đó nên nhớ xoá khi xong. Để trống = tải cả video. Cần ffmpeg.",
    cookies_file_hint: "Nếu Chrome/Edge báo khoá cookie, hãy dùng file này. Có file thì ứng dụng dùng file, bỏ qua trình duyệt.",
    proxy_hint: "Chỉ điền khi mạng cần proxy. Để trống nếu không rõ. Mật khẩu trong proxy được lưu dạng văn bản thường trong settings.json — đừng chia sẻ thư mục này.",
    rate_limit_hint: "Ví dụ 2M = 2 MB/giây, 500K = 500 KB/giây. Chỉ điền số thì hiểu là MB/giây. Để trống = không giới hạn.",
    concurrent_fragments_hint: "Tải nhanh hơn với video được chia mảnh, không phải số video tải cùng lúc. Để Mặc định nếu mạng yếu.",
    tools_intro_hint: "yt-dlp tải video, ffmpeg ghép hình và đổi định dạng âm thanh, runtime giúp lấy đủ định dạng từ YouTube.",
    video_priority_label: "Ưu tiên khi tải video (MP4)",
    audio_format_label: "Định dạng âm thanh",
    audio_button_hint: "Dùng khi chọn nút âm thanh (bên cạnh MP4) ở màn hình chính.",
    mp3_quality_label: "Chất lượng MP3",
    playlist_link_label: "Khi link là playlist hoặc kênh",
    playlist_auto_hint: "Tự động: link video tải một video, link playlist/kênh tải cả danh sách.",
    playlist_video_limit_label: "Số video lấy mỗi đợt thông tin",
    playlist_video_limit_hint: "Tổng số video lấy từ playlist/kênh trong một đợt lấy thông tin. Đặt nhỏ để lấy nhanh vài video đầu; đặt lớn sẽ dò lâu hơn. Mặc định 500.",
    skip_downloaded_label: "Bỏ qua video đã tải trước đây",
    skip_downloaded_hint: "Dùng để tải lại playlist/kênh mà chỉ lấy video mới. Bỏ mục khỏi danh sách “Đã tải” không xoá ghi nhớ này.",
    video_filters_label: "Bộ lọc video",
    video_filters_hint: "Cú pháp yt-dlp: !is_live = bỏ qua livestream đang phát; duration > 60 = chỉ video dài hơn 1 phút. Để trống nếu không rõ.",
    live_from_start: "Tải livestream từ đầu buổi phát",
    wait_for_video_label: "Chờ nếu livestream/premiere chưa bắt đầu",
    live_from_start_hint: "Tải từ đầu chỉ hỗ trợ một số trang như YouTube, Twitch.",
    subs_section: "Phụ đề & thông tin file",
    embed_subs: "Nhúng phụ đề vào video (cần ffmpeg)",
    subs_separate: "Lưu phụ đề thành file riêng",
    auto_subs: "Lấy cả phụ đề tự động của YouTube",
    subtitle_langs_label: "Ngôn ngữ phụ đề",
    subtitle_langs_hint: "Để trống sẽ lấy tiếng Việt và tiếng Anh.",
    convert_subs_label: "Chuyển phụ đề sang định dạng",
    convert_subs_hint: "Để trống = giữ định dạng gốc. Chuyển định dạng cần ffmpeg.",
    side_info_label: "Thông tin đi kèm",
    embed_thumbnail: "Nhúng ảnh bìa vào file (cần ffmpeg)",
    embed_metadata: "Nhúng thông tin (tên, tác giả, album…) vào file (cần ffmpeg)",
    clip_section: "Cắt đoạn & chương",
    sponsorblock_label: "Đoạn tài trợ (SponsorBlock)",
    sponsorblock_hint: "Chỉ áp dụng cho YouTube, theo dữ liệu do cộng đồng đóng góp. Cần ffmpeg.",
    sponsorblock_cats_label: "Loại đoạn cần xử lý",
    sponsorblock_cats_hint: "Cách nhau bằng dấu phẩy. Để trống = chỉ đoạn tài trợ (sponsor).",
    download_section_label: "Chỉ tải một đoạn",
    keep_chapters: "Giữ các mốc chương trong file (cần ffmpeg)",
    split_chapters: "Tách thành nhiều file theo chương (cần ffmpeg)",
    network_section: "Mạng & đăng nhập",
    browser_cookies_label: "Cookie đăng nhập từ trình duyệt",
    browser_cookies_hint: "Dùng cho video cần đăng nhập. Chọn trình duyệt bạn đang đăng nhập.",
    or_cookies_file: "Hoặc dùng file cookies.txt",
    rate_limit_label: "Giới hạn tốc độ",
    concurrent_fragments_label: "Số mảnh tải cùng lúc (mỗi video)",
    fragments_default: "Mặc định (1 mảnh)",
    tools_section: "Công cụ & cập nhật",
    ytdlp_channel_label: "Kênh cập nhật yt-dlp",
    ytdlp_channel_hint: "Chỉ đổi khi tải YouTube bị lỗi. Bản Thử nghiệm cập nhật hằng ngày.",
    custom_ytdlp_path_label: "Đường dẫn yt-dlp riêng",
    empty_auto_hint: "Để trống = tự tìm.",
    custom_ffmpeg_path_label: "Đường dẫn ffmpeg riêng",
    js_runtime_label: "Runtime sử dụng",
    js_disabled_hint: "Đã tắt. Video YouTube có thể thiếu định dạng chất lượng cao.",
    js_auto_hint: "Giúp tải video YouTube chất lượng cao. Cứ để Tự động.",
    appearance_section: "Giao diện",
    theme_label: "Chế độ sáng / tối",
    theme_system_hint: "Tự đổi sáng/tối theo cài đặt của Windows.",
    ui_scale_label: "Cỡ chữ và nút",
    reduce_motion: "Giảm hiệu ứng chuyển động",
    reduce_motion_hint: "Tắt hiệu ứng trượt, mờ dần và vòng xoay chờ. Giao diện đổi ngay lập tức.",
    show_hide_downloaded: "Hiện/ẩn các file đã tải",
    app_title: "Tải video & âm thanh",
    app_subtitle: "Hỗ trợ 1000+ nguồn",
    ytdlp_missing_label: "yt-dlp: chưa có",
    settings_button: "⚙  Cài đặt",
    url_placeholder: "Dán link hoặc gõ ytsearch5:từ khoá… Mỗi dòng một mục",
    fetching: "Đang lấy…",
    fetch_info: "Lấy thông tin",
    fetch_info_hint: "Hỗ trợ kênh, playlist, album và tìm kiếm (ytsearch5:…) · Ctrl+Enter để lấy thông tin",
    hide_notice: "Ẩn thông báo",
    installing_ffmpeg_banner: "Đang cài ffmpeg (bộ ghép hình và tiếng)…",
    ffmpeg_install_failed_short: "Chưa cài được ffmpeg",
    need_ffmpeg_to_download: "Cần cài thêm ffmpeg để tải",
    need_ffmpeg_short: "Cần ffmpeg để tải",
    retry_install: "Thử cài lại",
    install_ffmpeg_now: "Cài ffmpeg ngay",
    open_settings: "Mở Cài đặt",
    continue_without: "Thôi không tải",
    paste: "Dán",
    copy_word: "Chép",
    cut: "Cắt",
    clear_all: "Xoá hết",
    paste_link: "Dán link",
    import_txt_file: "Nhập file .txt",
    clear_all_x: "✕  Xoá hết",
    file_txt_label: "File .txt",
    paste_hover: "Dán từ bộ nhớ tạm và tự lấy thông tin",
    import_hover: "Thêm danh sách link từ file .txt (mỗi dòng một link)",
    input_clear_hover: "Xoá toàn bộ nội dung ô nhập",
    choose_file: "Chọn file…",
    delete_history_title: "Xoá lịch sử tải",
    delete: "Xoá",
    url_list_filter: "Danh sách link",
    history_save_failed_plain: "Không lưu được danh sách đã tải",
    save_file_failed_plain: "Không lưu được file",
    url_list_too_big: "File danh sách quá lớn (tối đa 2 MB)",
    url_list_unreadable: "Không đọc được file danh sách link",
    no_valid_url_in_file: "File không chứa link nào hợp lệ",
    no_valid_url: "Chưa nhập link nào hợp lệ",
    preparing_ytdlp_wait: "Đang chuẩn bị yt-dlp. Vui lòng đợi vài giây rồi thử lại",
    ytdlp_not_ready_install: "yt-dlp chưa sẵn sàng. Mở Cài đặt và bấm “Tải yt-dlp”",
    custom_ytdlp_unchecked: "Đường dẫn yt-dlp riêng chưa được kiểm tra. Mở Cài đặt và bấm “Kiểm tra đường dẫn” trước",
    urls_already_in_list: "Những link này đã có trong danh sách",
    list_full_cards_loading: "Danh sách đã đầy và các thẻ đang tải vẫn chưa xong. Đợi tải xong rồi lấy tiếp",
    ytdlp_not_ready_retry: "yt-dlp chưa sẵn sàng. Thử lại sau giây lát",
    invalid_range: "Phạm vi không hợp lệ. Ví dụ: 2-5 (đánh số từ 1)",
    list_no_videos: "Danh sách này không có video nào",
    added_none_from_list: "Không thêm được video nào từ danh sách này (đã có sẵn hoặc vượt giới hạn)",
    download_failed: "Tải thất bại",
    ffmpeg_needed_merge_mp3: "Cần ffmpeg để ghép video hoặc đổi định dạng âm thanh. Hãy cài ffmpeg trong phần Cài đặt",
    ffmpeg_missing_merge: "Video và âm thanh chưa được ghép vì thiếu ffmpeg. Hãy cài ffmpeg trong phần Cài đặt.",
    result_not_found: "Tải xong nhưng không tìm thấy file kết quả",
    save_file_temp_replace_failed: "Không lưu được file: không chuyển được file tạm vào vị trí đích",
    dest_same_as_source: "File đích trùng với file nguồn",
    probe_queue_timeout: "Đã chờ quá 120 giây mà chưa tới lượt lấy thông tin. Hãy thử lại sau",
    probe_slot_failed: "Không lấy được lượt lấy thông tin. Hãy thử lại sau",
    ytdlp_no_response_120: "yt-dlp không phản hồi trong 120 giây",
    ytdlp_bad_json: "Không đọc được dữ liệu JSON từ yt-dlp",
    playlist_single_failed: "Link này là playlist, không tải được video đơn",
    downloaded_sha_mismatch: "File vừa tải không khớp SHA-256",
    extract_stream_cancelled: "Luồng giải nén bị huỷ",
    invalid_zip: "File tải về không phải zip hợp lệ",
    ytdlp_no_version: "yt-dlp không trả về phiên bản",
    github_unreachable: "Không kết nối được GitHub",
    github_release_error: "GitHub trả về lỗi khi tải thông tin release",
    release_data_invalid: "Dữ liệu release không hợp lệ",
    github_no_version: "GitHub không trả về số phiên bản",
    file_download_failed_plain: "Không tải được file",
    download_stalled_60: "Quá 60 giây không nhận được dữ liệu khi tải file",
    download_data_error: "Lỗi khi tải dữ liệu",
    ytdlp_sha_mismatch_downloaded: "File yt-dlp vừa tải không khớp SHA-256",
    ytdlp_downloaded_unrunnable: "File yt-dlp vừa tải không chạy được",
    ffmpeg_no_version: "ffmpeg không trả về phiên bản",
    ffmpeg_server_unreachable: "Không kết nối được máy chủ ffmpeg",
    ffmpeg_version_data_invalid: "Dữ liệu phiên bản ffmpeg không hợp lệ",
    ffmpeg_latest_unreadable: "Không đọc được phiên bản ffmpeg mới nhất",
    ffmpeg_sha_data_invalid: "Dữ liệu SHA-256 ffmpeg không hợp lệ",
    ffmpeg_sha_invalid: "Máy chủ ffmpeg trả SHA-256 không hợp lệ",
    ffmpeg_lgpl_not_found: "Không tìm thấy bản ffmpeg LGPL cho Windows trong release dự phòng",
    ffmpeg_downloaded_unrunnable: "File ffmpeg vừa tải không chạy được",
    ffmpeg_windows_only_hint: "Bản cài tự động ffmpeg hiện chỉ hỗ trợ Windows. Hãy cài ffmpeg thủ công (https://ffmpeg.org/download.html) rồi trỏ đường dẫn trong Cài đặt.",
    js_no_version: "JS runtime không trả về phiên bản",
    deno_github_no_version: "GitHub không trả về phiên bản Deno",
    deno_build_download_failed: "Tải bản dựng Deno thất bại",
    deno_downloaded_unrunnable: "File Deno vừa tải không chạy được",
    deno_asset_not_found: "Không tìm thấy asset Deno trong release",
    app_already_running_notice: "Ứng dụng có vẻ đang chạy (hoặc thư mục tạm không dùng được). Hãy dùng cửa sổ đang mở thay vì mở thêm bản nữa.",
    example_prefix: "VD: ",
};

const EN: Strings = Strings {
    switch_language: "Switch to Vietnamese",
    fetching_wait_retry: "Fetching info. Wait for this batch to finish, then try again",
    fetching_wait_continue: "Fetching info. Wait for this batch to finish, then fetch more",
    select_all: "Select all",
    deselect: "Deselect",
    clear_done: "Clear finished",
    clear_list: "Clear list",
    advanced_select: "Advanced selection…",
    only_by_number_hint: "Select videos by number only",
    select: "Select",
    no_videos_yet: "No videos yet",
    no_videos_waiting: "No videos waiting to download",
    step1_paste: "Paste a video or playlist link into the box above",
    step2_format: "Choose MP4 (video) or audio, then click “Get info”",
    step3_download: "Click “Download”. Finished files appear under “Downloaded”",
    supported_sites: "Supports: YouTube · TikTok · Instagram · Facebook · X · SoundCloud",
    fetching_info: "Fetching info…",
    fetch_video_failed: "Couldn't fetch the video",
    fetch_info_failed_short: "Couldn't fetch the video info",
    playlist_entry_blocked: "List entry points to a local/private address and was blocked",
    retry: "Try again",
    untitled: "Untitled",
    playlist_single_note: "This link is in a playlist; fetching 1 video.",
    fetch_whole_playlist: "Fetch whole playlist",
    only_this_video: "Only this video",
    wait_ffmpeg_autodownload: "Will download automatically once ffmpeg is ready",
    cancel: "Cancel",
    download_video_mp4: "⬇  Download MP4 video",
    download_video_short: "Download video",
    preparing: "Preparing…",
    open_folder: "Open folder",
    save_as: "Save as…",
    redownload_other: "Download another version",
    choose_quality_again: "Pick the quality again or switch MP4/audio, then download",
    cancelled: "Cancelled",
    redownload: "Download again",
    downloaded: "Downloaded",
    hide_panel_hint: "Hide panel (click “Downloaded” to reopen)",
    history_empty_hint: "Finished downloads will appear here.",
    search_by_name: "Search by name…",
    open_library_folder: "Open save folder",
    clear_history: "Clear history…",
    clear_history_hint: "Empties this list; files on disk are kept",
    no_files_found: "No files found",
    file_missing: "File no longer exists",
    open_file: "Open",
    folder: "Folder",
    more: "More…",
    copy_link: "Copy link",
    remove_from_list: "Remove from list",
    file_kept_hint: "The file on disk is kept",
    installed: "Installed",
    checking: "Checking…",
    node_missing_hint: "Node.js not found. Install from nodejs.org or choose Auto",
    custom_path_missing_hint: "File at the custom path was not found. Fix or clear that path so the app can download it",
    custom_path_used_hint: "Using a custom path. Fix or clear that path so the app can download it",
    check_path: "Check path",
    retry_download_tool: "Try downloading again",
    download_deno: "Download Deno",
    custom_path_missing_found_hint: "Custom path file not found; using the detected copy",
    custom_path_used_manual_hint: "Using a custom path. Update that file yourself",
    check_updates: "Check for updates",
    check_short: "Check",
    update_short: "Update",
    advanced: "Advanced",
    tool_missing: "Missing",
    tool_unchecked: "Unchecked",
    tool_error: "Error",
    tool_downloading: "Downloading…",
    tool_off: "Off",
    up_to_date: "✓ You're on the latest version",
    new_version_hint: "A new version is available. Click to update",
    settings_title: "Settings",
    close_esc: "Close (Esc)",
    technical_info: "Technical info",
    settings_path_prefix: "Settings: ",
    tools_path_prefix: "Tools: ",
    app_version_prefix: "Version: ",
    section_storage: "Storage & format",
    save_files_to: "Save files to",
    choose_folder: "Choose folder…",
    filename_template_label: "Filename template",
    filename_template_hint: "Leave empty for the default template. You can use %(title)s, %(uploader)s, %(id)s; keep .%(ext)s at the end.",
    video_codec_hint: "Choose “Compatibility first” if videos won't play on a TV or old phone. Trade-off: YouTube usually only has H.264 up to 1080p.",
    video_container_label: "Video file format (container)",
    video_container_hint: "MP4 is the most common. MKV keeps AV1/VP9 + Opus as-is; WebM suits YouTube's native streams. Only applies when the app merges separate video and audio streams; single-file formats keep their original extension.",
    extra_args_label: "Extra yt-dlp arguments",
    extra_args_hint: "Example: --impersonate chrome --format-sort \"res,fps\" — used for both probing and downloading. Flags the app owns (-o, --paths, --exec, --batch-file, --print, -s) are ignored.",
    download_section_hint: "A leading * means the value is a time range. It applies to every video downloaded afterwards, so remember to clear it. Empty = whole video. Needs ffmpeg.",
    cookies_file_hint: "If Chrome/Edge report a locked cookie database, use this file. When set, the app uses the file and ignores the browser.",
    proxy_hint: "Fill in only if your network needs a proxy. Leave empty if unsure. A password in the proxy is stored as plain text in settings.json — don't share this folder.",
    rate_limit_hint: "Example: 2M = 2 MB/s, 500K = 500 KB/s. A bare number is read as MB/s. Empty = unlimited.",
    concurrent_fragments_hint: "Speeds up fragmented downloads; this is not the number of videos at once. Leave on Default on slow networks.",
    tools_intro_hint: "yt-dlp downloads video, ffmpeg merges video/audio and converts audio, the runtime makes all YouTube formats available.",
    video_priority_label: "Priority when downloading video (MP4)",
    audio_format_label: "Audio format",
    audio_button_hint: "Used when you pick the audio button (next to MP4) on the main screen.",
    mp3_quality_label: "MP3 quality",
    playlist_link_label: "When the link is a playlist or channel",
    playlist_auto_hint: "Auto: a video link downloads one video; a playlist/channel link downloads the whole list.",
    playlist_video_limit_label: "Videos fetched per info batch",
    playlist_video_limit_hint: "Total videos fetched from playlists/channels in one info batch. Lower it to grab just the first few quickly; higher values take longer to probe. Default 500.",
    skip_downloaded_label: "Skip previously downloaded videos",
    skip_downloaded_hint: "Use when re-downloading a playlist/channel to fetch only new videos. Removing an item from “Downloaded” does not clear this record.",
    video_filters_label: "Video filters",
    video_filters_hint: "yt-dlp syntax: !is_live = skip livestreams; duration > 60 = only videos over 1 minute. Leave empty if unsure.",
    live_from_start: "Download livestreams from the start",
    wait_for_video_label: "Wait if the livestream/premiere hasn't started",
    live_from_start_hint: "Downloading from the start only works on some sites, e.g. YouTube, Twitch.",
    subs_section: "Subtitles & file info",
    embed_subs: "Embed subtitles in the video (needs ffmpeg)",
    subs_separate: "Save subtitles as a separate file",
    auto_subs: "Also fetch YouTube auto-generated subtitles",
    subtitle_langs_label: "Subtitle languages",
    subtitle_langs_hint: "Leave empty to fetch Vietnamese and English.",
    convert_subs_label: "Convert subtitles to format",
    convert_subs_hint: "Empty = keep the original format. Converting needs ffmpeg.",
    side_info_label: "Embedded info",
    embed_thumbnail: "Embed cover art in the file (needs ffmpeg)",
    embed_metadata: "Embed info (title, artist, album…) in the file (needs ffmpeg)",
    clip_section: "Clipping & chapters",
    sponsorblock_label: "Sponsor segments (SponsorBlock)",
    sponsorblock_hint: "YouTube only, based on community-contributed data. Needs ffmpeg.",
    sponsorblock_cats_label: "Segment types to process",
    sponsorblock_cats_hint: "Comma-separated. Empty = sponsors only.",
    download_section_label: "Download only one section",
    keep_chapters: "Keep chapter markers in the file (needs ffmpeg)",
    split_chapters: "Split into one file per chapter (needs ffmpeg)",
    network_section: "Network & sign-in",
    browser_cookies_label: "Browser sign-in cookies",
    browser_cookies_hint: "For videos that need sign-in. Pick the browser you're signed in to.",
    or_cookies_file: "Or use a cookies.txt file",
    rate_limit_label: "Speed limit",
    concurrent_fragments_label: "Parallel fragments per video",
    fragments_default: "Default (1 fragment)",
    tools_section: "Tools & updates",
    ytdlp_channel_label: "yt-dlp update channel",
    ytdlp_channel_hint: "Change only if YouTube downloads fail. Nightly builds come out daily.",
    custom_ytdlp_path_label: "Custom yt-dlp path",
    empty_auto_hint: "Empty = auto-detect.",
    custom_ffmpeg_path_label: "Custom ffmpeg path",
    js_runtime_label: "Runtime to use",
    js_disabled_hint: "Off. YouTube videos may miss high-quality formats.",
    js_auto_hint: "Enables high-quality YouTube formats. Leave on Auto.",
    appearance_section: "Appearance",
    theme_label: "Light / dark mode",
    theme_system_hint: "Follows your Windows light/dark setting automatically.",
    ui_scale_label: "Text & button size",
    reduce_motion: "Reduce motion",
    reduce_motion_hint: "Disables slide/fade animations and the loading spinner. The UI switches instantly.",
    show_hide_downloaded: "Show/hide downloaded files",
    app_title: "Download video & audio",
    app_subtitle: "Supports 1,000+ sources",
    ytdlp_missing_label: "yt-dlp: not installed",
    settings_button: "⚙  Settings",
    url_placeholder: "Paste links or type ytsearch5:keywords. One per line",
    fetching: "Fetching…",
    fetch_info: "Get info",
    fetch_info_hint: "Supports channels, playlists, albums and search (ytsearch5:…) · Ctrl+Enter to fetch info",
    hide_notice: "Dismiss notification",
    installing_ffmpeg_banner: "Installing ffmpeg (merges video and audio)…",
    ffmpeg_install_failed_short: "ffmpeg couldn't be installed",
    need_ffmpeg_to_download: "Install ffmpeg to download",
    need_ffmpeg_short: "ffmpeg needed to download",
    retry_install: "Try installing again",
    install_ffmpeg_now: "Install ffmpeg now",
    open_settings: "Open Settings",
    continue_without: "Don't download",
    paste: "Paste",
    copy_word: "Copy",
    cut: "Cut",
    clear_all: "Clear all",
    paste_link: "Paste link",
    import_txt_file: "Import .txt file",
    clear_all_x: "✕  Clear all",
    file_txt_label: ".txt file",
    paste_hover: "Paste from clipboard and fetch info automatically",
    import_hover: "Add links from a .txt file (one per line)",
    input_clear_hover: "Clear the whole input box",
    choose_file: "Choose file…",
    delete_history_title: "Clear download history",
    delete: "Remove",
    url_list_filter: "Link list",
    history_save_failed_plain: "Couldn't save the downloaded list",
    save_file_failed_plain: "Couldn't save the file",
    url_list_too_big: "The list file is too large (max 2 MB)",
    url_list_unreadable: "Couldn't read the link list file",
    no_valid_url_in_file: "The file contains no valid link",
    no_valid_url: "No valid link entered yet",
    preparing_ytdlp_wait: "Preparing yt-dlp. Please wait a few seconds, then try again",
    ytdlp_not_ready_install: "yt-dlp isn't ready. Open Settings and click “Download yt-dlp”",
    custom_ytdlp_unchecked: "The custom yt-dlp path hasn't been checked. Open Settings and click “Check path” first",
    urls_already_in_list: "These links are already in the list",
    list_full_cards_loading: "The list is full and some cards are still downloading. Wait for them to finish, then fetch more",
    ytdlp_not_ready_retry: "yt-dlp isn't ready. Try again in a moment",
    invalid_range: "Invalid range. Example: 2-5 (numbered from 1)",
    list_no_videos: "This list has no videos",
    added_none_from_list: "No videos were added from this list (already present or over the limit)",
    download_failed: "Download failed",
    ffmpeg_needed_merge_mp3: "ffmpeg is needed to merge video or convert audio. Install ffmpeg in Settings",
    ffmpeg_missing_merge: "Video and audio weren't merged because ffmpeg is missing. Install ffmpeg in Settings.",
    result_not_found: "Download finished but no result file was found",
    save_file_temp_replace_failed: "Couldn't save the file: couldn't replace the destination with the temp file",
    dest_same_as_source: "Destination is the same as the source file",
    probe_queue_timeout: "Timed out after 120s waiting to fetch info. Try again later",
    probe_slot_failed: "Couldn't start fetching info. Try again later",
    ytdlp_no_response_120: "yt-dlp didn't respond within 120 seconds",
    ytdlp_bad_json: "Couldn't read yt-dlp's JSON data",
    playlist_single_failed: "This link is a playlist; can't download a single video",
    downloaded_sha_mismatch: "Downloaded file's SHA-256 doesn't match",
    extract_stream_cancelled: "Extraction was cancelled",
    invalid_zip: "Downloaded file is not a valid zip",
    ytdlp_no_version: "yt-dlp returned no version",
    github_unreachable: "Couldn't connect to GitHub",
    github_release_error: "GitHub returned an error while loading release info",
    release_data_invalid: "Invalid release data",
    github_no_version: "GitHub returned no version number",
    file_download_failed_plain: "Couldn't download the file",
    download_stalled_60: "No data received for 60 seconds while downloading",
    download_data_error: "Error while downloading data",
    ytdlp_sha_mismatch_downloaded: "Downloaded yt-dlp's SHA-256 doesn't match",
    ytdlp_downloaded_unrunnable: "Downloaded yt-dlp doesn't run",
    ffmpeg_no_version: "ffmpeg returned no version",
    ffmpeg_server_unreachable: "Couldn't connect to the ffmpeg server",
    ffmpeg_version_data_invalid: "Invalid ffmpeg version data",
    ffmpeg_latest_unreadable: "Couldn't read the latest ffmpeg version",
    ffmpeg_sha_data_invalid: "Invalid ffmpeg SHA-256 data",
    ffmpeg_sha_invalid: "The ffmpeg server returned an invalid SHA-256",
    ffmpeg_lgpl_not_found: "No Windows LGPL ffmpeg build found in the fallback release",
    ffmpeg_downloaded_unrunnable: "Downloaded ffmpeg doesn't run",
    ffmpeg_windows_only_hint: "Automatic ffmpeg install currently supports Windows only. Install ffmpeg manually (https://ffmpeg.org/download.html), then point to it in Settings.",
    js_no_version: "The JS runtime returned no version",
    deno_github_no_version: "GitHub returned no Deno version",
    deno_build_download_failed: "Failed to download the Deno build",
    deno_downloaded_unrunnable: "Downloaded Deno doesn't run",
    deno_asset_not_found: "Deno asset not found in the release",
    app_already_running_notice: "The app appears to be already running (or the temp folder is unusable). Use the open window instead of opening another copy.",
    example_prefix: "E.g.: ",
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lang_serde_roundtrip_and_default() {
        assert_eq!(Lang::default(), Lang::En);
        assert_eq!(serde_json::to_string(&Lang::Vi).unwrap(), "\"vi\"");
        assert_eq!(serde_json::to_string(&Lang::En).unwrap(), "\"en\"");
        assert_eq!(serde_json::from_str::<Lang>("\"vi\"").unwrap(), Lang::Vi);
        assert_eq!(serde_json::from_str::<Lang>("\"en\"").unwrap(), Lang::En);
    }

    #[test]
    fn lang_toggle_and_code() {
        assert_eq!(Lang::En.toggle(), Lang::Vi);
        assert_eq!(Lang::Vi.toggle(), Lang::En);
        assert_eq!(Lang::En.code(), "EN");
        assert_eq!(Lang::Vi.code(), "VI");
        assert_eq!(Lang::En.strings().switch_language, "Switch to Vietnamese");
        assert_eq!(Lang::Vi.strings().switch_language, "Chuyển sang tiếng Anh");
        assert_eq!(Lang::En.strings().example_prefix, "E.g.: ");
        assert_eq!(Lang::Vi.strings().example_prefix, "VD: ");
    }

    #[test]
    fn lang_parameterized_methods_both_languages() {
        assert_eq!(Lang::Vi.selected_of(2, 5), "Đã chọn 2/5");
        assert_eq!(Lang::En.selected_of(2, 5), "Selected 2/5");
        assert_eq!(Lang::Vi.eta_minutes(3), "còn 3 phút");
        assert_eq!(Lang::En.eta_minutes(3), "3 min left");
        assert_eq!(Lang::En.list_status(10, 2, 8, Some(1)), "10 in list · 2 downloading · 8 waiting · 1 error");
        assert_eq!(Lang::En.imported_urls(1), "Imported 1 link from the file");
        assert_eq!(Lang::En.imported_urls(2), "Imported 2 links from the file");
        assert_eq!(Lang::Vi.list_status(10, 2, 8, None), "10 trong danh sách · 2 đang tải · 8 chờ");
        assert_eq!(Lang::En.ffmpeg_queue_suffix(1), " 1 item will download automatically once installed.");
        assert_eq!(Lang::En.ffmpeg_queue_suffix(2), " 2 items will download automatically once installed.");
        assert_eq!(Lang::En.fetched_mixed(1, 1, ""), "Fetched info for 1 video, 1 video failed");
        assert_eq!(Lang::En.fetched_mixed(2, 3, ""), "Fetched info for 2 videos, 3 videos failed");
    }
}