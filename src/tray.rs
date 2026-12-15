use std::{cell::RefCell, ptr::null_mut};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::w,
};

const CALLBACK: u32 = WM_APP + 81;
const ICON_ID: u32 = 1;
const TOGGLE: u32 = 1;
const SETTINGS: u32 = 2;
const QUIT: u32 = 3;
const PASSTHROUGH: u32 = 4;
const AUTO: u32 = 5;
const AUTO_COLOR: u32 = 6;

pub enum Command {
    Toggle,
    ClickThrough,
    AutoTurn,
    AutoColor,
    Settings,
    Quit,
}

struct Icon {
    data: NOTIFYICONDATAW,
    taskbar_created: u32,
    events: async_channel::Sender<Command>,
    click_through: bool,
    auto_turn: bool,
    auto_color: bool,
}

thread_local! {
    static ICON: RefCell<Option<Icon>> = const { RefCell::new(None) };
}

pub fn install(handle: isize) -> Option<async_channel::Receiver<Command>> {
    let hwnd = handle as HWND;
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: ICON_ID,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: CALLBACK,
        hIcon: crate::native::book_icon(),
        ..Default::default()
    };
    for (slot, unit) in data
        .szTip
        .iter_mut()
        .zip("浮页 · 左键显示或隐藏，右键打开菜单".encode_utf16())
    {
        *slot = unit;
    }
    let (events, receiver) = async_channel::unbounded();
    unsafe {
        if data.hIcon.is_null() {
            return None;
        }
        if SetWindowSubclass(hwnd, Some(callback), 1, 0) == 0
            || Shell_NotifyIconW(NIM_ADD, &data) == 0
        {
            RemoveWindowSubclass(hwnd, Some(callback), 1);
            DestroyIcon(data.hIcon);
            return None;
        }
        let taskbar_created = RegisterWindowMessageW(w!("TaskbarCreated"));
        ICON.set(Some(Icon {
            data,
            taskbar_created,
            events,
            click_through: false,
            auto_turn: false,
            auto_color: false,
        }));
        let style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let visible = IsWindowVisible(hwnd) != 0;
        if visible {
            ShowWindow(hwnd, SW_HIDE);
        }
        SetWindowLongW(
            hwnd,
            GWL_EXSTYLE,
            ((style & !WS_EX_APPWINDOW) | WS_EX_TOOLWINDOW) as i32,
        );
        if visible {
            ShowWindow(hwnd, SW_SHOWNA);
        }
    }
    Some(receiver)
}

pub fn sync(config: &crate::Config) {
    ICON.with_borrow_mut(|icon| {
        if let Some(icon) = icon {
            icon.click_through = config.click_through;
            icon.auto_turn = config.auto_turn;
            icon.auto_color = config.auto_color;
        }
    });
}

pub fn available() -> bool {
    ICON.with_borrow(Option::is_some)
}

pub fn remove() {
    if let Some(icon) = ICON.take() {
        unsafe {
            RemoveWindowSubclass(icon.data.hWnd, Some(callback), 1);
            Shell_NotifyIconW(NIM_DELETE, &icon.data);
            DestroyIcon(icon.data.hIcon);
        }
    }
}

#[cfg(test)]
pub fn test_click() {
    let data = ICON.with_borrow(|icon| icon.as_ref().expect("未能注册托盘图标").data);
    unsafe {
        assert_eq!(
            GetWindowLongW(data.hWnd, GWL_EXSTYLE) as u32 & WS_EX_APPWINDOW,
            0
        );
        SendMessageW(data.hWnd, CALLBACK, ICON_ID as usize, WM_LBUTTONUP as isize);
    }
}

unsafe extern "system" fn callback(
    hwnd: HWND,
    message: u32,
    key: WPARAM,
    value: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if message == CALLBACK && key == ICON_ID as usize {
        let command = match value as u32 {
            WM_LBUTTONUP => Some(Command::Toggle),
            WM_RBUTTONUP => menu(hwnd),
            _ => None,
        };
        if let Some(command) = command {
            ICON.with_borrow(|icon| {
                if let Some(icon) = icon {
                    let _ = icon.events.try_send(command);
                }
            });
        }
        return 0;
    }
    if message == WM_NCDESTROY {
        remove();
    } else if message >= 0xc000 {
        let data = ICON.with_borrow(|icon| {
            icon.as_ref()
                .filter(|icon| icon.taskbar_created == message)
                .map(|icon| icon.data)
        });
        if let Some(data) = data {
            unsafe {
                Shell_NotifyIconW(NIM_ADD, &data);
            }
        }
    }
    unsafe { DefSubclassProc(hwnd, message, key, value) }
}

fn menu(hwnd: HWND) -> Option<Command> {
    unsafe {
        let mut point = POINT::default();
        if GetCursorPos(&mut point) == 0 {
            return None;
        }
        let popup = CreatePopupMenu();
        if popup.is_null() {
            return None;
        }
        let label = if IsWindowVisible(hwnd) == 0 {
            w!("显示阅读窗")
        } else {
            w!("隐藏阅读窗")
        };
        AppendMenuW(popup, MF_STRING, TOGGLE as usize, label);
        let (through, auto, auto_color) = ICON.with_borrow(|icon| {
            icon.as_ref()
                .map(|icon| (icon.click_through, icon.auto_turn, icon.auto_color))
                .unwrap_or_default()
        });
        let pass_label = if through {
            w!("解除鼠标穿透")
        } else {
            w!("开启鼠标穿透")
        };
        let auto_label = if auto {
            w!("关闭自动翻页")
        } else {
            w!("开启自动翻页")
        };
        AppendMenuW(popup, MF_STRING, PASSTHROUGH as usize, pass_label);
        AppendMenuW(popup, MF_STRING, AUTO as usize, auto_label);
        let color_label = if auto_color {
            w!("关闭底色检测")
        } else {
            w!("开启底色检测")
        };
        AppendMenuW(popup, MF_STRING, AUTO_COLOR as usize, color_label);
        AppendMenuW(popup, MF_STRING, SETTINGS as usize, w!("阅读设置"));
        AppendMenuW(popup, MF_SEPARATOR, 0, null_mut());
        AppendMenuW(popup, MF_STRING, QUIT as usize, w!("退出浮页"));
        SetForegroundWindow(hwnd);
        let selection = TrackPopupMenu(
            popup,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
            point.x,
            point.y,
            0,
            hwnd,
            null_mut(),
        );
        DestroyMenu(popup);
        PostMessageW(hwnd, WM_NULL, 0, 0);
        match selection as u32 {
            TOGGLE => Some(Command::Toggle),
            PASSTHROUGH => Some(Command::ClickThrough),
            AUTO => Some(Command::AutoTurn),
            AUTO_COLOR => Some(Command::AutoColor),
            SETTINGS => Some(Command::Settings),
            QUIT => Some(Command::Quit),
            _ => None,
        }
    }
}
