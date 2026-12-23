use windows::Win32::UI::WindowsAndMessaging::{CreateIconFromResourceEx, HICON, LR_DEFAULTCOLOR};

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

const ICON_BYTES: &[u8] = include_bytes!("../../../assets/icon.ico");

/// Build an HICON from an image entry inside the embedded multi-size ICO.
/// Picks the entry closest to `desired` (preferring >= desired).
pub fn load_app_icon(desired: i32) -> Option<HICON> {
    let data = ICON_BYTES;
    if data.len() < 6 {
        return None;
    }
    let count = u16::from_le_bytes([data[4], data[5]]) as usize;
    let mut best: Option<(i32, usize, usize)> = None;
    for i in 0..count {
        let off = 6 + i * 16;
        if off + 16 > data.len() {
            break;
        }
        let w = if data[off] == 0 { 256 } else { data[off] as i32 };
        let size = u32::from_le_bytes([data[off + 8], data[off + 9], data[off + 10], data[off + 11]]) as usize;
        let img_off = u32::from_le_bytes([data[off + 12], data[off + 13], data[off + 14], data[off + 15]]) as usize;
        if img_off + size > data.len() {
            continue;
        }
        let score = if w >= desired { w - desired } else { (desired - w) * 4 };
        if best.map(|(b, _, _)| score < b).unwrap_or(true) {
            best = Some((score, img_off, size));
        }
    }
    let (_, img_off, size) = best?;
    unsafe {
        CreateIconFromResourceEx(&data[img_off..img_off + size], true, 0x0003_0000, desired, desired, LR_DEFAULTCOLOR).ok()
    }
}

/// True when Windows apps should use the dark theme.
pub fn system_is_dark() -> bool {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    let sub = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let value = wide("AppsUseLightTheme");
    let mut data: u32 = 1;
    let mut size = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            windows::core::PCWSTR(sub.as_ptr()),
            windows::core::PCWSTR(value.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut data as *mut u32 as *mut core::ffi::c_void),
            Some(&mut size),
        )
    };
    if status == ERROR_SUCCESS {
        data == 0
    } else {
        false
    }
}
