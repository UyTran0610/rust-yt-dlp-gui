//! Chỉnh cửa sổ native mà eframe/winit chưa lo: đặt cửa sổ giữa vùng làm việc
//! và giữ thanh tiêu đề đúng chế độ sáng/tối của app.

use std::sync::atomic::{AtomicBool, Ordering};

/// Theme app đang hiển thị; thanh tiêu đề phải luôn khớp với nó.
static TITLE_BAR_DARK: AtomicBool = AtomicBool::new(false);

/// Gọi mỗi khung hình cũng được: chỉ đụng tới cửa sổ khi giá trị đổi.
pub fn set_title_bar_dark(dark: bool) {
    if TITLE_BAR_DARK.swap(dark, Ordering::Relaxed) != dark {
        #[cfg(windows)]
        win32::refresh_title_bar();
    }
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
    win32::keep_title_bar_theme(hwnd);
}

#[cfg(not(windows))]
pub fn setup(_cc: &eframe::CreationContext<'_>) {}

#[cfg(windows)]
mod win32 {
    use super::{center_in, Area, TITLE_BAR_DARK};
    use std::sync::atomic::{AtomicPtr, Ordering};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DefWindowProcW, GetForegroundWindow, GetWindowRect, SetWindowPos, SWP_NOACTIVATE,
        SWP_NOZORDER, WM_NCACTIVATE, WM_NCDESTROY, WM_SETTINGCHANGE,
    };

    /// Cửa sổ chính, null cho tới khi `keep_title_bar_theme` chạy.
    static MAIN_WINDOW: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());
    const SUBCLASS_ID: usize = 1;
    /// Số của `DWMWA_USE_IMMERSIVE_DARK_MODE` trên Windows 10 cũ hơn bản 2004.
    const OLD_DARK_MODE_ATTRIBUTE: u32 = 19;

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
    /// `WM_SETTINGCHANGE` nó trả thanh tiêu đề về màu hệ thống. Áp lại ngay
    /// trong hàm cửa sổ để không phụ thuộc egui có vẽ khung hình kịp hay không.
    pub(super) fn keep_title_bar_theme(hwnd: HWND) {
        // SAFETY: gọi trên đúng luồng sở hữu cửa sổ; `on_message` là hàm tĩnh
        // và tự gỡ khi cửa sổ bị huỷ.
        unsafe {
            SetWindowSubclass(hwnd, Some(on_message), SUBCLASS_ID, 0);
        }
        MAIN_WINDOW.store(hwnd, Ordering::Relaxed);
        refresh_title_bar();
    }

    pub(super) fn refresh_title_bar() {
        let hwnd = MAIN_WINDOW.load(Ordering::Relaxed);
        if !hwnd.is_null() {
            apply_title_bar_theme(hwnd);
            repaint_title_bar(hwnd);
        }
    }

    fn apply_title_bar_theme(hwnd: HWND) {
        let dark = i32::from(TITLE_BAR_DARK.load(Ordering::Relaxed));
        let set = |attribute: u32| {
            // SAFETY: `dark` là BOOL còn sống suốt lời gọi, đúng kích thước khai báo.
            unsafe {
                DwmSetWindowAttribute(
                    hwnd,
                    attribute,
                    std::ptr::from_ref(&dark).cast(),
                    std::mem::size_of_val(&dark) as u32,
                )
            }
        };
        if set(DWMWA_USE_IMMERSIVE_DARK_MODE as u32) < 0 {
            set(OLD_DARK_MODE_ATTRIBUTE);
        }
    }

    /// Đổi thuộc tính chưa làm Windows 10 vẽ lại thanh tiêu đề: đảo trạng thái
    /// active rồi trả về. Gọi thẳng `DefWindowProcW` để winit không tưởng là
    /// cửa sổ vừa mất focus.
    fn repaint_title_bar(hwnd: HWND) {
        // SAFETY: `hwnd` là cửa sổ đang xử lý thông báo trên luồng này.
        unsafe {
            let active = WPARAM::from(GetForegroundWindow() == hwnd);
            DefWindowProcW(hwnd, WM_NCACTIVATE, 1 - active, 0);
            DefWindowProcW(hwnd, WM_NCACTIVATE, active, 0);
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
        // Đặt trước khi chuyển tiếp: Windows vẽ thanh tiêu đề ngay trong lúc
        // xử lý `WM_NCACTIVATE`.
        if msg == WM_NCACTIVATE {
            apply_title_bar_theme(hwnd);
        }
        // SAFETY: chuyển tiếp nguyên vẹn thông báo Windows vừa đưa vào.
        let result = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
        match msg {
            // Sau winit, vì chính nó vừa đặt lại màu hệ thống.
            WM_SETTINGCHANGE => {
                apply_title_bar_theme(hwnd);
                repaint_title_bar(hwnd);
            }
            WM_NCDESTROY => {
                MAIN_WINDOW.store(std::ptr::null_mut(), Ordering::Relaxed);
                // SAFETY: gỡ đúng subclass đã gắn ở `keep_title_bar_theme`.
                unsafe {
                    RemoveWindowSubclass(hwnd, Some(on_message), id);
                }
            }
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