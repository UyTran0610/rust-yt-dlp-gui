//! Chạy tiến trình con mà không bật cửa sổ console trên Windows.
//!
//! App được build với `windows_subsystem = "windows"` nên bản thân app không có
//! console, nhưng mỗi tiến trình con (yt-dlp.exe, ffmpeg.exe) là chương trình
//! console — nếu không cấm, chúng sẽ mở cửa sổ console đè lên app.
//! Cờ `CREATE_NO_WINDOW` giải quyết đúng chuyện đó.

/// Cờ `CREATE_NO_WINDOW` của Windows: tiến trình con chạy không cửa sổ console.
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Gắn cờ ẩn console cho lệnh đồng bộ (`std::process::Command`).
pub fn hide_console(cmd: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

/// Gắn cờ ẩn console cho lệnh bất đồng bộ (`tokio::process::Command`).
pub fn hide_console_async(cmd: &mut tokio::process::Command) {
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

/// Giết cả cây tiến trình theo pid (`taskkill /T /F`).
///
/// Giết mỗi tiến trình cha không đủ: `yt-dlp.exe` (PyInstaller) sinh tiến
/// trình con Python/ffmpeg, chỉ giết cha thì con thành mồ côi vẫn giữ file
/// `tools\` đang mở. Chỉ spawn `taskkill` rồi bỏ — tiến trình tự chạy kể cả
/// khi caller (kể cả `Drop`) thoát ngay sau đó.
pub fn kill_tree(pid: u32) {
    #[cfg(windows)]
    {
        let mut cmd = std::process::Command::new("taskkill");
        cmd.args(["/PID", &pid.to_string(), "/T", "/F"]);
        hide_console(&mut cmd);
        let _ = cmd.spawn();
    }
    #[cfg(not(windows))]
    {
        // shortcut: chưa giết cây trên Unix, project Windows-first
        let _ = pid;
    }
}

/// Guard: drop (kể cả huỷ future bằng `abort`) thì giết cây tiến trình.
/// Gọi `disarm` sau khi tiến trình đã thoát bình thường để không giết nhầm
/// pid có thể đã được hệ điều hành dùng lại.
pub struct KillTreeOnDrop {
    pid: Option<u32>,
}

impl KillTreeOnDrop {
    pub fn new(pid: Option<u32>) -> Self {
        Self { pid }
    }

    pub fn disarm(&mut self) {
        self.pid = None;
    }
}

impl Drop for KillTreeOnDrop {
    fn drop(&mut self) {
        if let Some(pid) = self.pid.take() {
            kill_tree(pid);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn kill_tree_unknown_pid_does_not_panic() {
        crate::proc::kill_tree(u32::MAX);
        let mut guard = crate::proc::KillTreeOnDrop::new(Some(u32::MAX));
        guard.disarm();
        drop(guard);
    }
}
