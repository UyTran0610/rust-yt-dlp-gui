//! Lịch sử tải: các file đã tải xong (panel "Đã tải"), lưu trong `history.json`
//! cạnh `settings.json`. Khác với `download-archive.txt` của yt-dlp.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::i18n::Lang;
use crate::paths;

/// Giới hạn số mục giữ lại: file và panel không phình mãi theo năm tháng.
pub const MAX_HISTORY_ITEMS: usize = 2000;

/// Một file đã tải xong.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DownloadedItem {
    /// Đường dẫn file — cũng là khoá nhận diện của mục.
    pub path: PathBuf,
    pub title: String,
    /// Link nguồn, dùng để tải lại hoặc chép.
    pub url: String,
    /// URL ảnh thu nhỏ (rỗng nếu không có).
    #[serde(default)]
    pub thumbnail: String,
    #[serde(default)]
    pub audio: bool,
    #[serde(default)]
    pub size_bytes: u64,
    /// Thời điểm tải xong (giây kể từ Unix epoch).
    #[serde(default)]
    pub finished_at: u64,
}

impl DownloadedItem {
    /// Tên file (không kèm thư mục).
    pub fn file_name(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default()
    }

    /// Nhãn định dạng lấy từ đuôi file, ví dụ `MP4`.
    pub fn format_label(&self) -> String {
        self.path
            .extension()
            .map(|e| e.to_string_lossy().to_uppercase())
            .unwrap_or_default()
    }

    /// Khớp ô tìm kiếm: theo tiêu đề hoặc tên file, không phân biệt hoa
    /// thường và không cần gõ dấu tiếng Việt.
    pub fn matches(&self, query: &str) -> bool {
        let query = query.trim();
        if query.is_empty() {
            return true;
        }
        let query = fold_vietnamese(query);
        fold_vietnamese(&self.title).contains(&query)
            || fold_vietnamese(&self.file_name()).contains(&query)
    }
}

/// Bỏ dấu tiếng Việt: người dùng gõ "ca phe" phải tìm thấy "Cà Phê Sáng".
fn fold_vietnamese(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'á' | 'ả' | 'ã' | 'ạ' | 'â' | 'ầ' | 'ấ' | 'ẩ' | 'ẫ' | 'ậ' | 'ă' | 'ằ' | 'ắ'
            | 'ẳ' | 'ẵ' | 'ặ' => 'a',
            'đ' => 'd',
            'è' | 'é' | 'ẻ' | 'ẽ' | 'ẹ' | 'ê' | 'ề' | 'ế' | 'ể' | 'ễ' | 'ệ' => 'e',
            'ì' | 'í' | 'ỉ' | 'ĩ' | 'ị' => 'i',
            'ò' | 'ó' | 'ỏ' | 'õ' | 'ọ' | 'ô' | 'ồ' | 'ố' | 'ổ' | 'ỗ' | 'ộ' | 'ơ' | 'ờ' | 'ớ'
            | 'ở' | 'ỡ' | 'ợ' => 'o',
            'ù' | 'ú' | 'ủ' | 'ũ' | 'ụ' | 'ư' | 'ừ' | 'ứ' | 'ử' | 'ữ' | 'ự' => 'u',
            'ỳ' | 'ý' | 'ỷ' | 'ỹ' | 'ỵ' => 'y',
            c => c,
        })
        .collect()
}

/// Toàn bộ danh sách đã tải, mục mới nhất đứng đầu.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct History {
    #[serde(default)]
    pub items: Vec<DownloadedItem>,
}

impl History {
    pub fn file() -> PathBuf {
        paths::settings_file().with_file_name("history.json")
    }

    /// Đọc danh sách. Chưa có file → danh sách rỗng; file hỏng → đổi tên thành
    /// `.bak` rồi trả danh sách rỗng; lỗi đọc khác → `Err` (không được ghi đè).
    pub fn load_from(path: &Path) -> Result<Self> {
        let Some(text) = paths::read_json_text(path)? else {
            return Ok(Self::default());
        };
        // Cứu từng mục: một mục hỏng (thiếu `url`) không được xoá cả danh sách,
        // khác `load_json_or_default` cũ vốn hỏng một mục là hỏng toàn bộ.
        let value: serde_json::Value = match serde_json::from_str(&text) {
            Ok(value) => value,
            Err(_) => {
                std::fs::rename(path, path.with_extension("json.bak"))?;
                return Ok(Self::default());
            }
        };
        match value.get("items").and_then(|v| v.as_array()) {
            Some(items) => {
                let mut kept: Vec<DownloadedItem> = items
                    .iter()
                    .filter_map(|item| serde_json::from_value(item.clone()).ok())
                    .collect();
                kept.truncate(MAX_HISTORY_ITEMS);
                Ok(Self { items: kept })
            }
            None => {
                std::fs::rename(path, path.with_extension("json.bak"))?;
                Ok(Self::default())
            }
        }
    }

    fn save_to(&self, path: &Path) -> Result<()> {
        // Ghi lại toàn bộ mỗi đợt hoàn tất: JSON gọn một dòng thay vì định
        // dạng đẹp để file (tối đa 2.000 mục) nhỏ hơn mỗi lượt ghi.
        let text = serde_json::to_string(self)?;
        paths::write_file_atomic(path, text.as_bytes())?;
        Ok(())
    }

    /// Đọc lại file → áp thay đổi → ghi. Đọc lại trước khi ghi để hai cửa sổ
    /// app mở cùng lúc không xoá mất mục của nhau.
    ///
    /// Đọc lỗi thì không đổi bản trong bộ nhớ: lần lưu sau đọc lại file và
    /// sẽ ghi đè `self`, nên đổi ở đây chỉ tạo mục "ma" rồi biến mất.
    pub fn update(&mut self, path: &Path, change: impl FnOnce(&mut Self)) -> Result<()> {
        let mut stored = Self::load_from(path)?;
        change(&mut stored);
        stored.save_to(path)?;
        *self = stored;
        Ok(())
    }

    /// Thêm vào đầu danh sách; file trùng đường dẫn thì thay mục cũ.
    pub fn add(&mut self, item: DownloadedItem) {
        self.remove(&item.path);
        self.items.insert(0, item);
        self.items.truncate(MAX_HISTORY_ITEMS);
    }

    /// Bỏ khỏi danh sách (không đụng tới file trên máy).
    pub fn remove(&mut self, path: &Path) {
        self.items.retain(|i| i.path != path);
    }
}

pub fn age_label(now: u64, then: u64, lang: Lang) -> String {
    // Mục lịch sử cũ chưa có `finished_at`: đừng hiện "700000 ngày trước".
    if then == 0 {
        return String::new();
    }
    let seconds = now.saturating_sub(then);
    match (lang, seconds) {
        (_, 0..=59) => match lang {
            Lang::Vi => "vừa xong".to_string(),
            Lang::En => "just now".to_string(),
        },
        (Lang::Vi, 60..=3599) => format!("{} phút trước", seconds / 60),
        (Lang::En, 60..=3599) => format!("{} min ago", seconds / 60),
        (Lang::Vi, 3600..=86_399) => format!("{} giờ trước", seconds / 3600),
        (Lang::En, 3600..=86_399) => format!("{} h ago", seconds / 3600),
        (Lang::Vi, _) => format!("{} ngày trước", seconds / 86_400),
        (Lang::En, _) => format!("{} d ago", seconds / 86_400),
    }
}

/// Giờ hiện tại (giây kể từ Unix epoch).
pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn open_file(path: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Bọc ngoặc kép thủ công: explorer hiểu sai đường dẫn có dấu phẩy nếu
        // không được bọc. Tên file Windows không thể chứa dấu ngoặc kép.
        let quoted = format!("\"{}\"", path.to_string_lossy().replace('/', "\\"));
        std::process::Command::new("explorer")
            .raw_arg(quoted)
            .spawn()?;
    }
    #[cfg(not(windows))]
    {
        let program = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        let mut child = std::process::Command::new(program).arg(path).spawn()?;
        // Chờ ở luồng riêng để không để lại tiến trình zombie.
        std::thread::spawn(move || child.wait());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(path: &str, title: &str) -> DownloadedItem {
        DownloadedItem {
            path: PathBuf::from(path),
            title: title.into(),
            url: "https://a.com/x".into(),
            thumbnail: String::new(),
            audio: false,
            size_bytes: 10,
            finished_at: 100,
        }
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-history-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn newest_first_and_same_path_is_replaced() {
        let mut history = History::default();
        history.add(item("a.mp4", "A"));
        history.add(item("b.mp4", "B"));
        history.add(item("a.mp4", "A mới"));
        let titles: Vec<&str> = history.items.iter().map(|i| i.title.as_str()).collect();
        assert_eq!(titles, ["A mới", "B"]);
    }

    #[test]
    fn update_keeps_entries_written_by_another_window() {
        let dir = temp_dir("merge");
        let path = dir.join("history.json");
        let (mut first, mut second) = (History::default(), History::default());
        first.update(&path, |l| l.add(item("a.mp4", "A"))).unwrap();
        second.update(&path, |l| l.add(item("b.mp4", "B"))).unwrap();
        assert_eq!(History::load_from(&path).unwrap().items.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_file_is_kept_as_bak() {
        let dir = temp_dir("corrupt");
        let path = dir.join("history.json");
        std::fs::write(&path, "{ hỏng").unwrap();
        assert!(History::load_from(&path).unwrap().items.is_empty());
        assert!(dir.join("history.json.bak").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn one_bad_item_keeps_good_items() {
        let dir = temp_dir("one-bad");
        let path = dir.join("history.json");
        std::fs::write(
            &path,
            "{\"items\":[{\"path\":\"a.mp4\",\"title\":\"A\",\"url\":\"https://a.com/x\"},{\"path\":\"b.mp4\",\"title\":\"B\"},{\"path\":\"c.mp4\",\"title\":\"C\",\"url\":\"https://c.com/y\"}]}",
        )
        .unwrap();
        let history = History::load_from(&path).unwrap();
        assert_eq!(history.items.len(), 2);
        assert_eq!(history.items[0].title, "A");
        assert_eq!(history.items[1].title, "C");
        assert!(!dir.join("history.json.bak").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bom_prefixed_history_loads_items() {
        // BOM từ PowerShell 5.1 không được làm mất cả danh sách đã tải.
        let dir = temp_dir("bom");
        let path = dir.join("history.json");
        std::fs::write(
            &path,
            "\u{feff}{\"items\":[{\"path\":\"a.mp4\",\"title\":\"A\",\"url\":\"https://a.com/x\"}]}",
        )
        .unwrap();
        let history = History::load_from(&path).unwrap();
        assert_eq!(history.items.len(), 1);
        assert_eq!(history.items[0].title, "A");
        assert!(path.is_file(), "file còn lành phải giữ nguyên");
        assert!(!dir.join("history.json.bak").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn history_saves_compact_json() {
        // Ghi lặp toàn file mỗi đợt: bỏ định dạng đẹp để file nhỏ hơn.
        let dir = temp_dir("compact");
        let path = dir.join("history.json");
        let mut history = History::default();
        history.add(item("a.mp4", "A"));
        history.save_to(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains('\n'), "history phải lưu JSON gọn một dòng: {text}");
        assert_eq!(History::load_from(&path).unwrap().items.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn history_is_capped_at_newest_items() {
        let mut history = History::default();
        for i in 0..(MAX_HISTORY_ITEMS + 5) {
            history.add(item(&format!("f{i}.mp4"), "x"));
        }
        assert_eq!(history.items.len(), MAX_HISTORY_ITEMS);
        assert_eq!(history.items[0].path, PathBuf::from("f2004.mp4"));
    }

    #[test]
    fn search_and_labels() {
        let it = item("dir/Bài Hát Hay.mp3", "Bài Hát Hay");
        assert!(it.matches("  hát "));
        assert!(it.matches("bai hat"));
        assert!(it.matches("BAI HAT"));
        assert!(!it.matches("phim"));
        // File thật giữ dấu: gõ không dấu vẫn phải tìm thấy.
        let accented = item("dir/Cà Phê Sáng [abc].mp4", "Cà Phê Sáng");
        assert!(accented.matches("ca phe"));
        assert!(accented.matches("cà phê"));
        assert_eq!(it.format_label(), "MP3");
        assert_eq!(age_label(100, 90, Lang::Vi), "vừa xong");
        assert_eq!(age_label(1000, 100, Lang::Vi), "15 phút trước");
        assert_eq!(age_label(7300, 100, Lang::Vi), "2 giờ trước");
        assert_eq!(age_label(200_000, 100, Lang::Vi), "2 ngày trước");
        assert_eq!(age_label(200_000, 0, Lang::Vi), "");
        assert_eq!(age_label(1000, 100, Lang::En), "15 min ago");
    }
}
