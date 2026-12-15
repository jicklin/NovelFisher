use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::{
        BitBlt, CAPTUREBLT, CLR_INVALID, ClientToScreen, CreateCompatibleBitmap,
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetPixel, ReleaseDC, SRCCOPY,
        SelectObject,
    },
    System::{
        StationsAndDesktops::{GetThreadDesktop, GetUserObjectInformationW, UOI_IO},
        Threading::GetCurrentThreadId,
    },
    UI::WindowsAndMessaging::{GetClientRect, IsIconic, IsWindowVisible},
};

fn luminance(rgb: u32) -> f32 {
    let linear = |channel: u32| {
        let value = (channel & 255) as f32 / 255.;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(rgb >> 16) + 0.7152 * linear(rgb >> 8) + 0.0722 * linear(rgb)
}

pub fn for_background(rgb: u32) -> u32 {
    foreground(luminance(rgb), None)
}

fn foreground(light: f32, previous: Option<u32>) -> u32 {
    let threshold = match previous {
        Some(0) => 0.15,
        Some(_) => 0.21,
        None => 0.179,
    };
    if light >= threshold { 0 } else { 0xffffff }
}

pub fn desktop_active() -> bool {
    let mut active = 0i32;
    unsafe {
        let desktop = GetThreadDesktop(GetCurrentThreadId());
        GetUserObjectInformationW(
            desktop,
            UOI_IO,
            (&raw mut active).cast(),
            size_of::<i32>() as u32,
            null_mut(),
        ) != 0
            && active != 0
    }
}

fn sample_row(
    memory: windows_sys::Win32::Graphics::Gdi::HDC,
    width: i32,
    previous: Option<u32>,
) -> Option<u32> {
    let mut samples = Vec::with_capacity(9);
    for column in 1..=9 {
        let pixel = unsafe { GetPixel(memory, width * column / 10, 0) };
        if pixel != CLR_INVALID {
            samples.push(luminance(pixel.swap_bytes() >> 8));
        }
    }
    samples.sort_unstable_by(f32::total_cmp);
    samples
        .get(samples.len() / 2)
        .map(|light| foreground(*light, previous))
}

pub fn sample(handle: isize, previous: Option<u32>) -> Option<u32> {
    if !desktop_active() {
        return None;
    }
    let hwnd = handle as HWND;
    let mut origin = POINT::default();
    let mut bounds = RECT::default();
    unsafe {
        if IsWindowVisible(hwnd) == 0
            || IsIconic(hwnd) != 0
            || GetClientRect(hwnd, &mut bounds) == 0
            || bounds.right < 12
            || bounds.bottom < 6
            || ClientToScreen(hwnd, &mut origin) == 0
        {
            return None;
        }
        let screen = GetDC(null_mut());
        if screen.is_null() {
            return None;
        }
        let memory = CreateCompatibleDC(screen);
        if memory.is_null() {
            ReleaseDC(null_mut(), screen);
            return None;
        }
        let bitmap = CreateCompatibleBitmap(screen, bounds.right, 1);
        let mut result = None;
        if !bitmap.is_null() {
            let previous_bitmap = SelectObject(memory, bitmap);
            if !previous_bitmap.is_null() {
                if BitBlt(
                    memory,
                    0,
                    0,
                    bounds.right,
                    1,
                    screen,
                    origin.x,
                    origin.y + 1,
                    SRCCOPY | CAPTUREBLT,
                ) != 0
                {
                    result = sample_row(memory, bounds.right, previous);
                }
                SelectObject(memory, previous_bitmap);
            }
            DeleteObject(bitmap);
        }
        DeleteDC(memory);
        ReleaseDC(null_mut(), screen);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_black_and_white_with_outliers() {
        use windows_sys::Win32::Graphics::Gdi::{BLACKNESS, PatBlt, WHITENESS};
        unsafe {
            let memory = CreateCompatibleDC(null_mut());
            let bitmap = CreateCompatibleBitmap(memory, 100, 1);
            let original = SelectObject(memory, bitmap);
            assert!(!original.is_null());
            for (base, mark, expected) in
                [(WHITENESS, BLACKNESS, 0), (BLACKNESS, WHITENESS, 0xffffff)]
            {
                PatBlt(memory, 0, 0, 100, 1, base);
                PatBlt(memory, 10, 0, 25, 1, mark);
                assert_eq!(
                    sample_row(memory, 100, Some(0xffffff ^ expected)),
                    Some(expected)
                );
            }
            SelectObject(memory, original);
            DeleteObject(bitmap);
            DeleteDC(memory);
        }
    }

    #[test]
    fn chooses_contrast_and_avoids_flicker_near_mid_gray() {
        assert_eq!(for_background(0xffffff), 0);
        assert_eq!(for_background(0xf8f7f2), 0);
        assert_eq!(for_background(0), 0xffffff);
        assert_eq!(for_background(0x1e1e1e), 0xffffff);
        assert_eq!(foreground(0.18, Some(0)), 0);
        assert_eq!(foreground(0.18, Some(0xffffff)), 0xffffff);
    }
}
