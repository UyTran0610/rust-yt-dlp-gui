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
