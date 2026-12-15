use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::cell::Cell;
use std::mem::size_of;
use std::ptr::null_mut;
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use windows_sys::Win32::{
    Foundation::{ERROR_HOTKEY_ALREADY_REGISTERED, ERROR_NOT_ENOUGH_QUOTA, GetLastError, HWND},
    Graphics::Gdi::{DEFAULT_CHARSET, GetDC, GetDeviceCaps, LOGFONTW, LOGPIXELSY, ReleaseDC},
    System::Threading::GetCurrentThreadId,
    UI::{
        Controls::Dialogs::{
            CC_FULLOPEN, CC_RGBINIT, CF_FORCEFONTEXIST, CF_INITTOLOGFONTSTRUCT, CF_LIMITSIZE,
            CF_SCREENFONTS, CHOOSECOLORW, CHOOSEFONTW, ChooseColorW, ChooseFontW,
        },
        Input::KeyboardAndMouse::{
            MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey,
            UnregisterHotKey, VK_BACK, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_HOME,
            VK_INSERT, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SPACE, VK_TAB, VK_UP,
        },
        WindowsAndMessaging::{
            GetMessageW, HWND_NOTOPMOST, HWND_TOPMOST, MSG, PM_NOREMOVE, PeekMessageW,
            PostThreadMessageW, SW_HIDE, SW_SHOWNA, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER,
            SWP_NOSIZE, SetWindowPos, ShowWindow, WM_APP, WM_HOTKEY,
        },
    },
};

pub fn hwnd(window: &gpui::Window) -> isize {
    match HasWindowHandle::window_handle(window).map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => handle.hwnd.get(),
        _ => 0,
    }
}

pub fn topmost(hwnd: isize, enabled: bool) {
    if hwnd != 0 {
        unsafe {
            SetWindowPos(
                hwnd as HWND,
                if enabled {
                    HWND_TOPMOST
                } else {
                    HWND_NOTOPMOST
                },
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }
    }
}

pub fn show(hwnd: isize, visible: bool) {
    if hwnd != 0 {
        unsafe { ShowWindow(hwnd as HWND, if visible { SW_SHOWNA } else { SW_HIDE }) };
    }
}

pub fn window_rect(handle: isize) -> Option<[i32; 4]> {
    use windows_sys::Win32::{Foundation::RECT, UI::WindowsAndMessaging::GetWindowRect};
    let mut rect = RECT::default();
    (unsafe { GetWindowRect(handle as HWND, &mut rect) } != 0).then_some([
        rect.left,
        rect.top,
        rect.right,
        rect.bottom,
    ])
}

pub fn restore_rect(handle: isize, [left, top, right, bottom]: [i32; 4]) -> bool {
    use windows_sys::Win32::{
        Foundation::RECT,
        Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromRect},
        UI::WindowsAndMessaging::SWP_NOZORDER,
    };
    let rect = RECT {
        left,
        top,
        right,
        bottom,
    };
    let width = right.saturating_sub(left);
    let height = bottom.saturating_sub(top);
    unsafe {
        width > 0
            && height > 0
            && !MonitorFromRect(&rect, MONITOR_DEFAULTTONULL).is_null()
            && SetWindowPos(
                handle as HWND,
                null_mut(),
                left,
                top,
                width,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE,
            ) != 0
    }
}

pub fn choose_font(hwnd: isize, family: &str, size: u32) -> Option<(String, u32)> {
    let owner = hwnd as HWND;
    let dpi = unsafe {
        let dc = GetDC(owner);
        if dc.is_null() {
            96
        } else {
            let dpi = GetDeviceCaps(dc, LOGPIXELSY as i32);
            ReleaseDC(owner, dc);
            if dpi > 0 { dpi } else { 96 }
        }
    };
    let mut font = LOGFONTW {
        lfHeight: -((size.clamp(8, 96) as i32 * dpi + 48) / 96),
        lfWeight: 400,
        lfCharSet: DEFAULT_CHARSET,
        ..Default::default()
    };
    for (unit, next) in font.lfFaceName[..31].iter_mut().zip(family.encode_utf16()) {
        *unit = next;
    }
    if matches!(font.lfFaceName[30], 0xD800..=0xDBFF) {
        font.lfFaceName[30] = 0;
    }
    let mut dialog = CHOOSEFONTW {
        lStructSize: size_of::<CHOOSEFONTW>() as u32,
        hwndOwner: owner,
        lpLogFont: &mut font,
        Flags: CF_SCREENFONTS | CF_INITTOLOGFONTSTRUCT | CF_FORCEFONTEXIST | CF_LIMITSIZE,
        nSizeMin: 6,
        nSizeMax: 72,
        ..Default::default()
    };
    if unsafe { ChooseFontW(&mut dialog) } == 0 {
        return None;
    }
    let length = font
        .lfFaceName
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(font.lfFaceName.len());
    let family = String::from_utf16(&font.lfFaceName[..length]).ok()?;
    let size = (dialog.iPointSize * 96 + 360) / 720;
    Some((family, size.clamp(8, 96) as u32))
}

thread_local! {
    static CUSTOM_COLORS: Cell<[u32; 16]> = const { Cell::new([0xFFFFFF; 16]) };
}

pub fn choose_color(hwnd: isize, rgb: u32) -> Option<u32> {
    let mut custom = CUSTOM_COLORS.get();
    let mut dialog = CHOOSECOLORW {
        lStructSize: size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: hwnd as HWND,
        rgbResult: swap_red_blue(rgb),
        lpCustColors: custom.as_mut_ptr(),
        Flags: CC_FULLOPEN | CC_RGBINIT,
        ..Default::default()
    };
    let accepted = unsafe { ChooseColorW(&mut dialog) } != 0;
    CUSTOM_COLORS.set(custom);
    accepted.then(|| swap_red_blue(dialog.rgbResult))
}

fn swap_red_blue(color: u32) -> u32 {
    ((color & 0xFF) << 16) | (color & 0xFF00) | ((color >> 16) & 0xFF)
}

const UPDATE_HOTKEYS: u32 = WM_APP + 1;
const STOP_HOTKEYS: u32 = WM_APP + 2;
const HOTKEY_COUNT: usize = 4;
const WORKER_ERROR: &str = "全局快捷键服务不可用";

pub struct Hotkeys {
    worker: Option<HotkeyWorker>,
}

struct HotkeyWorker {
    id: u32,
    thread: JoinHandle<()>,
    updates: mpsc::Sender<Update>,
}

struct Update {
    keys: [Option<Combination>; HOTKEY_COUNT],
    result: mpsc::Sender<Result<(), String>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Combination {
    modifiers: u32,
    vk: u32,
}

#[derive(Clone, Copy)]
struct Registration {
    combination: Combination,
    id: i32,
}

impl Hotkeys {
    pub fn new(sender: async_channel::Sender<usize>) -> Self {
        let (updates, incoming) = mpsc::channel::<Update>();
        let (ready, thread_id) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("novel-fisher-hotkeys".into())
            .spawn(move || hotkey_loop(sender, incoming, ready))
            .ok()
            .and_then(|thread| {
                thread_id.recv().ok().map(|id| HotkeyWorker {
                    id,
                    thread,
                    updates,
                })
            });
        Self { worker }
    }

    pub fn set(&mut self, keys: &[String; HOTKEY_COUNT]) -> Result<(), String> {
        let mut combinations = [None; HOTKEY_COUNT];
        for (index, value) in keys.iter().enumerate() {
            if value.trim().is_empty() {
                continue;
            }
            let combination =
                parse_shortcut(value).ok_or_else(|| format!("不支持快捷键「{value}」"))?;
            if combinations[..index].contains(&Some(combination)) {
                return Err(format!("快捷键「{value}」重复"));
            }
            combinations[index] = Some(combination);
        }
        let worker = self.worker.as_ref().ok_or(WORKER_ERROR)?;
        let (result, response) = mpsc::channel();
        if !post(worker.id, UPDATE_HOTKEYS) {
            return Err(WORKER_ERROR.into());
        }
        worker
            .updates
            .send(Update {
                keys: combinations,
                result,
            })
            .map_err(|_| WORKER_ERROR)?;
        response.recv().map_err(|_| WORKER_ERROR)?
    }
}

impl Drop for Hotkeys {
    fn drop(&mut self) {
        if let Some(HotkeyWorker {
            id,
            thread,
            updates,
        }) = self.worker.take()
        {
            drop(updates);
            if post(id, STOP_HOTKEYS) {
                let _ = thread.join();
            }
        }
    }
}

fn post(thread_id: u32, message: u32) -> bool {
    loop {
        if unsafe { PostThreadMessageW(thread_id, message, 0, 0) } != 0 {
            return true;
        }
        if unsafe { GetLastError() } != ERROR_NOT_ENOUGH_QUOTA {
            return false;
        }
        thread::yield_now();
    }
}

fn hotkey_loop(
    sender: async_channel::Sender<usize>,
    updates: mpsc::Receiver<Update>,
    ready: mpsc::Sender<u32>,
) {
    let mut message = MSG::default();
    unsafe { PeekMessageW(&mut message, null_mut(), 0, 0, PM_NOREMOVE) };
    if ready.send(unsafe { GetCurrentThreadId() }).is_err() {
        return;
    }
    let mut current: [Option<Registration>; HOTKEY_COUNT] = [None; HOTKEY_COUNT];
    while unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } > 0 {
        match message.message {
            UPDATE_HOTKEYS => {
                let Ok(update) = updates.recv() else { break };
                let _ = update
                    .result
                    .send(replace_hotkeys(&mut current, update.keys));
            }
            STOP_HOTKEYS => break,
            WM_HOTKEY => {
                let id = message.wParam as i32;
                let combination = Combination {
                    modifiers: (message.lParam as u32 & 0xFFFF) & !MOD_NOREPEAT,
                    vk: message.lParam as u32 >> 16,
                };
                if let Some(index) = current.iter().position(|slot| {
                    slot.is_some_and(|entry| entry.id == id && entry.combination == combination)
                }) {
                    let _ = sender.try_send(index);
                }
            }
            _ => {}
        }
    }
    for entry in current.into_iter().flatten() {
        unsafe { UnregisterHotKey(null_mut(), entry.id) };
    }
}

fn replace_hotkeys(
    current: &mut [Option<Registration>; HOTKEY_COUNT],
    requested: [Option<Combination>; HOTKEY_COUNT],
) -> Result<(), String> {
    let mut next: [Option<Registration>; HOTKEY_COUNT] = [None; HOTKEY_COUNT];
    let mut added = Vec::with_capacity(HOTKEY_COUNT);
    for (index, combination) in requested.into_iter().enumerate() {
        let Some(combination) = combination else {
            continue;
        };
        if let Some(entry) = current
            .iter()
            .flatten()
            .find(|entry| entry.combination == combination)
        {
            next[index] = Some(*entry);
            continue;
        }
        let id = (1..=2 * HOTKEY_COUNT as i32)
            .find(|id| {
                !current.iter().flatten().any(|entry| entry.id == *id) && !added.contains(id)
            })
            .expect("an unused hotkey id");
        if unsafe {
            RegisterHotKey(
                null_mut(),
                id,
                combination.modifiers | MOD_NOREPEAT,
                combination.vk,
            )
        } == 0
        {
            let error = unsafe { GetLastError() };
            for id in added {
                unsafe { UnregisterHotKey(null_mut(), id) };
            }
            let name = format_shortcut(combination.modifiers, &key_name(combination.vk));
            return Err(if error == ERROR_HOTKEY_ALREADY_REGISTERED {
                format!("快捷键「{name}」已被占用")
            } else {
                format!("无法注册快捷键「{name}」（Windows 错误 {error}）")
            });
        }
        added.push(id);
        next[index] = Some(Registration { combination, id });
    }
    for entry in current.iter().flatten() {
        if !next.iter().flatten().any(|next| next.id == entry.id) {
            unsafe { UnregisterHotKey(null_mut(), entry.id) };
        }
    }
    *current = next;
    Ok(())
}

pub fn shortcut(key: &gpui::Keystroke) -> Option<String> {
    if key.modifiers.function {
        return None;
    }
    let mut modifiers = 0;
    for (pressed, flag) in [
        (key.modifiers.control, MOD_CONTROL),
        (key.modifiers.alt, MOD_ALT),
        (key.modifiers.shift, MOD_SHIFT),
        (key.modifiers.platform, MOD_WIN),
    ] {
        if pressed {
            modifiers |= flag;
        }
    }
    let vk = virtual_key(&key.key)?;
    Some(format_shortcut(modifiers, &key_name(vk)))
}

fn parse_shortcut(shortcut: &str) -> Option<Combination> {
    let mut parts = shortcut.split('+');
    let vk = virtual_key(parts.next_back()?)?;
    let mut modifiers = 0;
    for part in parts {
        let flag = match part.trim().to_ascii_lowercase().as_str() {
            "ctrl" | "control" => MOD_CONTROL,
            "alt" => MOD_ALT,
            "shift" => MOD_SHIFT,
            "win" | "windows" => MOD_WIN,
            _ => return None,
        };
        if modifiers & flag != 0 {
            return None;
        }
        modifiers |= flag;
    }
    Some(Combination { modifiers, vk })
}

fn format_shortcut(modifiers: u32, key: &str) -> String {
    let mut shortcut = String::new();
    for (flag, name) in [
        (MOD_CONTROL, "Ctrl+"),
        (MOD_ALT, "Alt+"),
        (MOD_SHIFT, "Shift+"),
        (MOD_WIN, "Win+"),
    ] {
        if modifiers & flag != 0 {
            shortcut.push_str(name);
        }
    }
    shortcut.push_str(key);
    shortcut
}

const NAMED_KEYS: [(&str, u16); 16] = [
    ("Left", VK_LEFT),
    ("Right", VK_RIGHT),
    ("Up", VK_UP),
    ("Down", VK_DOWN),
    ("PageUp", VK_PRIOR),
    ("PageDown", VK_NEXT),
    ("Home", VK_HOME),
    ("End", VK_END),
    ("Insert", VK_INSERT),
    ("Delete", VK_DELETE),
    ("Space", VK_SPACE),
    ("Enter", VK_RETURN),
    ("Tab", VK_TAB),
    ("Escape", VK_ESCAPE),
    ("Backspace", VK_BACK),
    ("Return", VK_RETURN),
];

fn virtual_key(key: &str) -> Option<u32> {
    let key = key.trim();
    if let [character] = key.as_bytes() {
        return character
            .is_ascii_alphanumeric()
            .then(|| u32::from(character.to_ascii_uppercase()));
    }
    if let Some(number) = key
        .strip_prefix(['F', 'f'])
        .and_then(|key| key.parse::<u32>().ok())
    {
        return (1..=11)
            .contains(&number)
            .then(|| u32::from(VK_F1) + number - 1);
    }
    NAMED_KEYS
        .iter()
        .find_map(|(name, vk)| name.eq_ignore_ascii_case(key).then_some(u32::from(*vk)))
}

fn key_name(vk: u32) -> String {
    if (u32::from(VK_F1)..u32::from(VK_F1) + 11).contains(&vk) {
        return format!("F{}", vk - u32::from(VK_F1) + 1);
    }
    NAMED_KEYS
        .iter()
        .find_map(|(name, value)| (u32::from(*value) == vk).then_some(*name))
        .map_or_else(|| (vk as u8 as char).to_string(), str::to_owned)
}

pub fn book_icon() -> windows_sys::Win32::UI::WindowsAndMessaging::HICON {
    use windows_sys::Win32::UI::WindowsAndMessaging::CreateIcon;

    const PIXELS: [&[u8; 16]; 16] = [
        b"................",
        b"...bbbbbbbbbb...",
        b"..bggggggggggb..",
        b".bggggggggggggb.",
        b".bggwwwggwwwggb.",
        b".bgwwwwggwwwwgb.",
        b".bgwppwppwppwgb.",
        b".bgwwwwppwwwwgb.",
        b".bgwppwppwppwgb.",
        b".bgwwwwppwwwwgb.",
        b".bgwwwwggwwwwgb.",
        b".bggggwwwwggggb.",
        b".bggggggggggggb.",
        b"..bggggggggggb..",
        b"...bbbbbbbbbb...",
        b"................",
    ];
    let mut and_mask = [[0_u8; 2]; 16];
    let mut bgra = [[[0_u8; 4]; 16]; 16];
    for (row, pixels) in PIXELS.iter().enumerate() {
        for (column, pixel) in pixels.iter().enumerate() {
            let color: u32 = match pixel {
                b'b' => 0xFF0C_4934,
                b'g' => 0xFF17_8A5D,
                b'w' => 0xFFFF_FDF2,
                b'p' => 0xFFA4_CBB2,
                _ => {
                    and_mask[row][column / 8] |= 0x80 >> (column % 8);
                    continue;
                }
            };
            bgra[row][column] = color.to_le_bytes();
        }
    }
    unsafe {
        CreateIcon(
            null_mut(),
            16,
            16,
            1,
            32,
            and_mask.as_ptr().cast(),
            bgra.as_ptr().cast(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_round_trip() {
        for key in crate::Config::default()
            .keys
            .into_iter()
            .chain(["Alt+F8".into(), "Ctrl+Shift+PageDown".into()])
        {
            let combination = parse_shortcut(&key).unwrap();
            assert_eq!(
                format_shortcut(combination.modifiers, &key_name(combination.vk)),
                key
            );
        }
        assert!(parse_shortcut("Ctrl+Ctrl+A").is_none());
        assert!(parse_shortcut("Ctrl+F12").is_none());
    }

    #[test]
    fn rejects_duplicate_bindings() {
        let mut worker = Hotkeys { worker: None };
        let mut keys = crate::Config::default().keys;
        keys[1] = "alt+control+left".into();
        assert!(worker.set(&keys).unwrap_err().contains("重复"));
    }
}
