//! Chỉnh cửa sổ native mà eframe/winit chưa lo: đặt cửa sổ giữa vùng làm việc
//! và giữ thanh tiêu đề đúng chế độ sáng/tối của app.

use std::sync::atomic::{AtomicBool, Ordering};

/// Bật khi hệ điều hành vừa đặt lại màu thanh tiêu đề.
static THEME_RESET: AtomicBool = AtomicBool::new(false);

/// Thanh tiêu đề vừa bị đặt lại theo màu hệ thống? Đọc xong thì xoá cờ.
pub fn take_theme_reset() -> bool {
    THEME_RESET.swap(false, Ordering::Relaxed)
}

/// Chữ nhật theo toạ độ màn hình (pixel vật lý).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Đặt cửa sổ cỡ `width` x `height` vào giữa vùng `work`, thu nhỏ nếu lớn hơn.
pub fn center_in(work: Area, width: i32, height: i32) -> Area {
    let width = width.min(work.width);
    let height = height.min(work.height);
    Area {
        x: work.x + (work.width - width) / 2,
        y: work.y + (work.height - height) / 2,
        width,
        height,
    }
}

/// Gọi một lần lúc tạo app, khi cửa sổ còn đang ẩn (không bị nháy).
#[cfg(windows)]
pub fn setup(cc: &eframe::CreationContext<'_>) {
    use raw_window_handle::{HasWindowHandle as _, RawWindowHandle};

    let Ok(handle) = cc.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return;
    };
    let hwnd = handle.hwnd.get() as windows_sys::Win32::Foundation::HWND;
    win32::center_on_work_area(hwnd);
    win32::watch_theme_reset(hwnd, cc.egui_ctx.clone());
}

#[cfg(not(windows))]
pub fn setup(_cc: &eframe::CreationContext<'_>) {}

#[cfg(windows)]
mod win32 {
    use super::{center_in, Area, THEME_RESET};
    use std::sync::atomic::Ordering;
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowRect, SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER, WM_NCDESTROY, WM_SETTINGCHANGE,
    };

    static EGUI: OnceLock<egui::Context> = OnceLock::new();
    const SUBCLASS_ID: usize = 1;

    /// Căn theo vùng làm việc (trừ taskbar) và tính cả thanh tiêu đề. Tuỳ chọn
    /// `centered` của eframe chỉ tính theo cả màn hình và phần ruột cửa sổ, nên
    /// ở mức phóng 125–150% đáy cửa sổ vẫn bị khuất.
    pub(super) fn center_on_work_area(hwnd: HWND) {
        let empty = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            rcMonitor: empty,
            rcWork: empty,
            dwFlags: 0,
        };
        let mut rect = empty;
        // SAFETY: `hwnd` là cửa sổ đang sống của app; các con trỏ trỏ tới biến
        // cục bộ còn hiệu lực và `cbSize` đã đặt đúng.
        unsafe {
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            if GetMonitorInfoW(monitor, &mut info) == 0 || GetWindowRect(hwnd, &mut rect) == 0 {
                return;
            }
            let work = info.rcWork;
            let target = center_in(
                Area {
                    x: work.left,
                    y: work.top,
                    width: work.right - work.left,
                    height: work.bottom - work.top,
                },
                rect.right - rect.left,
                rect.bottom - rect.top,
            );
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                target.x,
                target.y,
                target.width,
                target.height,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }

    /// winit không nhớ theme đặt qua `SetTheme`: mỗi lần Windows phát
    /// `WM_SETTINGCHANGE` nó trả thanh tiêu đề về màu hệ thống (app nền tối
    /// trên Windows nền sáng thì thanh tiêu đề thành sáng). Nghe cùng thông báo
    /// đó để app đặt lại màu.
    pub(super) fn watch_theme_reset(hwnd: HWND, ctx: egui::Context) {
        let _ = EGUI.set(ctx);
        // SAFETY: gọi trên đúng luồng sở hữu cửa sổ; `on_message` là hàm tĩnh
        // và tự gỡ khi cửa sổ bị huỷ.
        unsafe {
            SetWindowSubclass(hwnd, Some(on_message), SUBCLASS_ID, 0);
        }
    }

    unsafe extern "system" fn on_message(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        id: usize,
        _data: usize,
    ) -> LRESULT {
        // SAFETY: chuyển tiếp nguyên vẹn thông báo Windows vừa đưa vào.
        // winit phải xử lý trước, app mới đặt lại màu sau.
        let result = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
        match msg {
            WM_SETTINGCHANGE => {
                THEME_RESET.store(true, Ordering::Relaxed);
                if let Some(ctx) = EGUI.get() {
                    ctx.request_repaint();
                }
            }
            // SAFETY: gỡ đúng subclass đã gắn ở `watch_theme_reset`.
            WM_NCDESTROY => unsafe {
                RemoveWindowSubclass(hwnd, Some(on_message), id);
            },
            _ => {}
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: i32, y: i32, width: i32, height: i32) -> Area {
        Area {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn window_is_centered_in_the_work_area() {
        let work = area(0, 0, 1920, 1032);
        assert_eq!(center_in(work, 996, 759), area(462, 136, 996, 759));
    }

    #[test]
    fn oversized_window_is_shrunk_to_stay_on_screen() {
        // 1080p phóng 150%: cửa sổ 980x720 (điểm) cao hơn vùng làm việc.
        let work = area(0, 0, 1920, 1032);
        assert_eq!(center_in(work, 1486, 1126), area(217, 0, 1486, 1032));
    }

    #[test]
    fn work_area_offset_is_respected() {
        // Taskbar bên trái hoặc màn hình phụ: gốc vùng làm việc khác (0, 0).
        let work = area(-1920, 40, 1920, 1040);
        assert_eq!(center_in(work, 1000, 800), area(-1460, 160, 1000, 800));
    }
}
