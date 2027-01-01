//! Trạng thái và cài đặt công cụ (yt-dlp/ffmpeg/JS runtime) — phần lõi không
//! phụ thuộc UI, tách từ `app.rs` để GUI/CLI dùng chung và test được.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use crate::download::JobManager;
use crate::i18n::Lang;
use crate::settings::{Settings, UpdateChannel};
use crate::{ffmpeg, jsruntime, ytdlp};

#[derive(Debug, Clone, Default, PartialEq)]
pub enum ToolStatus {
    #[default]
    Unknown,
    Missing,
    Ready,
    Working(u64, u64),
    Failed(String),
}

#[derive(Clone, Default, PartialEq)]
pub enum UpdateCheck {
    #[default]
    Idle,
    Checking,
    UpToDate,
    /// Có bản mới (số phiên bản).
    Available(String),
    Failed(String),
}

/// Công cụ nào (dùng khi chuyển tiếp tiến trình tải).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Ytdlp,
    Ffmpeg,
    /// JavaScript runtime cho yt-dlp (Deno/Node).
    Js,
}

impl Tool {
    pub fn name(self) -> &'static str {
        match self {
            Tool::Ytdlp => "yt-dlp",
            Tool::Ffmpeg => "ffmpeg",
            Tool::Js => "JavaScript runtime",
        }
    }

    /// Nhắc nhở khi công cụ chưa cài.
    pub fn missing_hint(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (Tool::Ytdlp, Lang::Vi) => "Chưa cài. Cần để tải video",
            (Tool::Ytdlp, Lang::En) => "Not installed. Needed to download videos",
            (Tool::Ffmpeg, Lang::Vi) => "Chưa cài. Cần cho ghép video và chuyển âm thanh",
            (Tool::Ffmpeg, Lang::En) => "Not installed. Needed to merge video and convert audio",
            (Tool::Js, Lang::Vi) => "Chưa có. YouTube cần Deno để tải đủ định dạng",
            (Tool::Js, Lang::En) => "Not installed. YouTube needs Deno for all formats",
        }
    }

    pub async fn latest_version(self, channel: UpdateChannel, lang: Lang) -> anyhow::Result<String> {
        match self {
            Tool::Ytdlp => ytdlp::latest_version(channel, lang).await,
            Tool::Ffmpeg => ffmpeg::latest_version(lang).await,
            Tool::Js => jsruntime::latest_version(lang).await,
        }
    }

    /// Cài công cụ, trả về phiên bản sau khi cài (ffmpeg trả chuỗi rỗng).
    pub async fn install(
        self,
        channel: UpdateChannel,
        progress: Option<&tokio::sync::mpsc::UnboundedSender<(u64, u64)>>,
        lang: Lang,
    ) -> anyhow::Result<String> {
        match self {
            Tool::Ytdlp => ytdlp::install_latest(channel, progress, lang).await,
            Tool::Ffmpeg => ffmpeg::install_latest(progress, lang).await.map(|_| String::new()),
            Tool::Js => jsruntime::install_deno(progress, lang).await,
        }
    }
}

/// Các trường trạng thái của một công cụ — gom lại để không phải rải `match tool`.
pub struct ToolParts<'a> {
    pub path: &'a mut Option<PathBuf>,
    pub version: &'a mut Option<String>,
    pub status: &'a mut ToolStatus,
    pub update: &'a mut UpdateCheck,
}

pub fn tool_parts<'a>(state: &'a mut ToolState, tool: Tool) -> ToolParts<'a> {
    match tool {
        Tool::Ytdlp => ToolParts {
            path: &mut state.ytdlp_path,
            version: &mut state.ytdlp_version,
            status: &mut state.ytdlp_status,
            update: &mut state.ytdlp_update,
        },
        Tool::Ffmpeg => ToolParts {
            path: &mut state.ffmpeg_path,
            version: &mut state.ffmpeg_version,
            status: &mut state.ffmpeg_status,
            update: &mut state.ffmpeg_update,
        },
        Tool::Js => ToolParts {
            path: &mut state.js_path,
            version: &mut state.js_version,
            status: &mut state.js_status,
            update: &mut state.js_update,
        },
    }
}

/// Người dùng đã đặt đường dẫn riêng cho công cụ này chưa? Khi đã đặt, app
/// không được cài/cập nhật bản quản lý: khởi động sau sẽ ưu tiên đường dẫn
/// riêng nên bản quản lý vừa cài sẽ không bao giờ được dùng.
pub fn has_custom_tool_path(
    tool: Tool,
    ytdlp_path: &Option<String>,
    ffmpeg_path: &Option<String>,
) -> bool {
    let raw = match tool {
        Tool::Ytdlp => ytdlp_path,
        Tool::Ffmpeg => ffmpeg_path,
        Tool::Js => return false,
    };
    Settings::tool_path(raw).is_some()
}

/// Đường dẫn riêng đã chuẩn hoá (bỏ ngoặc kép/dấu cách) của một công cụ.
pub fn custom_tool_path(
    tool: Tool,
    ytdlp_path: &Option<String>,
    ffmpeg_path: &Option<String>,
) -> Option<PathBuf> {
    let raw = match tool {
        Tool::Ytdlp => ytdlp_path,
        Tool::Ffmpeg => ffmpeg_path,
        Tool::Js => return None,
    };
    Settings::tool_path(raw).map(PathBuf::from)
}

/// Đường dẫn riêng có trỏ tới file không tồn tại (hoặc không phải bản đang
/// dùng) không — để UI báo "không tìm thấy file" thay vì nói đang dùng nó.
pub fn custom_tool_path_missing(
    tool: Tool,
    ytdlp_path: &Option<String>,
    ffmpeg_path: &Option<String>,
    resolved: Option<&std::path::Path>,
) -> bool {
    match custom_tool_path(tool, ytdlp_path, ffmpeg_path) {
        Some(custom) => resolved != Some(custom.as_path()),
        None => false,
    }
}

#[derive(Default)]
pub struct ToolState {
    pub ytdlp_path: Option<PathBuf>,
    pub ytdlp_version: Option<String>,
    pub ytdlp_status: ToolStatus,
    pub ytdlp_update: UpdateCheck,
    /// Thế hệ dò yt-dlp/ffmpeg: probe cũ về trễ không được đè đường dẫn mới
    /// (exe treo tới timeout 15 giây, người dùng đã sửa đường dẫn trong lúc chờ).
    pub ytdlp_gen: u64,
    /// Đường dẫn yt-dlp riêng chưa chạy thử lần nào trong phiên này: không
    /// đẩy vào JobManager, job xếp hàng sẽ chạy nó ở lượt tới (xem sync).
    pub ytdlp_custom_unprobed: bool,
    /// Kênh của bản yt-dlp quản lý đang cài (để UI lưu vào settings).
    pub ytdlp_channel: Option<UpdateChannel>,
    /// Mốc lần tự kiểm tra yt-dlp thành công gần nhất (để UI lưu vào settings).
    pub ytdlp_last_check_at: u64,
    pub ffmpeg_path: Option<PathBuf>,
    pub ffmpeg_version: Option<String>,
    pub ffmpeg_status: ToolStatus,
    pub ffmpeg_update: UpdateCheck,
    pub ffmpeg_gen: u64,
    /// Như `ytdlp_custom_unprobed`, cho ffmpeg riêng chưa kiểm tra.
    pub ffmpeg_custom_unprobed: bool,
    /// JS runtime đang dùng cho yt-dlp.
    pub js_path: Option<PathBuf>,
    pub js_kind: Option<jsruntime::JsRuntimeKind>,
    pub js_version: Option<String>,
    pub js_status: ToolStatus,
    pub js_update: UpdateCheck,
}

/// Claim quyền cài một công cụ: chỉ đặt Working và trả true nếu chưa ai cài.
/// Hai đợt cài song song cùng ghi một file tạm `.new` sẽ hỏng file.
pub fn try_begin_install(tools: &Arc<Mutex<ToolState>>, tool: Tool) -> bool {
    begin_install(tools, tool, None)
}

/// Như trên nhưng chỉ khi thế hệ dò vẫn là `gen`: probe cũ về trễ (đã có lần
/// dò mới đổi đường dẫn trong lúc chờ) không được bắt đầu cài bản quản lý đè
/// lên lựa chọn mới. Kiểm tra và đặt Working trong cùng một khoá.
pub fn try_begin_install_at_gen(tools: &Arc<Mutex<ToolState>>, tool: Tool, gen: u64) -> bool {
    begin_install(tools, tool, Some(gen))
}

fn begin_install(tools: &Arc<Mutex<ToolState>>, tool: Tool, gen: Option<u64>) -> bool {
    let Ok(mut t) = tools.lock() else {
        return false;
    };
    if let Some(gen) = gen {
        // JS runtime không có gen (dò lại theo lựa chọn hiện tại mỗi lần).
        let current = match tool {
            Tool::Ytdlp => t.ytdlp_gen,
            Tool::Ffmpeg => t.ffmpeg_gen,
            Tool::Js => gen,
        };
        if current != gen {
            return false;
        }
    }
    let parts = tool_parts(&mut t, tool);
    if matches!(&*parts.status, ToolStatus::Working(_, _)) {
        return false;
    }
    *parts.status = ToolStatus::Working(0, 0);
    true
}

pub fn set_status(tools: &Arc<Mutex<ToolState>>, tool: Tool, status: ToolStatus) {
    if let Ok(mut t) = tools.lock() {
        *tool_parts(&mut t, tool).status = status;
    }
}

/// Tải bản mới nhất của một công cụ, chuyển tiến trình tải vào `ToolState`.
///
/// Trả về phiên bản sau khi cài (yt-dlp, Deno) hoặc chuỗi rỗng (ffmpeg).
pub async fn install_with_progress(
    tools: &Arc<Mutex<ToolState>>,
    tool: Tool,
    channel: UpdateChannel,
    lang: Lang,
) -> anyhow::Result<String> {
    // Khoá liên tiến trình: `try_begin_install` chỉ chặn trong cùng GUI,
    // còn CLI chạy song song cùng thư mục tools sẽ cài cùng một công cụ.
    let _install_lock = {
        let _ = std::fs::create_dir_all(crate::paths::tools_dir());
        let lock_path = crate::paths::tools_dir().join(format!(".install-{}.lock", tool.name().to_ascii_lowercase().replace(' ', "-")));
        crate::paths::SessionLock::try_lock(&lock_path).map_err(|_| {
            anyhow::anyhow!(match lang {
                Lang::Vi => format!("{} đang được cài bởi tiến trình khác", tool.name()),
                Lang::En => format!("{} is being installed by another process", tool.name()),
            })
        })?
    };
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(u64, u64)>();
    let tools2 = Arc::clone(tools);
    let forwarder = tokio::spawn(async move {
        while let Some((done, total)) = rx.recv().await {
            set_status(&tools2, tool, ToolStatus::Working(done, total));
        }
    });
    let result = tool.install(channel, Some(&tx), lang).await;
    // Phải đóng kênh trước khi chờ: còn giữ `tx` thì `rx.recv()` không bao giờ
    // trả về None, tác vụ treo mãi. Đây là lỗi khiến lần đầu mở app yt-dlp
    // không hiện phiên bản và ffmpeg đứng "Đang kiểm tra…" mãi.
    drop(tx);
    let _ = forwarder.await;
    result
}

pub fn finish_ytdlp_install(
    tools: &Arc<Mutex<ToolState>>,
    result: anyhow::Result<String>,
    channel: UpdateChannel,
) {
    if let Ok(mut t) = tools.lock() {
        match result {
            Ok(version) => {
                t.ytdlp_path = Some(ytdlp::managed_path());
                t.ytdlp_custom_unprobed = false;
                t.ytdlp_channel = Some(channel);
                t.ytdlp_version = Some(version);
                t.ytdlp_status = ToolStatus::Ready;
                t.ytdlp_update = UpdateCheck::UpToDate;
            }
            Err(e) => {
                // Bản cũ vẫn chạy được (đã có version) thì giữ Ready và chỉ
                // báo lỗi ở dòng cập nhật — trước đây một lỗi mạng khi bấm
                // cập nhật tay lật cả công cụ sang Failed đỏ dù file cũ tốt.
                t.ytdlp_status = if t.ytdlp_version.is_some() {
                    ToolStatus::Ready
                } else {
                    ToolStatus::Failed(e.to_string())
                };
                t.ytdlp_update = UpdateCheck::Failed(e.to_string());
            }
        }
    }
}

/// App tự cài được ffmpeg không: chỉ trên Windows và khi người dùng không đặt
/// đường dẫn riêng.
pub fn can_install_ffmpeg(custom_path: &Option<String>) -> bool {
    cfg!(target_os = "windows") && !has_custom_tool_path(Tool::Ffmpeg, &None, custom_path)
}

/// Cài ffmpeg và cập nhật trạng thái. Gọi sau khi `try_begin_install` thành công.
pub async fn run_ffmpeg_install(tools: &Arc<Mutex<ToolState>>, manager: &JobManager, lang: Lang) {
    let result = install_with_progress(tools, Tool::Ffmpeg, UpdateChannel::Stable, lang).await;
    let path = ffmpeg::managed_path();
    let version = match result {
        Ok(_) => ffmpeg::version(&path, lang).await.ok(),
        Err(_) => None,
    };
    if let Ok(mut t) = tools.lock() {
        match result {
            Ok(_) => {
                t.ffmpeg_path = Some(path);
                t.ffmpeg_custom_unprobed = false;
                t.ffmpeg_version = version;
                t.ffmpeg_status = ToolStatus::Ready;
                t.ffmpeg_update = UpdateCheck::UpToDate;
            }
            Err(e) => t.ffmpeg_status = ToolStatus::Failed(e.to_string()),
        }
    }
    sync_manager_tools(tools, manager);
}

/// Báo đường dẫn công cụ hiện tại cho bộ quản lý tải (giữ nguyên thư mục lưu).
/// Đường dẫn riêng chưa kiểm tra KHÔNG vào JobManager: job đã xếp hàng đọc
/// config lúc bắt đầu chạy nên sẽ chạy file đó mà không qua bước kiểm tra.
pub fn sync_manager_tools(tools: &Arc<Mutex<ToolState>>, manager: &JobManager) {
    // Giữ khoá trong lúc cập nhật để hai tác vụ (yt-dlp, ffmpeg) xong cùng lúc
    // không ghi đè nhau bằng dữ liệu cũ.
    if let Ok(t) = tools.lock() {
        if !t.ytdlp_custom_unprobed {
            manager.set_ytdlp_path(
                t.ytdlp_path.clone().unwrap_or_else(ytdlp::managed_path),
            );
            manager.set_ytdlp_version(t.ytdlp_version.clone());
        }
        if !t.ffmpeg_custom_unprobed {
            manager.set_ffmpeg_path(t.ffmpeg_path.clone());
        }
    }
}

/// ffmpeg dùng được thật khi đã dò phiên bản thành công. Chỉ có đường dẫn
/// không đủ: file hỏng/đổi tên vẫn có `ffmpeg_path` nhưng chạy ghép sẽ lỗi
/// sau khi đã tải hết băng thông.
pub fn ffmpeg_ready(state: &ToolState) -> bool {
    state.ffmpeg_path.is_some() && state.ffmpeg_version.is_some()
}

/// `latest` có mới hơn `current` không. Không đọc được bản hiện tại → coi là có.
pub fn is_newer_version(latest: &str, current: &str) -> bool {
    let cur = crate::download::version_numbers(current);
    if cur.is_empty() {
        return true;
    }
    // Số dựng ffmpeg kiểu BtbN ("129635") lớn hơn mọi phiên bản phát hành
    // ("9.1") nhưng không so được với chúng — coi như không rõ và cho cập nhật.
    if cur.len() == 1 && cur[0] >= 10_000 {
        return true;
    }
    crate::download::version_numbers(latest) > cur
}

/// Suy kênh của bản yt-dlp từ tag: nightly mang phần 4 (giờ dựng), stable 3 phần.
pub fn infer_ytdlp_channel(version: &str) -> Option<UpdateChannel> {
    match crate::download::version_numbers(version).len() {
        0 => None,
        n if n >= 4 => Some(UpdateChannel::Nightly),
        _ => Some(UpdateChannel::Stable),
    }
}

/// Bản yt-dlp quản lý có cần cài lại theo kênh đã chọn không.
///
/// Chỉ so số phiên bản thì nightly `2026.12.13.232732` (4 phần) luôn "mới
/// hơn" stable `2026.12.12`, nên đổi Nightly → Stable không bao giờ cài.
/// Khác kênh đã lưu (hoặc suy từ tag khi chưa lưu) → phải cài, kể cả khi
/// số phiên bản của bản mới không lớn hơn.
pub fn ytdlp_needs_install(
    latest: &str,
    current: &str,
    installed_channel: Option<UpdateChannel>,
    selected: UpdateChannel,
) -> bool {
    if crate::download::version_numbers(current).is_empty() {
        return true;
    }
    let installed = installed_channel.or_else(|| infer_ytdlp_channel(current));
    if installed.is_some_and(|c| c != selected) {
        return true;
    }
    is_newer_version(latest, current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_hint_follows_language() {
        assert_eq!(Tool::Ytdlp.missing_hint(Lang::Vi), "Chưa cài. Cần để tải video");
        assert_eq!(Tool::Ytdlp.missing_hint(Lang::En), "Not installed. Needed to download videos");
        assert_eq!(Tool::Ffmpeg.missing_hint(Lang::En), "Not installed. Needed to merge video and convert audio");
        assert_eq!(Tool::Js.missing_hint(Lang::Vi), "Chưa có. YouTube cần Deno để tải đủ định dạng");
        assert_eq!(Tool::Js.missing_hint(Lang::En), "Not installed. YouTube needs Deno for all formats");
    }

    #[test]
    fn newer_version_is_detected() {
        assert!(is_newer_version("2025.02.01", "2025.01.15"));
        assert!(!is_newer_version("2025.01.15", "2025.01.15"));
        assert!(!is_newer_version("2025.01.15", "2025.01.15.232817"));
        assert!(is_newer_version("7.1.2", "7.1.1 (essentials)"));
        assert!(!is_newer_version("7.1.1", "7.1.1 (essentials)"));
        assert!(is_newer_version("8.0", "7.1.1 (essentials)"));
        assert!(is_newer_version("7.1.1", ""));
        // Số dựng ffmpeg (BtbN) không so được với phiên bản phát hành.
        assert!(is_newer_version("9.1", "129635"));
    }

    #[test]
    fn nightly_to_stable_switch_needs_install_despite_lower_number() {
        // Tag stable 2026.12.12 < nightly 2026.12.13.232732 về số, nhưng
        // khác kênh → vẫn phải cài, nếu không kẹt bản nightly mãi.
        assert!(ytdlp_needs_install(
            "2026.12.12",
            "2026.12.13.232732",
            Some(UpdateChannel::Nightly),
            UpdateChannel::Stable,
        ));
        // Chưa lưu kênh: suy từ tag 4 phần.
        assert!(ytdlp_needs_install(
            "2026.12.12",
            "2026.12.13.232732",
            None,
            UpdateChannel::Stable,
        ));
        // Cùng kênh: chỉ cài khi số thật sự lớn hơn.
        assert!(!ytdlp_needs_install(
            "2026.12.12",
            "2026.12.13.232732",
            Some(UpdateChannel::Nightly),
            UpdateChannel::Nightly,
        ));
        assert!(ytdlp_needs_install(
            "2026.12.14.101010",
            "2026.12.13.232732",
            Some(UpdateChannel::Nightly),
            UpdateChannel::Nightly,
        ));
        assert!(!ytdlp_needs_install(
            "2026.12.12",
            "2026.12.12",
            Some(UpdateChannel::Stable),
            UpdateChannel::Stable,
        ));
        // Đổi Stable → Nightly cũng phải cài bản nightly.
        assert!(ytdlp_needs_install(
            "2026.12.12.235959",
            "2026.12.12",
            Some(UpdateChannel::Stable),
            UpdateChannel::Nightly,
        ));
        assert_eq!(
            infer_ytdlp_channel("2026.12.13.232732"),
            Some(UpdateChannel::Nightly)
        );
        assert_eq!(
            infer_ytdlp_channel("2026.12.12"),
            Some(UpdateChannel::Stable)
        );
        assert_eq!(infer_ytdlp_channel(""), None);
    }

    #[test]
    fn successful_install_records_channel_and_version() {
        let tools = Arc::new(Mutex::new(ToolState::default()));
        finish_ytdlp_install(
            &tools,
            Ok("2026.12.12".into()),
            UpdateChannel::Stable,
        );
        let t = tools.lock().unwrap();
        assert_eq!(t.ytdlp_channel, Some(UpdateChannel::Stable));
        assert_eq!(t.ytdlp_version.as_deref(), Some("2026.12.12"));
    }

    #[test]
    fn custom_tool_path_blocks_managed_install() {
        let custom = Some("C:/my/yt-dlp.exe".to_string());
        let blank = Some("   ".to_string());
        assert!(has_custom_tool_path(Tool::Ytdlp, &custom, &None));
        assert!(has_custom_tool_path(Tool::Ffmpeg, &None, &custom));
        assert!(!has_custom_tool_path(Tool::Ytdlp, &None, &None));
        assert!(!has_custom_tool_path(Tool::Ytdlp, &blank, &None));
        // Đường dẫn dán từ Explorer có ngoặc kép vẫn tính là đường dẫn riêng.
        let quoted = Some(r#""C:\my\ffmpeg.exe""#.to_string());
        assert!(has_custom_tool_path(Tool::Ffmpeg, &None, &quoted));
        assert!(!has_custom_tool_path(Tool::Js, &custom, &custom));
    }

    #[test]
    fn quoted_custom_path_missing_is_detected() {
        let quoted = Some(r#""C:\my\ffmpeg.exe""#.to_string());
        assert!(custom_tool_path_missing(
            Tool::Ffmpeg,
            &None,
            &quoted,
            None
        ));
        assert!(custom_tool_path_missing(
            Tool::Ffmpeg,
            &None,
            &quoted,
            Some(std::path::Path::new(r"C:\other\ffmpeg.exe"))
        ));
        assert!(!custom_tool_path_missing(
            Tool::Ffmpeg,
            &None,
            &quoted,
            Some(std::path::Path::new(r"C:\my\ffmpeg.exe"))
        ));
        assert!(!custom_tool_path_missing(Tool::Ffmpeg, &None, &None, None));
    }

    #[test]
    fn failed_manual_ytdlp_update_keeps_working_tool_ready() {
        let tools = Arc::new(Mutex::new(ToolState::default()));
        {
            let mut t = tools.lock().unwrap();
            t.ytdlp_version = Some("2026.01.01".into());
            t.ytdlp_status = ToolStatus::Ready;
        }
        finish_ytdlp_install(
            &tools,
            Err(anyhow::anyhow!("mạng rớt")),
            UpdateChannel::Stable,
        );
        let t = tools.lock().unwrap();
        assert_eq!(t.ytdlp_status, ToolStatus::Ready);
        assert!(matches!(&t.ytdlp_update, UpdateCheck::Failed(e) if e.contains("mạng")));
        assert_eq!(t.ytdlp_version.as_deref(), Some("2026.01.01"));
    }

    #[test]
    fn ffmpeg_ready_requires_a_successful_version_probe() {
        // Chỉ có đường dẫn (file hỏng/đổi tên không phải ffmpeg) chưa đủ:
        // tải sẽ chạy tới bước ghép rồi mới lỗi, tốn băng thông và mất file tạm.
        let mut s = ToolState::default();
        assert!(!ffmpeg_ready(&s));
        s.ffmpeg_path = Some(PathBuf::from("ffmpeg.exe"));
        assert!(!ffmpeg_ready(&s));
        s.ffmpeg_version = Some("7.1".into());
        assert!(ffmpeg_ready(&s));
    }

    #[test]
    fn sync_manager_tools_keeps_probed_paths_while_custom_unprobed() {
        // Đường dẫn riêng chưa được kiểm tra không được vào JobManager:
        // job đã xếp hàng sẽ chạy bản đó ở lượt tới mà không qua bước kiểm tra.
        let manager = JobManager::new_current(crate::download::ToolConfig {
            ytdlp: PathBuf::from("probed-yt-dlp.exe"),
            ffmpeg: Some(PathBuf::from("probed-ffmpeg.exe")),
            ytdlp_version: Some("2026.01.01".into()),
            output_dir: PathBuf::from("."),
        });
        let tools = Arc::new(Mutex::new(ToolState {
            ytdlp_path: Some(PathBuf::from("custom-yt-dlp.exe")),
            ytdlp_custom_unprobed: true,
            ffmpeg_path: Some(PathBuf::from("custom-ffmpeg.exe")),
            ffmpeg_custom_unprobed: true,
            ..Default::default()
        }));
        sync_manager_tools(&tools, &manager);
        assert_eq!(manager.ytdlp_path(), PathBuf::from("probed-yt-dlp.exe"));
        assert_eq!(
            manager.ffmpeg_path(),
            Some(PathBuf::from("probed-ffmpeg.exe"))
        );
        // Kiểm tra xong (probe_custom_tool đặt cờ false + version): đường dẫn
        // riêng được dùng từ lúc đó.
        {
            let mut t = tools.lock().unwrap();
            t.ytdlp_custom_unprobed = false;
            t.ytdlp_version = Some("2026.02.02".into());
            t.ffmpeg_custom_unprobed = false;
            t.ffmpeg_version = Some("7.1".into());
        }
        sync_manager_tools(&tools, &manager);
        assert_eq!(manager.ytdlp_path(), PathBuf::from("custom-yt-dlp.exe"));
        assert_eq!(
            manager.ffmpeg_path(),
            Some(PathBuf::from("custom-ffmpeg.exe"))
        );
    }

    #[test]
    fn try_begin_install_blocks_a_second_install() {
        let tools = Arc::new(Mutex::new(ToolState::default()));
        assert!(try_begin_install(&tools, Tool::Ytdlp));
        assert!(!try_begin_install(&tools, Tool::Ytdlp));
    }

    #[test]
    fn try_begin_install_at_gen_rejects_stale_probe() {
        // Probe cũ (gen đã bị đợt dò mới thay) không được cài bản quản lý.
        let tools = Arc::new(Mutex::new(ToolState::default()));
        assert!(!try_begin_install_at_gen(&tools, Tool::Ytdlp, 1));
        assert!(
            matches!(
                tools.lock().unwrap().ytdlp_status,
                ToolStatus::Unknown
            ),
            "gen cũ không được đặt Working"
        );
        assert!(try_begin_install_at_gen(&tools, Tool::Ytdlp, 0));
        assert!(!try_begin_install_at_gen(&tools, Tool::Ytdlp, 0));
    }
}
