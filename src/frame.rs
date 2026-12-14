use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Dwm::*,
    UI::{
        HiDpi::GetDpiForWindow,
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

#[cfg(test)]
pub fn verify_regions(hwnd: HWND) {
    let mut rect = RECT::default();
    assert_ne!(unsafe { GetWindowRect(hwnd, &mut rect) }, 0);
    let hit = |horizontal: i32, vertical: i32| {
        let position = (horizontal & 0xffff) | (vertical << 16);
        unsafe { SendMessageW(hwnd, WM_NCHITTEST, 0, position as isize) as u32 }
    };
    let middle = (rect.bottom + rect.top) / 2;
    assert_eq!(hit((rect.left + rect.right) / 2, middle), HTCAPTION);
    assert_eq!(hit(rect.left + 1, middle), HTLEFT);
    assert_eq!(hit(rect.right - 1, rect.bottom - 1), HTBOTTOMRIGHT);
}

pub fn install(handle: isize) {
    let hwnd = handle as HWND;
    unsafe {
        SetWindowSubclass(hwnd, Some(frame_proc), 2, 0);
        for (attribute, value) in [
            (DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE),
            (DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND as u32),
            (DWMWA_NCRENDERING_POLICY, DWMNCRP_DISABLED as u32),
        ] {
            DwmSetWindowAttribute(
                hwnd,
                attribute as u32,
                (&raw const value).cast(),
                size_of::<u32>() as u32,
            );
        }
    }
}

unsafe extern "system" fn frame_proc(
    hwnd: HWND,
    message: u32,
    key: WPARAM,
    value: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    unsafe {
        match message {
            WM_NCHITTEST => {
                let mut rect = RECT::default();
                if GetWindowRect(hwnd, &mut rect) != 0 {
                    let mouse_x = value as i16 as i32;
                    let mouse_y = (value >> 16) as i16 as i32;
                    let edge = (GetDpiForWindow(hwnd) as i32 * 5 / 96).max(4);
                    return match (
                        mouse_x < rect.left + edge,
                        mouse_x >= rect.right - edge,
                        mouse_y < rect.top + edge,
                        mouse_y >= rect.bottom - edge,
                    ) {
                        (true, _, true, _) => HTTOPLEFT,
                        (_, true, true, _) => HTTOPRIGHT,
                        (true, _, _, true) => HTBOTTOMLEFT,
                        (_, true, _, true) => HTBOTTOMRIGHT,
                        (true, _, _, _) => HTLEFT,
                        (_, true, _, _) => HTRIGHT,
                        (_, _, true, _) => HTTOP,
                        (_, _, _, true) => HTBOTTOM,
                        _ => HTCAPTION,
                    } as LRESULT;
                }
            }
            WM_NCLBUTTONDOWN => return DefWindowProcW(hwnd, message, key, value),
            WM_NCDESTROY => {
                RemoveWindowSubclass(hwnd, Some(frame_proc), 2);
            }
            _ => {}
        }
        DefSubclassProc(hwnd, message, key, value)
    }
}
