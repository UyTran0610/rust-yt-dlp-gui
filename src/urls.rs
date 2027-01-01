//! Phân tích URL thuần (không phụ thuộc UI) — dùng chung cho GUI và CLI.
//!
//! Tách từ `app.rs` để sửa/test được độc lập: dán link, nhập file, nhận diện
//! playlist và phần văn bản vừa thêm khi gõ.

use std::collections::HashSet;

use crate::download::FormatMode;
use crate::i18n::{Lang, plural_s};
use crate::settings::{AudioFormat, PlaylistMode};

/// Các tiền tố tìm kiếm mà yt-dlp hiểu (không phải URL).
const SEARCH_PREFIXES: [&str; 7] = [
    "ytsearch",
    "ytmsearch",
    "scsearch",
    "bbsearch",
    "itunes",
    "book",
    "generic",
];

/// Dòng này là từ khoá tìm kiếm của yt-dlp hay không.
fn is_search_query(line: &str) -> bool {
    SEARCH_PREFIXES.iter().any(|prefix| {
        line.starts_with(prefix)
            && line[prefix.len()..]
                .chars()
                .next()
                .map(|c| c == ':' || c.is_ascii_digit())
                .unwrap_or(false)
    })
}

/// Tách danh sách mục từ nội dung ô nhập, bỏ trùng lặp.
///
/// Mỗi dòng có thể là một URL, nhiều URL ngăn cách bằng dấu phẩy, hoặc một
/// từ khoá tìm kiếm của yt-dlp (`ytsearch5:…`). Trường hợp tìm kiếm giữ
/// nguyên cả phần truy vấn kể cả khoảng trắng.
pub fn parse_urls(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if is_search_query(line) {
            if seen.insert(line.to_string()) {
                out.push(line.to_string());
            }
            continue;
        }
        for part in line.split_whitespace() {
            // Dấu phẩy cuối token là dấu phân cách ("url1, url2"), không phải
            // một phần của URL — nhưng dấu phẩy trong URL thì giữ nguyên.
            let part = part.trim_end_matches(',');
            let Some(url) = normalize_url(part) else {
                continue;
            };
            if seen.insert(url.clone()) {
                out.push(url);
            }
        }
    }
    out
}

/// Phần văn bản vừa được thêm vào `new` so với `old`, tính theo tiền tố/
/// hậu tố chung dài nhất — so theo byte rồi lùi về biên ký tự (dừng sớm ở
/// ký tự đa byte đầu tiên sẽ biến phần chung thành "phần thêm" ảo chứa cả
/// URL ngay sau chữ có dấu). Xoá ký tự ở bất cứ đâu cho phần thêm rỗng.
pub fn inserted_middle<'a>(old: &str, new: &'a str) -> &'a str {
    let old_b = old.as_bytes();
    let new_b = new.as_bytes();
    let mut prefix = 0;
    while prefix < old_b.len().min(new_b.len()) && old_b[prefix] == new_b[prefix] {
        prefix += 1;
    }
    while prefix > 0 && !(old.is_char_boundary(prefix) && new.is_char_boundary(prefix)) {
        prefix -= 1;
    }
    let mut suffix = 0;
    while suffix < (old_b.len() - prefix).min(new_b.len() - prefix)
        && old_b[old_b.len() - 1 - suffix] == new_b[new_b.len() - 1 - suffix]
    {
        suffix += 1;
    }
    // Đầu của hậu tố chung phải nằm ở biên ký tự của `new`: lùi xuống biên
    // gần nhất (tăng suffix) để không cắt giữa một ký tự đa byte.
    while suffix > 0 && !new.is_char_boundary(new_b.len() - suffix) {
        suffix += 1;
    }
    if prefix + suffix >= new_b.len() {
        return "";
    }
    &new[prefix..new_b.len() - suffix]
}

/// Chuẩn hoá một mảnh nhập thành URL dùng được, hoặc None nếu không phải URL.
///
/// Chấp nhận mọi scheme có `://` (scheme bắt đầu bằng chữ cái) và link
/// magnet. Dạng "www.youtube.com/…" thiếu scheme thì thêm `https://` vào.
pub fn normalize_url(text: &str) -> Option<String> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    if t.starts_with("magnet:") {
        return Some(t.to_string());
    }
    if let Some((scheme, rest)) = t.split_once("://") {
        let mut chars = scheme.chars();
        let ok_scheme = chars.next().is_some_and(|c| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '-' || c == '.');
        return (ok_scheme && !rest.is_empty()).then(|| t.to_string());
    }
    if t.starts_with("www.") && t.len() > 4 {
        return Some(format!("https://{t}"));
    }
    None
}

/// Phần văn bản vừa thêm khi dán có chứa mục nào `parse_urls` chấp nhận
/// không (URL, `www.`, magnet, `ytsearch...`) — gõ tay từng ký tự thì mỗi
/// lần thêm chỉ là một ký tự, không qua được hàm này.
pub fn added_has_url(added: &str) -> bool {
    // Dừng ở mục đầu tiên khớp thay vì parse+clone toàn bộ đoạn vừa dán.
    for line in added.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if is_search_query(line) {
            return true;
        }
        if line
            .split_whitespace()
            .any(|part| normalize_url(part.trim_end_matches(',')).is_some())
        {
            return true;
        }
    }
    false
}

/// Đọc khoảng phạm vi "2-5" (đánh số từ 1) → (start, end) không bao gồm end.
pub fn parse_range(text: &str, len: usize) -> Option<(usize, usize)> {
    let text = text.trim();
    if text.is_empty() || len == 0 {
        return None;
    }
    let (a, b) = match text.split_once('-') {
        Some((a, b)) => (a.trim().parse::<usize>().ok()?, b.trim().parse::<usize>().ok()?),
        None => {
            let n = text.parse::<usize>().ok()?;
            (n, n)
        }
    };
    if a == 0 || b == 0 {
        return None;
    }
    // Đầu vượt quá danh sách là sai — không được âm thầm lấy thẻ cuối.
    if a > len {
        return None;
    }
    let start = a.min(len);
    let end = b.min(len);
    if start == 0 || start > end {
        return None;
    }
    Some((start - 1, end))
}

/// URL có chứa mã video không (`watch?v=…`, `/shorts/…`, `/live/…`).
pub fn has_video_id(url: &str) -> bool {
    // Link rút gọn youtu.be/<id>: đoạn đầu của path chính là mã video.
    if let Some((_, rest)) = url.split_once("://") {
        let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
        let first = path.split(['?', '#']).next().unwrap_or("");
        if host.eq_ignore_ascii_case("youtu.be") && !first.is_empty() {
            return true;
        }
    }
    let lower = url.to_ascii_lowercase();
    if lower.contains("/shorts/") || lower.contains("/live/") || lower.contains("/embed/") {
        return true;
    }
    match url.split_once('?') {
        Some((_, query)) => query.split('&').any(|pair| {
            pair.split_once('=')
                .map(|(key, value)| key.eq_ignore_ascii_case("v") && !value.is_empty())
                .unwrap_or(false)
        }),
        None => false,
    }
}

/// Theo chế độ playlist, URL này cần lấy đúng một video hay bung toàn bộ.
pub fn wants_single_video(url: &str, mode: PlaylistMode) -> bool {
    match mode {
        PlaylistMode::Single => true,
        PlaylistMode::Full => false,
        // "Tự động": URL có mã video → lấy đúng video đó; còn lại (kênh,
        // album, playlist thuần) → bung toàn bộ danh sách.
        PlaylistMode::Auto => has_video_id(url),
    }
}

/// Chế độ "Tự động" gặp link vừa có mã video vừa có playlist
/// (`watch?v=…&list=…`): lấy một video, nhưng nên hỏi có lấy cả danh sách không.
pub fn should_offer_playlist(url: &str, mode: PlaylistMode) -> bool {
    mode == PlaylistMode::Auto
        && has_video_id(url)
        && url.split_once('?').is_some_and(|(_, query)| {
            let query = query.split('#').next().unwrap_or_default();
            query.split('&').any(|pair| {
                pair.split_once('=').is_some_and(|(key, value)| {
                    key == "list" && !value.is_empty()
                })
            })
        })
}

/// Nhãn nút tải hàng loạt theo chế độ đang chọn.
pub fn batch_download_label(mode: FormatMode, audio: AudioFormat, count: usize, lang: Lang) -> String {
    let s = plural_s(&count.to_string());
    match (mode, lang) {
        (FormatMode::Video, Lang::Vi) => format!("⬇  Tải {count} video đã chọn"),
        (FormatMode::Video, Lang::En) => format!("⬇  Download {count} selected video{s}"),
        (FormatMode::Audio, Lang::Vi) => format!(
            "⬇  Tải âm thanh {} ({count} mục đã chọn)",
            audio.short_label(lang)
        ),
        (FormatMode::Audio, Lang::En) => format!(
            "⬇  Download audio {} ({count} selected)",
            audio.short_label(lang)
        ),
    }
}

/// Giải mã nội dung file .txt nhập vào: UTF-16 khi có BOM, UTF-8 (bỏ BOM)
/// nếu không thì lossy. File UTF-8 BOM (PowerShell `-Encoding UTF8`) làm
/// mất URL đầu nếu giữ lại `\u{feff}`; file UTF-16 (`>` redirect) không
/// đọc nổi bằng `read_to_string`.
pub fn decode_import_text(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        decode_utf16(rest, true)
    } else if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        decode_utf16(rest, false)
    } else if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8_lossy(rest).into_owned()
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

fn decode_utf16(bytes: &[u8], little_endian: bool) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            if little_endian {
                u16::from_le_bytes([pair[0], pair[1]])
            } else {
                u16::from_be_bytes([pair[0], pair[1]])
            }
        })
        .collect();
    char::decode_utf16(units)
        .map(|r| r.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_urls_splits_on_whitespace_and_comma() {
        let urls = parse_urls("https://a.com/x, https://b.com/y\nhttps://c.com/z");
        assert_eq!(urls.len(), 3);
        assert_eq!(urls[0], "https://a.com/x");
        assert_eq!(urls[1], "https://b.com/y");
        assert_eq!(urls[2], "https://c.com/z");
    }

    #[test]
    fn parse_urls_keeps_commas_inside_url() {
        let urls = parse_urls("https://a.com/watch?ids=1,2,3");
        assert_eq!(urls, vec!["https://a.com/watch?ids=1,2,3".to_string()]);
    }

    #[test]
    fn parse_urls_removes_duplicates_and_ignores_junk() {
        let urls = parse_urls("https://a.com https://a.com không phải url");
        assert_eq!(urls, vec!["https://a.com".to_string()]);
    }

    #[test]
    fn parse_urls_ignores_empty_input() {
        assert!(parse_urls("").is_empty());
        assert!(parse_urls("   \n ").is_empty());
    }

    #[test]
    fn parse_urls_keeps_search_queries_with_spaces() {
        let urls = parse_urls("ytsearch5:bài hát hay nhất\nhttps://a.com/x");
        assert_eq!(urls.len(), 2);
        assert_eq!(urls[0], "ytsearch5:bài hát hay nhất");
        assert_eq!(urls[1], "https://a.com/x");
    }

    #[test]
    fn parse_urls_recognises_other_search_prefixes() {
        assert!(is_search_query("ytsearch:abc"));
        assert!(is_search_query("ytsearch10:abc"));
        assert!(is_search_query("scsearch:abc"));
        assert!(is_search_query("ytmsearch:abc"));
        assert!(!is_search_query("https://a.com/x"));
        assert!(!is_search_query("ytdlp"));
        assert!(!is_search_query("bookworm"));
    }

    #[test]
    fn parse_urls_keeps_magnet_and_other_schemes() {
        let magnet = "magnet:?xt=urn:btih:abc123";
        assert_eq!(parse_urls(magnet), vec![magnet.to_string()]);
        assert_eq!(
            parse_urls("rtmp://a.com/live"),
            vec!["rtmp://a.com/live".to_string()]
        );
        assert_eq!(
            parse_urls("www.a.com/x"),
            vec!["https://www.a.com/x".to_string()]
        );
        assert!(parse_urls("không phải url").is_empty());
    }

    #[test]
    fn parse_urls_rejects_schemes_not_starting_with_a_letter() {
        // Scheme bắt đầu bằng `-`/số sẽ bị đọc thành tuỳ chọn yt-dlp.
        assert!(parse_urls("-ofoo://x").is_empty());
        assert!(parse_urls("1https://a.com/x").is_empty());
        assert_eq!(normalize_url("https://a.com/x"), Some("https://a.com/x".into()));
    }

    #[test]
    fn added_has_url_recognises_pasted_forms() {
        assert!(added_has_url("\nhttps://a.com/x"));
        assert!(added_has_url("www.youtube.com/watch?v=x"));
        assert!(added_has_url("magnet:?xt=urn:btih:abc"));
        assert!(added_has_url("ytsearch5:bai hat"));
        assert!(!added_has_url("h"));
        assert!(!added_has_url(""));
    }

    #[test]
    fn parse_range_reads_one_based_ranges() {
        assert_eq!(parse_range("2-5", 10), Some((1, 5)));
        assert_eq!(parse_range("3", 10), Some((2, 3)));
        assert_eq!(parse_range("0-2", 10), None);
        assert_eq!(parse_range("5-2", 10), None);
        assert_eq!(parse_range("abc", 10), None);
        assert_eq!(parse_range("", 10), None);
        assert_eq!(parse_range("8-20", 10), Some((7, 10)));
    }

    #[test]
    fn parse_range_rejects_start_past_the_end() {
        assert_eq!(parse_range("20-30", 5), None);
        assert_eq!(parse_range("6", 5), None);
        assert_eq!(parse_range("3-30", 5), Some((2, 5)));
    }

    #[test]
    fn watch_urls_are_detected_as_single_video() {
        assert!(has_video_id("https://www.youtube.com/watch?v=jNQXAC9IVRw"));
        assert!(has_video_id(
            "https://www.youtube.com/watch?v=jNQXAC9IVRw&list=PLabc"
        ));
        assert!(has_video_id("https://www.youtube.com/shorts/abcdef"));
        assert!(has_video_id("https://youtu.be/jNQXAC9IVRw"));
        assert!(has_video_id("https://youtu.be/jNQXAC9IVRw?list=PLabc"));
        assert!(!has_video_id("https://youtu.be/"));
        assert!(has_video_id("https://www.youtube.com/live/abcdef"));
        assert!(!has_video_id("https://www.youtube.com/@ten/videos"));
        assert!(!has_video_id(
            "https://www.youtube.com/playlist?list=PLabc"
        ));
        assert!(!has_video_id("https://vimeo.com/12345"));
    }

    #[test]
    fn playlist_mode_decides_what_to_expand() {
        let watch = "https://www.youtube.com/watch?v=jNQXAC9IVRw&list=PLabc";
        let channel = "https://www.youtube.com/@ten/videos";
        assert!(wants_single_video(watch, PlaylistMode::Auto));
        assert!(!wants_single_video(channel, PlaylistMode::Auto));
        assert!(wants_single_video(channel, PlaylistMode::Single));
        assert!(!wants_single_video(watch, PlaylistMode::Full));
    }

    #[test]
    fn playlist_is_offered_only_for_video_links_with_a_list_in_auto_mode() {
        let url = "https://www.youtube.com/watch?v=abc&list=PLx";
        assert!(should_offer_playlist(url, PlaylistMode::Auto));
        assert!(!should_offer_playlist(url, PlaylistMode::Single));
        assert!(!should_offer_playlist(url, PlaylistMode::Full));
        for other in [
            "https://www.youtube.com/watch?v=abc",
            "https://www.youtube.com/watch?v=abc&list=",
            "https://www.youtube.com/playlist?list=PLx",
        ] {
            assert!(!should_offer_playlist(other, PlaylistMode::Auto), "{other}");
        }
    }

    #[test]
    fn batch_label_follows_the_selected_mode() {
        assert_eq!(
            batch_download_label(FormatMode::Video, AudioFormat::Mp3, 5, Lang::Vi),
            "⬇  Tải 5 video đã chọn"
        );
        assert_eq!(
            batch_download_label(FormatMode::Audio, AudioFormat::Mp3, 5, Lang::Vi),
            "⬇  Tải âm thanh MP3 (5 mục đã chọn)"
        );
        assert_eq!(
            batch_download_label(FormatMode::Video, AudioFormat::Mp3, 5, Lang::En),
            "⬇  Download 5 selected videos"
        );
        assert_eq!(
            batch_download_label(FormatMode::Audio, AudioFormat::Mp3, 5, Lang::En),
            "⬇  Download audio MP3 (5 selected)"
        );
        assert_eq!(
            batch_download_label(FormatMode::Video, AudioFormat::Mp3, 1, Lang::En),
            "⬇  Download 1 selected video"
        );
    }

    #[test]
    fn inserted_middle_only_returns_added_text() {
        assert_eq!(
            inserted_middle("https://a.com/1", "https://a.com/1\nhttps://b.com/2"),
            "\nhttps://b.com/2"
        );
        assert_eq!(inserted_middle("https://a.com/1", "ttps://a.com/1"), "");
        assert_eq!(inserted_middle("https://a.com/xyz", "https://a.com/xz"), "");
        assert_eq!(
            inserted_middle("https://a.com/1\nhttps://b.com/2", "https://b.com/2"),
            ""
        );
        assert_eq!(inserted_middle("https://a.com/x", "https://a.com/xy"), "y");
        assert_eq!(
            inserted_middle("abc XYZ def", "abc https://b.com/2 def"),
            "https://b.com/2"
        );
        assert!(inserted_middle("tiếng ", "tiếng https://b.com/2").contains("://"));
        assert!(inserted_middle("aếx", "aế").len() < 8);
    }

    #[test]
    fn inserted_middle_backspace_after_accented_text_is_not_a_paste() {
        // Xoá ký tự cuối sau chữ có dấu: không có phần thêm nào. Bản cũ dừng
        // tiền tố ở ký tự đa byte đầu tiên nên "phần thêm" chứa cả URL phía sau.
        let added = inserted_middle("bài https://a.com/x", "bài https://a.com/");
        assert_eq!(added, "");
        assert!(!added.contains("://"));
        // Gõ thêm một ký tự thường ngay sau chữ có dấu cũng không phải dán URL.
        assert_eq!(inserted_middle("tiếng a", "tiếng ab"), "b");
    }

    #[test]
    fn import_text_decodes_boms_and_utf16() {
        // UTF-8 BOM: URL đầu tiên không được dính ký tự BOM.
        let mut utf8 = vec![0xEF, 0xBB, 0xBF];
        utf8.extend_from_slice("https://a.com/x\n".as_bytes());
        assert!(decode_import_text(&utf8).starts_with("https://"));
        // UTF-16 LE/BE với BOM (redirect `>` của PowerShell).
        let le: Vec<u8> = "https://a.com/x"
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        let mut le_bom = vec![0xFF, 0xFE];
        le_bom.extend_from_slice(&le);
        assert_eq!(decode_import_text(&le_bom), "https://a.com/x");
        let be: Vec<u8> = "https://a.com/x"
            .encode_utf16()
            .flat_map(|u| u.to_be_bytes())
            .collect();
        let mut be_bom = vec![0xFE, 0xFF];
        be_bom.extend_from_slice(&be);
        assert_eq!(decode_import_text(&be_bom), "https://a.com/x");
        // Không BOM, byte hỏng → lossy thay vì lỗi.
        assert_eq!(decode_import_text(b"https://a.com/\xFF"), "https://a.com/\u{fffd}");
    }
}
