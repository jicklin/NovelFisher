use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};
use windows_sys::Win32::{
    Foundation::{GetLastError, HWND, LPARAM, LRESULT, POINT, RECT, SetLastError, WPARAM},
    Graphics::{
        Dwm::*,
        Gdi::{
            ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO,
            MonitorFromPoint,
        },
    },
    UI::{
        HiDpi::{GetDpiForMonitor, GetDpiForWindow, GetSystemMetricsForDpi, MDT_EFFECTIVE_DPI},
        Input::KeyboardAndMouse::{
            GetCapture, GetDoubleClickTime, GetKeyState, ReleaseCapture, SetCapture, VK_LBUTTON,
            VK_SHIFT,
        },
        Shell::{DefSubclassProc, GetWindowSubclass, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

const FRAME_SUBCLASS: usize = 2;
const CLICK_THROUGH: usize = 1;
const SNAP: usize = 2;
const CLICK_STYLES: u32 = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE;
const CLICK_TIMER: usize = 0x4e46;
pub const HIDE: usize = 4;

#[derive(Clone, Copy)]
struct Press {
    position: LPARAM,
    deadline: Instant,
}

thread_local! {
    static PRESS: Cell<Option<Press>> = const { Cell::new(None) };
    static PENDING_CLICK: Cell<Option<(Press, bool)>> = const { Cell::new(None) };
    static PAGE_EVENTS: RefCell<Option<async_channel::Sender<usize>>> = const { RefCell::new(None) };
}

fn send_event(index: usize) {
    PAGE_EVENTS.with_borrow(|events| {
        if let Some(events) = events {
            let _ = events.try_send(index);
        }
    });
}

fn take_click(hwnd: HWND) -> Option<(Press, bool)> {
    let click = PENDING_CLICK.take()?;
    unsafe { KillTimer(hwnd, CLICK_TIMER) };
    Some(click)
}

fn schedule_click(hwnd: HWND, press: Press, forward: bool) {
    let remaining = press.deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero()
        || unsafe { SetTimer(hwnd, CLICK_TIMER, remaining.as_millis() as u32 + 1, None) } == 0
    {
        send_event(usize::from(forward));
    } else {
        PENDING_CLICK.set(Some((press, forward)));
    }
}

pub fn clicking() -> bool {
    PRESS.get().is_some() || PENDING_CLICK.get().is_some()
}

fn double_click(hwnd: HWND, previous: Press, position: LPARAM) -> bool {
    let first = screen_point(previous.position);
    let second = screen_point(position);
    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        Instant::now() <= previous.deadline
            && (first.x - second.x).abs() * 2 <= GetSystemMetricsForDpi(SM_CXDOUBLECLK, dpi)
            && (first.y - second.y).abs() * 2 <= GetSystemMetricsForDpi(SM_CYDOUBLECLK, dpi)
    }
}

fn screen_point(value: LPARAM) -> POINT {
    POINT {
        x: value as i16 as i32,
        y: (value >> 16) as i16 as i32,
    }
}

fn moved(hwnd: HWND, start: LPARAM, current: LPARAM) -> bool {
    let origin = screen_point(start);
    let mut point = screen_point(current);
    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        ClientToScreen(hwnd, &mut point) == 0
            || (origin.x - point.x).abs() >= GetSystemMetricsForDpi(SM_CXDRAG, dpi).max(1)
            || (origin.y - point.y).abs() >= GetSystemMetricsForDpi(SM_CYDRAG, dpi).max(1)
    }
}

#[cfg(test)]
pub fn test_click(hwnd: HWND, forward: bool, offset: i32) {
    let pack = |point: POINT| ((point.x & 0xffff) | (point.y << 16)) as LPARAM;
    let mut client = RECT::default();
    unsafe {
        assert_ne!(GetClientRect(hwnd, &mut client), 0);
        let mut point = POINT {
            x: client.right * if forward { 3 } else { 1 } / 4,
            y: client.bottom / 2,
        };
        let mut screen = point;
        assert_ne!(ClientToScreen(hwnd, &mut screen), 0);
        let region = SendMessageW(hwnd, WM_NCHITTEST, 0, pack(screen));
        assert_eq!(region, HTCAPTION as isize);
        SendMessageW(hwnd, WM_NCLBUTTONDOWN, region as usize, pack(screen));
        assert_eq!(GetCapture(), hwnd);
        point.x += offset;
        SendMessageW(hwnd, WM_LBUTTONUP, 0, pack(point));
        assert_ne!(GetCapture(), hwnd);
    }
}

#[cfg(test)]
pub fn test_double_click(hwnd: HWND) {
    test_click(hwnd, true, 0);
    let mut client = RECT::default();
    unsafe {
        assert_ne!(GetClientRect(hwnd, &mut client), 0);
        let mut point = POINT {
            x: client.right * 3 / 4,
            y: client.bottom / 2,
        };
        assert_ne!(ClientToScreen(hwnd, &mut point), 0);
        let packed = ((point.x & 0xffff) | (point.y << 16)) as LPARAM;
        SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION as usize, packed);
        assert!(!clicking());
    }
}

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
    let before = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 };
    let mut settings = 0;
    assert_ne!(
        unsafe { GetWindowSubclass(hwnd, Some(frame_proc), FRAME_SUBCLASS, &mut settings) },
        0
    );
    let snap = settings & SNAP != 0;
    assert!(configure(hwnd as isize, true, snap));
    assert_eq!(
        unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 },
        before | CLICK_STYLES
    );
    assert!(opaque_layer(hwnd));
    assert_eq!(
        hit((rect.left + rect.right) / 2, middle),
        HTTRANSPARENT as u32
    );
    assert!(configure(hwnd as isize, false, snap));
    assert_eq!(unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 }, before);
    assert_eq!(hit((rect.left + rect.right) / 2, middle), HTCAPTION);
}

pub fn install(handle: isize, events: async_channel::Sender<usize>) {
    let hwnd = handle as HWND;
    PAGE_EVENTS.set(Some(events));
    unsafe {
        SetWindowSubclass(hwnd, Some(frame_proc), FRAME_SUBCLASS, 0);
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

pub fn configure(handle: isize, click_through: bool, snap: bool) -> bool {
    let hwnd = handle as HWND;
    let mut previous = 0;
    unsafe {
        if GetWindowSubclass(hwnd, Some(frame_proc), FRAME_SUBCLASS, &mut previous) == 0 {
            return false;
        }
        let was_click_through = previous & CLICK_THROUGH != 0;
        if click_through {
            take_click(hwnd);
        }
        let snap_flag = if snap { SNAP } else { 0 };
        if click_through == was_click_through {
            let next = (previous & !SNAP) | snap_flag;
            return next == previous
                || SetWindowSubclass(hwnd, Some(frame_proc), FRAME_SUBCLASS, next) != 0;
        }
        let before = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let original = if click_through {
            before & CLICK_STYLES
        } else {
            previous as u32 & CLICK_STYLES
        };
        if click_through && before & WS_EX_LAYERED != 0 && !opaque_layer(hwnd) {
            return false;
        }
        let after = if click_through {
            before | CLICK_STYLES
        } else {
            (before & !CLICK_STYLES) | original
        };
        let next = if click_through {
            original as usize | CLICK_THROUGH | snap_flag
        } else {
            snap_flag
        };
        if !set_style(hwnd, after) {
            return false;
        }
        if (click_through
            && before & WS_EX_LAYERED == 0
            && SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA) == 0)
            || !refresh_frame(hwnd)
            || SetWindowSubclass(hwnd, Some(frame_proc), FRAME_SUBCLASS, next) == 0
        {
            if set_style(hwnd, before) {
                if before & WS_EX_LAYERED != 0 && after & WS_EX_LAYERED == 0 {
                    SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
                }
                refresh_frame(hwnd);
            }
            return false;
        }
        true
    }
}

fn set_style(hwnd: HWND, style: u32) -> bool {
    unsafe {
        SetLastError(0);
        SetWindowLongW(hwnd, GWL_EXSTYLE, style as i32) != 0 || GetLastError() == 0
    }
}

fn opaque_layer(hwnd: HWND) -> bool {
    let mut alpha = 0;
    let mut flags = 0;
    unsafe {
        GetLayeredWindowAttributes(hwnd, std::ptr::null_mut(), &mut alpha, &mut flags) != 0
            && flags == LWA_ALPHA
            && alpha == 255
    }
}

fn refresh_frame(hwnd: HWND) -> bool {
    unsafe {
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER,
        ) != 0
    }
}

unsafe extern "system" fn frame_proc(
    hwnd: HWND,
    message: u32,
    key: WPARAM,
    value: LPARAM,
    _: usize,
    settings: usize,
) -> LRESULT {
    unsafe {
        match message {
            WM_NCHITTEST if settings & CLICK_THROUGH != 0 => return HTTRANSPARENT as LRESULT,
            WM_MOUSEACTIVATE if settings & CLICK_THROUGH != 0 => return MA_NOACTIVATE as LRESULT,
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if settings & CLICK_THROUGH != 0 => return 0,
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if key == HTCAPTION as usize => {
                if let Some((previous, forward)) = take_click(hwnd) {
                    if message == WM_NCLBUTTONDBLCLK || double_click(hwnd, previous, value) {
                        send_event(HIDE);
                        return 0;
                    }
                    send_event(usize::from(forward));
                }
                SetCapture(hwnd);
                if GetCapture() == hwnd {
                    PRESS.set(Some(Press {
                        position: value,
                        deadline: Instant::now()
                            + Duration::from_millis(u64::from(GetDoubleClickTime())),
                    }));
                }
                return 0;
            }
            WM_MOUSEMOVE if PRESS.get().is_some() => {
                if let Some(start) = PRESS
                    .get()
                    .filter(|start| moved(hwnd, start.position, value))
                {
                    PRESS.set(None);
                    ReleaseCapture();
                    if settings & CLICK_THROUGH == 0 && GetKeyState(VK_LBUTTON as i32) < 0 {
                        return DefWindowProcW(
                            hwnd,
                            WM_NCLBUTTONDOWN,
                            HTCAPTION as usize,
                            start.position,
                        );
                    }
                }
                return 0;
            }
            WM_LBUTTONUP if PRESS.get().is_some() => {
                let Some(start) = PRESS.take() else {
                    return 0;
                };
                ReleaseCapture();
                let mut client = RECT::default();
                let point = screen_point(value);
                if settings & CLICK_THROUGH == 0
                    && !moved(hwnd, start.position, value)
                    && GetClientRect(hwnd, &mut client) != 0
                    && inside(client, point)
                {
                    schedule_click(hwnd, start, point.x >= client.right / 2);
                }
                return 0;
            }
            WM_TIMER if key == CLICK_TIMER => {
                if let Some((click, forward)) = take_click(hwnd) {
                    schedule_click(hwnd, click, forward);
                }
                return 0;
            }
            WM_SHOWWINDOW if key == 0 => {
                PRESS.set(None);
                take_click(hwnd);
            }
            WM_CAPTURECHANGED | WM_CANCELMODE | WM_NCDESTROY => {
                PRESS.set(None);
                if message != WM_CAPTURECHANGED {
                    take_click(hwnd);
                }
                if message == WM_NCDESTROY {
                    PAGE_EVENTS.set(None);
                    RemoveWindowSubclass(hwnd, Some(frame_proc), FRAME_SUBCLASS);
                }
            }
            WM_NCHITTEST => {
                let mut rect = RECT::default();
                if GetWindowRect(hwnd, &mut rect) != 0 {
                    let POINT {
                        x: mouse_x,
                        y: mouse_y,
                    } = screen_point(value);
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
            WM_MOVING if settings & SNAP != 0 && settings & CLICK_THROUGH == 0 && value != 0 => {
                if GetKeyState(VK_SHIFT as i32) >= 0 {
                    snap_window(hwnd, &mut *(value as *mut RECT));
                }
                return 1;
            }
            _ => {}
        }
        DefSubclassProc(hwnd, message, key, value)
    }
}

fn snap_window(hwnd: HWND, proposed: &mut RECT) {
    let mut cursor = POINT::default();
    let mut monitor = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let dpi = unsafe {
        if GetCursorPos(&mut cursor) == 0 {
            return;
        }
        let display = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
        if GetMonitorInfoW(display, &mut monitor) == 0 {
            return;
        }
        let mut horizontal = 0;
        let mut vertical = 0;
        if GetDpiForMonitor(display, MDT_EFFECTIVE_DPI, &mut horizontal, &mut vertical) >= 0
            && vertical > 0
        {
            vertical
        } else {
            GetDpiForWindow(hwnd).max(96)
        }
    };
    let visible = visible_moving_rect(hwnd, *proposed);
    let work = monitor.rcWork;
    let target = inside(work, cursor)
        .then(|| window_at_cursor(hwnd, cursor))
        .flatten();
    let (horizontal, vertical) = snap_offset(visible, work, target, dpi);
    proposed.left += horizontal;
    proposed.right += horizontal;
    proposed.top += vertical;
    proposed.bottom += vertical;
}

fn visible_moving_rect(hwnd: HWND, proposed: RECT) -> RECT {
    let mut actual = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut actual) } == 0 {
        return proposed;
    }
    let visible = window_bounds(hwnd).unwrap_or(actual);
    RECT {
        left: proposed.left + (visible.left - actual.left),
        top: proposed.top + (visible.top - actual.top),
        right: proposed.right + (visible.right - actual.right),
        bottom: proposed.bottom + (visible.bottom - actual.bottom),
    }
}

fn window_bounds(hwnd: HWND) -> Option<RECT> {
    let mut rect = RECT::default();
    unsafe {
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS as u32,
            (&raw mut rect).cast(),
            size_of::<RECT>() as u32,
        ) < 0
            && GetWindowRect(hwnd, &mut rect) == 0
        {
            return None;
        }
    }
    (rect.left < rect.right && rect.top < rect.bottom).then_some(rect)
}

fn window_at_cursor(hwnd: HWND, cursor: POINT) -> Option<RECT> {
    unsafe {
        let hit = GetAncestor(WindowFromPoint(cursor), GA_ROOT);
        if hit != hwnd {
            return snap_target(hit, cursor);
        }
        let mut candidate = hwnd;
        for _ in 0..24 {
            candidate = GetWindow(candidate, GW_HWNDNEXT);
            if candidate.is_null() || candidate == hwnd {
                break;
            }
            if let Some(bounds) = snap_target(candidate, cursor) {
                return Some(bounds);
            }
        }
        None
    }
}

fn snap_target(hwnd: HWND, cursor: POINT) -> Option<RECT> {
    unsafe {
        if hwnd.is_null()
            || hwnd == GetDesktopWindow()
            || hwnd == GetShellWindow()
            || IsWindowVisible(hwnd) == 0
            || IsIconic(hwnd) != 0
            || GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT != 0
        {
            return None;
        }
        let bounds = window_bounds(hwnd).filter(|bounds| inside(*bounds, cursor))?;
        let mut cloaked = 0_u32;
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED as u32,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        );
        (cloaked == 0).then_some(bounds)
    }
}

fn inside(rect: RECT, point: POINT) -> bool {
    rect.left <= point.x && point.x < rect.right && rect.top <= point.y && point.y < rect.bottom
}

fn snap_offset(window: RECT, work: RECT, target: Option<RECT>, dpi: u32) -> (i32, i32) {
    let scale = |pixels: u32| ((pixels * dpi + 48) / 96) as i32;
    let threshold = scale(12);
    let status_height = scale(24);
    let closest = |offsets: &[i32]| {
        offsets
            .iter()
            .copied()
            .filter(|offset| offset.abs() <= threshold)
            .min_by_key(|offset| offset.abs())
            .unwrap_or(0)
    };
    let mut horizontal = [
        work.left - window.left,
        work.right - window.right,
        i32::MAX,
        i32::MAX,
    ];
    let mut vertical = [
        work.top - window.top,
        work.bottom - window.bottom,
        i32::MAX,
        i32::MAX,
        i32::MAX,
    ];
    if let Some(target) = target {
        if window.right - window.left <= target.right - target.left {
            horizontal[2] = target.left - window.left;
            horizontal[3] = target.right - window.right;
        }
        let height = window.bottom - window.top;
        if height <= target.bottom - target.top {
            vertical[2] = target.top - window.top;
            vertical[3] = target.bottom - window.bottom;
        }
        if height + status_height <= target.bottom - target.top {
            vertical[4] = target.bottom - status_height - window.bottom;
        }
    }
    (closest(&horizontal), closest(&vertical))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn snaps_to_work_area_with_negative_monitor_origin() {
        let work = rect(-1920, -200, 0, 840);
        assert_eq!(
            snap_offset(rect(-1915, 730, -1531, 834), work, None, 96),
            (-5, 6)
        );
        assert_eq!(
            snap_offset(rect(-1890, 730, -1510, 820), work, None, 96),
            (0, 0)
        );
    }

    #[test]
    fn snaps_to_window_inside_edges_and_scaled_status_bar() {
        let work = rect(0, 0, 1920, 1040);
        let target = Some(rect(100, 100, 900, 700));
        assert_eq!(
            snap_offset(rect(104, 599, 498, 668), work, target, 144),
            (-4, -4)
        );
        assert_eq!(
            snap_offset(rect(506, 602, 902, 697), work, target, 144),
            (-2, 3)
        );
        assert_eq!(
            snap_offset(rect(115, 524, 490, 578), work, target, 96),
            (0, 0)
        );
        assert_eq!(
            snap_offset(rect(115, 524, 490, 578), work, target, 144),
            (-15, 0)
        );
    }
}
