//! Đường dẫn thư mục, tên file và tiện ích mở file explorer.

use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

pub const APP_NAME: &str = "rust-yt-dlp-gui";
pub const APP_TITLE: &str = "Rust yt-dlp GUI";

/// Thư mục chứa file .exe của app — nền tảng của chế độ portable.
fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
}

/// Mặc định là thư mục cạnh file .exe: copy nguyên thư mục app sang máy khác
/// là chạy được ngay, không cần cài đặt (portable hoàn toàn). Chỉ khi thư mục đó
/// không ghi được — ví dụ app nằm trong `Program Files` — mới lùi về
/// `%APPDATA%\rust-yt-dlp-gui`.
pub fn app_data_dir() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        if let Some(dir) = exe_dir() {
            if is_writable(&dir) {
                return dir;
            }
        }
        dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(APP_NAME)
    })
    .clone()
}

pub fn tools_dir() -> PathBuf {
    app_data_dir().join("tools")
}

pub fn tmp_dir() -> PathBuf {
    app_data_dir().join("tmp")
}

/// Tách theo pid để hai bản app chạy cùng lúc không xoá file của nhau.
pub fn session_tmp_dir() -> PathBuf {
    tmp_dir().join(std::process::id().to_string())
}

/// Phần gốc ổ đĩa của đường dẫn (chữ hoa để `c:` và `C:` bằng nhau).
fn volume_key(path: &Path) -> String {
    let mut key = String::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => {
                key.push_str(&prefix.as_os_str().to_string_lossy().to_uppercase())
            }
            Component::RootDir => key.push_str(&component.as_os_str().to_string_lossy()),
            _ => break,
        }
    }
    key
}

/// Hai đường dẫn có cùng ổ (rename giữa chúng không phải chép lại toàn bộ file).
pub fn same_volume(a: &Path, b: &Path) -> bool {
    volume_key(a) == volume_key(b)
}

/// Gốc thư mục tạm cho các job ghi vào `output_dir`: cùng ổ với app thì cạnh
/// exe như cũ; khác ổ thì nằm trong thư mục lưu để đổi tên ra đích không
/// thành chép lại hàng GB. Thư mục tạm của thư mục lưu cũ (đã đổi nơi lưu)
/// không được dọn ở lần mở sau — chỉ còn thư mục ẩn rỗng/thư mục phiên chết.
pub fn tmp_root_for(output_dir: &Path) -> PathBuf {
    if same_volume(output_dir, &app_data_dir()) {
        tmp_dir()
    } else {
        output_dir.join(".yt-dlp-gui-tmp")
    }
}

/// Thư mục tạm riêng của tiến trình này trong gốc tạm của `output_dir`.
pub fn session_tmp_dir_for(output_dir: &Path) -> PathBuf {
    tmp_root_for(output_dir).join(std::process::id().to_string())
}



/// Giữ khoá thư mục tạm của phiên này suốt vòng đời app.
///
/// Khi app bị tắt đột ngột, khoá vẫn còn trên đĩa nhưng không ai giữ nữa —
/// đó là cách phân biệt "phiên còn sống" với "phiên đã chết".
pub struct SessionLock {
    _file: std::fs::File,
    /// Khoá chung cho toàn bộ tiến trình (một bản GUI duy nhất được chạy).
    /// Hai bản app cùng lúc sẽ tranh nhau file tạm cài công cụ và
    /// `settings.json.tmp` dùng tên cố định nên phải chặn từ đầu.
    /// CLI kiểm tra chỉ giữ khoá phiên (`None` ở đây): GUI vẫn mở được nhưng
    /// lúc dọn phiên chết sẽ thấy CLI còn sống và không xoá thư mục tạm của CLI.
    _instance: Option<std::fs::File>,
    /// Khoá phiên trong gốc tạm của thư mục lưu khác ổ (xem `lock_output`).
    /// Giữ mọi khoá tới cuối phiên: đổi thư mục lưu không thả khoá cũ.
    _output: Vec<std::fs::File>,
}

impl SessionLock {
    /// Mở file khoá không chia sẻ (Windows) — thất bại nghĩa là phiên khác đang giữ.
    fn open(path: &Path) -> std::io::Result<std::fs::File> {
        let mut opts = std::fs::OpenOptions::new();
        opts.read(true).write(true).create(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            opts.share_mode(0);
        }
        opts.open(path)
    }

    /// Mở file khoá không chia sẻ để giữ suốt một thao tác dài (cài công cụ):
    /// tiến trình thứ hai mở cùng file sẽ lỗi. File chỉ là dấu khoá, rỗng.
    pub fn try_lock(path: &Path) -> std::io::Result<std::fs::File> {
        Self::open(path)
    }

    /// Tạo thư mục tạm của phiên này và giữ cả khoá phiên lẫn khoá chung
    /// toàn tiến trình. Trên Windows `share_mode(0)` làm khoá chung chỉ mở
    /// được một lần; các hệ điều hành khác không cưỡng chế được bằng std —
    /// chấp nhận chạy nhiều bản ở đó (app chính thức là Windows).
    pub fn start() -> std::io::Result<Self> {
        let dir = session_tmp_dir();
        std::fs::create_dir_all(&dir)?;
        let file = Self::open(&dir.join(".lock"))?;
        let instance = Self::open(&tmp_dir().join(".instance.lock"))?;
        Ok(Self {
            _file: file,
            _instance: Some(instance),
            _output: Vec::new(),
        })
    }

    /// Chỉ giữ khoá phiên của tiến trình này, không chặn bản GUI khác mở.
    pub fn session_only() -> std::io::Result<Self> {
        Self::session_only_in(&session_tmp_dir())
    }

    fn session_only_in(dir: &Path) -> std::io::Result<Self> {
        std::fs::create_dir_all(dir)?;
        Ok(Self {
            _file: Self::open(&dir.join(".lock"))?,
            _instance: None,
            _output: Vec::new(),
        })
    }

    /// Giữ thêm khoá phiên ở gốc tạm của thư mục lưu suốt vòng đời phiên.
    /// Mỗi lần đổi thư mục lưu giữ thêm một khoá, không thay khoá cũ:
    /// lượt dọn nền của gốc cũ phải vẫn thấy phiên này sống, nếu không sẽ
    /// xoá trúng job đang tải vào thư mục lưu cũ. Thất bại thì bỏ qua:
    /// cùng ổ với app thì khoá phiên chính đã giữ file `.lock` này rồi.
    pub fn lock_output(&mut self, output_dir: &Path) {
        self.lock_output_in(&session_tmp_dir_for(output_dir));
    }

    fn lock_output_in(&mut self, dir: &Path) {
        if std::fs::create_dir_all(dir).is_ok() {
            if let Ok(file) = Self::open(&dir.join(".lock")) {
                self._output.push(file);
            }
        }
    }

    fn is_alive(dir: &Path) -> bool {
        #[cfg(windows)]
        {
            // Không có `.lock` thì không dò: mở với create(true) sẽ tự tạo
            // file trong thư mục lạ chỉ để kiểm tra.
            dir.join(".lock").exists() && Self::open(&dir.join(".lock")).is_err()
        }
        #[cfg(not(windows))]
        {
            // Không phải Windows không cưỡng chế được khoá file, nên khoá
            // tồn tại mãi sau khi app bị giết: hỏi thẳng pid ghi trong tên
            // thư mục. Tên không phải pid (thư mục lạ) → giữ cách cũ.
            dir.file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.parse::<u32>().ok())
                .map_or_else(|| dir.join(".lock").exists(), pid_alive)
        }
    }
}

#[cfg(not(windows))]
fn pid_alive(pid: u32) -> bool {
    extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    // Signal 0 chỉ kiểm tra tiến trình còn tồn tại, không gửi gì.
    if unsafe { kill(pid as i32, 0) } == 0 {
        return true;
    }
    // EPERM (mã 1): tiến trình của người dùng khác vẫn đang sống.
    std::io::Error::last_os_error().raw_os_error() == Some(1)
}

/// Dọn phiên chết ở gốc tạm cạnh exe và, khi khác ổ, gốc tạm trong thư
/// mục lưu của `output_dir`.
pub fn clear_dead_sessions_for(output_dir: &Path) {
    let mut roots = vec![tmp_dir()];
    let output_root = tmp_root_for(output_dir);
    if output_root != roots[0] {
        roots.push(output_root);
    }
    for root in &roots {
        clear_dead_sessions_in(root);
    }
}

fn clear_dead_sessions_in(root: &Path) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    // Chụp danh sách trước: cất file vào recovered ngay trong vòng lặp sẽ
    // thêm mục mới vào thư mục đang duyệt.
    let paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    for path in paths {
        // Thư mục recovered giữ file tải xong chờ người dùng tìm lại:
        // không dọn như phiên đã chết, nhưng file quá cũ (người dùng đã bỏ
        // cuộc từ lâu) thì dọn để thư mục này không phình vô hạn.
        if path.file_name().is_some_and(|n| n == "recovered") {
            prune_recovered(&path);
            // Rỗng rồi thì bỏ luôn để gốc rỗng dưới đây dọn được.
            let _ = std::fs::remove_dir(&path);
            continue;
        }
        // Thư mục resume giữ file dở dang theo khoá URL+format để tải lại
        // nối tiếp: không dọn như phiên chết, chỉ bỏ khi quá cũ.
        if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("resume-"))
        {
            if resume_dir_expired(&path) {
                let _ = std::fs::remove_dir_all(&path);
            }
            continue;
        }
        // Chỉ thư mục phiên thật (đặt tên theo pid, xem `session_tmp_dir`)
        // mới bị dọn: thư mục lạ trong gốc tạm không phải của app này.
        let is_session = path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
        if !path.is_dir() || !is_session || SessionLock::is_alive(&path) {
            continue;
        }
        // Phiên chết giữa lúc chuyển file đã tải xong sang thư mục lưu
        // (copy khác ổ): file đích ở thư mục tạm vẫn hoàn chỉnh — cất vào
        // recovered trước khi xoá phiên, nếu không lần mở sau mất luôn
        // lượt tải đã xong.
        stash_finished_files(&path, &root.join("recovered"));
        let _ = std::fs::remove_dir_all(&path);
    }
    // Gốc rỗng là rác trong thư mục lưu khi khác ổ (`remove_dir` chỉ thành
    // công khi rỗng: phiên sống, recovered còn file, hay `.instance.lock`
    // ở gốc cạnh exe đều chặn lại).
    let _ = std::fs::remove_dir(root);
}

/// File tải xong (không phải đuôi dở dang) trong thư mục phiên chết.
fn is_finished_download_file(path: &Path) -> bool {
    // File khoá phiên không phải kết quả tải.
    if path.file_name().is_some_and(|n| n == ".lock") {
        return false;
    }
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    !matches!(ext.as_str(), "part" | "ytdl" | "temp")
}

fn collect_session_files(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 8 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_session_files(&path, out, depth + 1);
        } else if path.is_file() {
            out.push(path);
        }
    }
}

/// Chuyển các file đã tải xong của phiên chết vào recovered (cùng ổ nên
/// rename được; hỏng thì copy rồi xoá gốc). Tên trùng được thêm " (1)".
fn stash_finished_files(session_dir: &Path, recovered: &Path) {
    let mut files = Vec::new();
    collect_session_files(session_dir, &mut files, 0);
    let files: Vec<PathBuf> = files
        .into_iter()
        .filter(|p| is_finished_download_file(p))
        .collect();
    if files.is_empty() {
        return;
    }
    if std::fs::create_dir_all(recovered).is_err() {
        return;
    }
    for file in files {
        let Some(name) = file.file_name().map(|n| n.to_string_lossy().to_string()) else {
            continue;
        };
        let dest = unique_path(recovered, &name);
        if std::fs::rename(&file, &dest).is_err()
            && std::fs::copy(&file, &dest).is_ok()
        {
            let _ = std::fs::remove_file(&file);
        }
    }
}

/// File trong recovered cũ hơn 30 ngày coi như đã hết hy vọng tìm lại.
const RECOVERED_MAX_AGE_SECS: u64 = 30 * 24 * 3600;

fn recovered_file_expired(modified: std::time::SystemTime, now: std::time::SystemTime) -> bool {
    now.duration_since(modified)
        .is_ok_and(|d| d.as_secs() > RECOVERED_MAX_AGE_SECS)
}

/// Thư mục resume không động tới quá 7 ngày coi như người dùng đã bỏ lượt đó.
const RESUME_MAX_AGE_SECS: u64 = 7 * 24 * 3600;

fn resume_dir_expired(dir: &Path) -> bool {
    let now = std::time::SystemTime::now();
    // Ngày mới nhất trong các file con quyết định; thư mục rỗng mới xét
    // mtime của chính thư mục.
    let mut newest: Option<std::time::SystemTime> = None;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            if let Ok(modified) = entry.metadata().and_then(|m| m.modified()) {
                newest = Some(newest.map_or(modified, |n| n.max(modified)));
            }
        }
    }
    let newest = newest
        .or_else(|| std::fs::metadata(dir).and_then(|m| m.modified()).ok())
        .unwrap_or(now);
    now.duration_since(newest)
        .is_ok_and(|d| d.as_secs() > RESUME_MAX_AGE_SECS)
}

fn prune_recovered(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let now = std::time::SystemTime::now();
    for entry in entries.flatten() {
        let path = entry.path();
        let expired = entry
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| recovered_file_expired(t, now));
        if expired && path.is_file() {
            let _ = std::fs::remove_file(&path);
        }
    }
}

pub fn settings_file() -> PathBuf {
    app_data_dir().join("settings.json")
}

/// Ghi file bền vững: ghi vào file tạm cùng thư mục, flush xuống đĩa
/// (`sync_all`) rồi mới rename đè. Thiếu flush thì mất điện ngay sau khi lưu
/// có thể để lại file rỗng 0 byte (NTFS chưa kịp ghi metadata).
pub fn write_file_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("json.tmp");
    {
        let mut file = std::fs::File::create(&tmp)?;
        file.write_all(data)?;
        file.sync_all()?;
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Đọc file JSON cấu hình. `None` = chưa có file; UTF-8 lỗi trả chuỗi rỗng
/// (coi như file hỏng) để người gọi giữ `.bak` rồi dùng mặc định; lỗi đọc
/// khác trả `Err` để người gọi không ghi đè lên dữ liệu thật ở lần lưu sau.
///
/// Bỏ BOM: Windows PowerShell 5.1 (`Set-Content -Encoding UTF8`) ghi BOM,
/// `serde_json` từ chối nó và cả file cài đặt bị đổi thành `.bak`.
// Trần đọc JSON cấu hình/lịch sử: file thật tối đa vài trăm KB (2.000 mục
// lịch sử). Vượt trần coi như đọc lỗi để nơi gọi không ghi đè lên dữ liệu.
const MAX_JSON_BYTES: usize = 16 * 1024 * 1024;

pub(crate) fn read_json_text(path: &Path) -> std::io::Result<Option<String>> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    if bytes.len() > MAX_JSON_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "file JSON quá lớn",
        ));
    }
    let mut text = String::from_utf8(bytes).unwrap_or_default();
    if text.starts_with('\u{feff}') {
        text.drain(..'\u{feff}'.len_utf8());
    }
    Ok(Some(text))
}

pub fn archive_file() -> PathBuf {
    app_data_dir().join("download-archive.txt")
}

/// Thư mục lưu mặc định (Downloads → Desktop → thư mục dữ liệu).
pub fn default_output_dir() -> PathBuf {
    dirs::download_dir()
        .or_else(dirs::desktop_dir)
        .unwrap_or_else(app_data_dir)
}

pub fn ensure_dirs() -> std::io::Result<()> {
    std::fs::create_dir_all(tools_dir())?;
    std::fs::create_dir_all(tmp_dir())?;
    migrate_legacy_settings();
    Ok(())
}

pub fn find_in_path(name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    std::env::split_paths(&path_var)
        .map(|dir| dir.join(name))
        .find(|p| p.is_file())
}

pub fn find_tool_binary(name: &str) -> Option<PathBuf> {
    let managed = tools_dir().join(name);
    if managed.is_file() {
        return Some(managed);
    }
    let sidecar = app_data_dir().join(name);
    sidecar.is_file().then_some(sidecar)
}

pub fn clear_dir_contents(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let _ = std::fs::remove_dir_all(&path);
        } else {
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// Chỉ gọi lúc khởi động, trước khi có job nào chạy — `ensure_dirs` cũng được
/// gọi mỗi lần lưu settings giữa lúc đang tải. Thư mục tách theo pid nên
/// bản app khác đang chạy không bị đụng.
pub fn clear_tmp_dir() {
    clear_dir_contents(&session_tmp_dir());
}

fn is_writable(dir: &Path) -> bool {
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(format!(".yt-dlp-gui-write-test-{}", std::process::id()));
    match std::fs::write(&probe, b"ok") {
        Ok(()) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// Mang cấu hình cũ trong %APPDATA% sang thư mục portable (nếu chưa có).
///
/// Chỉ chạy một lần mỗi phiên: `ensure_dirs` được gọi mỗi lần lưu settings.
fn migrate_legacy_settings() {
    static DONE: OnceLock<()> = OnceLock::new();
    if DONE.get().is_some() {
        return;
    }
    let _ = DONE.set(());
    let Some(data_dir) = dirs::data_dir() else {
        return;
    };
    let legacy = data_dir.join(APP_NAME).join("settings.json");
    let current = settings_file();
    if current == legacy || current.exists() || !legacy.is_file() {
        return;
    }
    if let Ok(text) = std::fs::read_to_string(&legacy) {
        let _ = std::fs::write(&current, text);
    }
}

/// Rút gọn đường dẫn cho hiển thị trên UI.
///
/// Giữ phần đầu (ổ đĩa) và hai thành phần cuối, phần giữa thay bằng "…".
/// Đường dẫn đầy đủ vẫn hiện khi rê chuột.
pub fn shorten_path(path: &Path) -> String {
    let text = path.to_string_lossy().to_string();
    let sep = std::path::MAIN_SEPARATOR;
    let parts: Vec<&str> = text
        .split(['\\', '/'])
        .filter(|s| !s.is_empty())
        .collect();

    if parts.len() <= 3 {
        return text;
    }

    let root = if text.starts_with("\\\\") {
        "\\\\".to_string()
    } else if text.starts_with('/') {
        "/".to_string()
    } else {
        String::new()
    };

    let head = parts[0];
    let tail = parts[parts.len() - 2..].join(&sep.to_string());
    format!("{root}{head}{sep}…{sep}{tail}")
}

pub fn sanitize_filename(name: &str) -> String {
    sanitize_filename_limit(name, 100)
}

/// Loại bỏ ký tự không hợp lệ trong tên file của Windows, giới hạn độ dài.
///
/// `max_chars` là số ký tự tối đa (không tính phần mở rộng). Dùng giá trị lớn
/// hơn mặc định khi cần giữ lại phần hậu tố như `[id]` của video.
pub fn sanitize_filename_limit(name: &str, max_chars: usize) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if (c as u32) < 0x20 => '_',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').trim();
    let mut out: String = trimmed.chars().take(max_chars).collect();
    while out.ends_with(' ') || out.ends_with('.') {
        out.pop();
    }
    // Tên thiết bị DOS bị Windows cấm ở mọi đuôi mở rộng ("CON", "aux.txt"):
    // chèn "_" ngay sau phần tên trước dấu chấm đầu tiên để giữ được đuôi.
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    let first_segment_end = out.find('.').unwrap_or(out.len());
    if RESERVED
        .iter()
        .any(|r| out[..first_segment_end].eq_ignore_ascii_case(r))
    {
        out.insert(first_segment_end, '_');
    }
    out
}

/// `None` nếu không có đuôi hợp lệ (rỗng hoặc dài hơn 5 ký tự).
pub(crate) fn split_name(name: &str) -> Option<(String, String)> {
    let (stem, ext) = name.rsplit_once('.')?;
    if ext.is_empty() || ext.len() > 5 {
        return None;
    }
    Some((stem.to_string(), ext.to_string()))
}

/// Trả về đường dẫn chưa tồn tại, tự thêm hậu tố " (1)", " (2)"...
pub fn unique_path(dir: &Path, file_name: &str) -> PathBuf {
    let (stem, ext) = match split_name(file_name) {
        Some((s, e)) => (s, format!(".{e}")),
        None => (file_name.to_string(), String::new()),
    };
    let mut candidate = dir.join(format!("{stem}{ext}"));
    let mut n = 1;
    // symlink_metadata: exists() trả false trên symlink hỏng/reparse point
    // trong khi create_new vẫn báo AlreadyExists — vòng lặp sẽ đứng yên.
    while candidate.symlink_metadata().is_ok() {
        candidate = dir.join(format!("{stem} ({n}){ext}"));
        n += 1;
    }
    candidate
}

pub fn reveal_in_file_manager(path: &Path) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = std::process::Command::new("explorer");
        // raw_arg: Explorer cần /select,"<path>". Để Command tự quote cả cụm
        // "/select,<path>" thì Explorer mở nhầm thư mục Documents.
        // Explorer không nhận "/" trong đường dẫn chọn file (mở nhầm Documents).
        let display = path.display().to_string().replace('/', "\\");
        cmd.raw_arg(format!("/select,\"{display}\""));
        crate::proc::hide_console(&mut cmd);
        let _ = cmd.spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg("-R").arg(path).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(parent) = path.parent() {
            let _ = std::process::Command::new("xdg-open").arg(parent).spawn();
        }
    }
}

pub fn open_dir(path: &Path) {
    #[cfg(target_os = "windows")]
    {
        let mut cmd = std::process::Command::new("explorer");
        cmd.arg(path);
        crate::proc::hide_console(&mut cmd);
        let _ = cmd.spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(path).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_volume_compares_only_the_root() {
        assert!(same_volume(Path::new(r"C:\Users\a"), Path::new(r"C:\Videos")));
        assert!(same_volume(Path::new(r"c:\Videos"), Path::new(r"C:\Users\a")));
        #[cfg(windows)]
        {
            assert!(!same_volume(Path::new(r"C:\a"), Path::new(r"D:\b")));
            assert!(same_volume(
                Path::new(r"\\SERVER\Share\a"),
                Path::new(r"\\server\share\b")
            ));
            assert!(!same_volume(
                Path::new(r"\\SERVER\Share\a"),
                Path::new(r"\\OTHER\Share\a")
            ));
        }
        #[cfg(not(windows))]
        assert!(same_volume(Path::new("/home/a"), Path::new("/mnt/b")));
    }

    #[cfg(windows)]
    #[test]
    fn tmp_root_for_other_drive_lives_in_output_dir() {
        // Cùng ổ với app: giữ tmp cạnh exe như cũ.
        assert_eq!(tmp_root_for(&app_data_dir()), tmp_dir());
        let drive = app_data_dir()
            .components()
            .next()
            .map(|c| c.as_os_str().to_string_lossy().to_uppercase());
        let other = if drive.as_deref() == Some("C:") {
            r"D:\Videos"
        } else {
            r"C:\Videos"
        };
        let out = PathBuf::from(other);
        assert_eq!(tmp_root_for(&out), out.join(".yt-dlp-gui-tmp"));
        assert!(session_tmp_dir_for(&out).starts_with(out.join(".yt-dlp-gui-tmp")));
        assert_eq!(
            session_tmp_dir_for(&out)
                .file_name()
                .unwrap()
                .to_string_lossy()
                .as_ref(),
            std::process::id().to_string().as_str()
        );
    }

    #[test]
    fn clear_dead_sessions_in_cleans_output_tmp_root() {
        // Gốc tạm trong thư mục lưu (khác ổ): phiên chết được dọn và file
        // xong được cất vào recovered cùng gốc, file dở bị bỏ.
        let root = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-output-root-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("recovered")).unwrap();
        std::fs::write(root.join("recovered/keep.mp4"), b"x").unwrap();
        std::fs::create_dir_all(root.join("424242/job")).unwrap();
        std::fs::write(root.join("424242/job/video.mp4"), b"data").unwrap();
        std::fs::write(root.join("424242/job/video.mp4.part"), b"partial").unwrap();

        clear_dead_sessions_in(&root);

        assert_eq!(
            std::fs::read(root.join("recovered/video.mp4")).unwrap(),
            b"data"
        );
        assert!(root.join("recovered/keep.mp4").is_file());
        assert!(!root.join("424242").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn session_tmp_dir_is_separated_by_process() {
        let session = session_tmp_dir();
        assert!(session.starts_with(tmp_dir()));
        assert!(session.ends_with(std::process::id().to_string()));
    }

    #[cfg(windows)]
    #[test]
    fn second_session_lock_is_rejected() {
        // Khoá chung toàn tiến trình: bản app thứ hai phải bị từ chối.
        let first = SessionLock::start().expect("khoá đầu phải mở được");
        assert!(tmp_dir().join(".instance.lock").is_file());
        assert!(SessionLock::start().is_err());
        drop(first);
    }

    #[cfg(windows)]
    #[test]
    fn session_only_lock_keeps_session_alive_for_cleanup() {
        // CLI (ytdlp-check) chỉ giữ khoá phiên, không giữ khoá instance:
        // GUI cleanup lúc khởi động phải thấy phiên này còn sống mà không xoá.
        let dir = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-session-only-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let lock = SessionLock::session_only_in(&dir).expect("khoá phiên phải mở được");
        assert!(SessionLock::is_alive(&dir));
        assert!(SessionLock::session_only_in(&dir).is_err());
        drop(lock);
        assert!(!SessionLock::is_alive(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn lock_output_keeps_previous_roots_locked() {
        // Đổi thư mục lưu giữa phiên: khoá gốc cũ phải giữ tới cuối phiên,
        // nếu không lượt dọn gốc cũ sẽ xoá thư mục của job còn đang chạy.
        let base = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-lock-output-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let mut lock = SessionLock::session_only_in(&base.join("main")).unwrap();
        lock.lock_output_in(&base.join("a"));
        lock.lock_output_in(&base.join("b"));
        assert!(SessionLock::is_alive(&base.join("a")));
        assert!(SessionLock::is_alive(&base.join("b")));
        drop(lock);
        assert!(!SessionLock::is_alive(&base.join("a")));
        assert!(!SessionLock::is_alive(&base.join("b")));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn clear_tmp_dir_only_touches_the_session_folder() {
        // Thư mục của "một bản app khác" — không được đụng.
        let other = tmp_dir().join("ban-app-khac");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("giau.txt"), b"ok").unwrap();

        let session = session_tmp_dir();
        std::fs::create_dir_all(&session).unwrap();
        std::fs::write(session.join("xoa.txt"), b"ok").unwrap();

        clear_tmp_dir();

        assert!(
            !session.join("xoa.txt").exists(),
            "file cua phien nay phai bi xoa"
        );
        assert!(
            other.join("giau.txt").exists(),
            "thu muc cua phien khac phai con nguyen"
        );
        let _ = std::fs::remove_dir_all(&other);
    }

    #[test]
    fn clear_dead_sessions_keeps_recovered_dir() {
        let root = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-dead-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("recovered")).unwrap();
        std::fs::write(root.join("recovered/keep.mp4"), b"x").unwrap();
        std::fs::create_dir_all(root.join("424242/job")).unwrap();
        std::fs::write(root.join("424242/job/x.part"), b"x").unwrap();
        // Thư mục không phải phiên của app (tên không phải pid): giữ nguyên.
        std::fs::create_dir_all(root.join("stray")).unwrap();
        std::fs::write(root.join("stray/keep.txt"), b"x").unwrap();

        clear_dead_sessions_in(&root);

        assert!(root.join("recovered/keep.mp4").is_file());
        assert!(!root.join("424242").exists());
        assert!(root.join("stray/keep.txt").is_file());
        assert!(!root.join("stray/.lock").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn clear_dead_sessions_removes_empty_root_but_keeps_recovered_root() {
        // Gốc không còn gì (phiên chết đã dọn, không có recovered) thì bỏ
        // luôn — đây là gốc ẩn trong thư mục lưu khi khác ổ. Còn recovered
        // có file thì gốc phải ở lại.
        let root = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-dead-root-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);

        let bare = root.join("bare");
        std::fs::create_dir_all(bare.join("424242/job")).unwrap();
        std::fs::write(bare.join("424242/job/x.part"), b"x").unwrap();
        clear_dead_sessions_in(&bare);
        assert!(!bare.exists());

        let kept = root.join("kept");
        std::fs::create_dir_all(kept.join("recovered")).unwrap();
        std::fs::write(kept.join("recovered/keep.mp4"), b"x").unwrap();
        std::fs::create_dir_all(kept.join("424242/job")).unwrap();
        std::fs::write(kept.join("424242/job/x.part"), b"x").unwrap();
        clear_dead_sessions_in(&kept);
        assert!(kept.join("recovered/keep.mp4").is_file());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn dead_session_finished_files_move_to_recovered() {
        // App chết giữa lúc chép file đã tải xong sang thư mục lưu: file
        // hoàn chỉnh trong thư mục phiên phải vào recovered, file dở
        // (.part) thì không.
        let root = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-dead-stash-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let job = root.join("424242/job/Uploader");
        std::fs::create_dir_all(&job).unwrap();
        std::fs::write(job.join("video.mp4"), b"data").unwrap();
        std::fs::write(job.join("video.mp4.part"), b"partial").unwrap();
        std::fs::write(root.join("424242/job/subs.vi.vtt"), b"s").unwrap();

        clear_dead_sessions_in(&root);

        assert_eq!(
            std::fs::read(root.join("recovered/video.mp4")).unwrap(),
            b"data"
        );
        assert!(root.join("recovered/subs.vi.vtt").is_file());
        assert!(!root.join("recovered/video.mp4.part").exists());
        assert!(!root.join("424242").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn recovered_files_expire_after_thirty_days() {
        let now = std::time::SystemTime::now();
        let fresh = now - std::time::Duration::from_secs(3600);
        let stale = now - std::time::Duration::from_secs(RECOVERED_MAX_AGE_SECS + 1);
        assert!(!recovered_file_expired(fresh, now));
        assert!(recovered_file_expired(stale, now));
        // Mốc tương lai (đồng hồ lệch) không bao giờ hết hạn.
        assert!(!recovered_file_expired(now + std::time::Duration::from_secs(3600), now));
    }

    #[test]
    fn resume_dirs_survive_cleanup_until_stale() {
        // File resume mới phải ở lại để phiên sau nối tiếp; quá 7 ngày thì dọn.
        let root = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-resume-keep-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let fresh = root.join("resume-fresh");
        std::fs::create_dir_all(&fresh).unwrap();
        std::fs::write(fresh.join("video.mp4.part"), b"x").unwrap();
        let stale = root.join("resume-stale");
        std::fs::create_dir_all(&stale).unwrap();
        let stale_file = stale.join("video.mp4.part");
        std::fs::write(&stale_file, b"x").unwrap();
        let old = std::time::SystemTime::now()
            - std::time::Duration::from_secs(RESUME_MAX_AGE_SECS + 3600);
        std::fs::File::options()
            .write(true)
            .open(&stale_file)
            .unwrap()
            .set_modified(old)
            .unwrap();
        // Thư mục tự nó không cần già: file con cũ là đủ (xem resume_dir_expired).

        clear_dead_sessions_in(&root);

        assert!(fresh.join("video.mp4.part").is_file());
        assert!(!stale.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn shorten_path_keeps_head_and_tail() {
        let p = PathBuf::from(r"C:\Users\Uy\Downloads\Videos");
        let short = shorten_path(&p);
        assert!(short.starts_with("C:"));
        assert!(short.contains("…"));
        assert!(short.contains("Downloads"));
        assert!(short.ends_with("Videos"));
        assert!(!short.contains("Users"));
    }

    #[test]
    fn shorten_path_keeps_short_paths_intact() {
        let p = PathBuf::from(r"C:\Temp");
        assert_eq!(shorten_path(&p), r"C:\Temp");
    }

    #[test]
    fn sanitize_filename_removes_invalid_chars() {
        assert_eq!(sanitize_filename(r"a/b\c:d*e?f"), "a_b_c_d_e_f");
        assert_eq!(sanitize_filename("  "), "");
    }

    #[test]
    fn sanitize_filename_neutralizes_reserved_device_names() {
        assert_eq!(sanitize_filename("CON"), "CON_");
        assert_eq!(sanitize_filename("nul"), "nul_");
        assert_eq!(sanitize_filename("COM1"), "COM1_");
        assert_eq!(sanitize_filename_limit("aux.txt", 150), "aux_.txt");
        assert_eq!(sanitize_filename("console"), "console");
        assert_eq!(sanitize_filename_limit("CON [123]", 150), "CON [123]");
    }

    #[test]
    fn sanitize_filename_limit_keeps_id_suffix() {
        // Tên do yt-dlp tạo với mẫu mặc định: tiêu đề ≤ 100 byte + " [id]".
        let name = format!("{} [2333040114038920]", "a".repeat(100));
        let out = sanitize_filename_limit(&name, 150);
        assert!(out.ends_with("[2333040114038920]"), "{out}");
        assert_eq!(out.chars().count(), 119);
    }

    #[test]
    fn sanitize_filename_limit_caps_long_names() {
        let out = sanitize_filename_limit(&"x".repeat(300), 150);
        assert_eq!(out.chars().count(), 150);
    }

    #[test]
    fn sanitize_filename_limit_defaults_to_100() {
        let out = sanitize_filename(&"x".repeat(300));
        assert_eq!(out.chars().count(), 100);
    }

    #[test]
    fn clear_dir_contents_removes_files_and_subdirs() {
        let dir = std::env::temp_dir().join("rust-yt-dlp-gui-clear-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("job1")).unwrap();
        std::fs::write(dir.join("job1/video.part"), b"x").unwrap();
        std::fs::write(dir.join("loose.txt"), b"y").unwrap();
        clear_dir_contents(&dir);
        assert!(dir.is_dir());
        assert!(!dir.join("job1").exists());
        assert!(!dir.join("loose.txt").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_json_text_strips_bom() {
        // PowerShell 5.1 ghi BOM; JSON parser từ chối nó.
        let dir = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-bom-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        std::fs::write(&path, "\u{feff}{\"a\":1}").unwrap();
        assert_eq!(read_json_text(&path).unwrap().as_deref(), Some("{\"a\":1}"));
        assert!(read_json_text(&dir.join("khong-co.json")).unwrap().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_json_text_rejects_oversized_file() {
        let dir = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-bigjson-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let f = std::fs::File::create(&path).unwrap();
        f.set_len(17 * 1024 * 1024).unwrap();
        drop(f);
        assert!(read_json_text(&path).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn try_lock_excludes_second_holder() {
        let dir = std::env::temp_dir().join(format!(
            "rust-yt-dlp-gui-lock-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(".install-test.lock");
        let first = SessionLock::try_lock(&path).unwrap();
        assert!(SessionLock::try_lock(&path).is_err());
        drop(first);
        assert!(SessionLock::try_lock(&path).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unique_path_adds_counter() {
        let dir = std::env::temp_dir().join("rust-yt-dlp-gui-test");
        let _ = std::fs::create_dir_all(&dir);
        let first = unique_path(&dir, "video.mp4");
        std::fs::write(&first, b"x").unwrap();
        let second = unique_path(&dir, "video.mp4");
        assert_ne!(first, second);
        assert!(second.to_string_lossy().ends_with("video (1).mp4"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
