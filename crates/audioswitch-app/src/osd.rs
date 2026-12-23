use audioswitch_core::config::Flow;
use audioswitch_core::winutil::wide;
use std::cell::RefCell;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, CreateFontW, CreateSolidBrush, DEFAULT_CHARSET, DEFAULT_PITCH,
    DT_CALCRECT, DT_END_ELLIPSIS, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DeleteObject, DrawTextW, EndPaint, FW_SEMIBOLD, FillRect,
    GetDC, GetMonitorInfoW, HBRUSH, HDC, HFONT, InvalidateRect, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
    OUT_DEFAULT_PRECIS, PAINTSTRUCT, ReleaseDC, SelectObject, SetBkMode, SetTextColor, TRANSPARENT, UpdateWindow,
};
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetCursorPos, GetWindowLongPtrW, HTTRANSPARENT,
    KillTimer, LWA_ALPHA, RegisterClassExW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    SetLayeredWindowAttributes, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, WM_ERASEBKGND, WM_NCCREATE,
    WM_NCHITTEST, WM_PAINT, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{PCWSTR, w};

const OSD_CLASS: &str = "AudioSwitchOSD";
const FONT_FACE: &str = "Microsoft YaHei UI";
const SLOT_TIMER: usize = 1;

thread_local! {
    static MANAGER: RefCell<OsdManager> = RefCell::new(OsdManager::new());
}

struct OsdSlot {
    hwnd: HWND,
    visible: bool,
    label: String,
    name: String,
    dark: bool,
    alpha: u8,
    duration_ms: u32,
    scale: f32,
    flow: Flow,
    width: i32,
    height: i32,
}

struct OsdManager {
    output: Option<Box<OsdSlot>>,
    input: Option<Box<OsdSlot>>,
    /// Work area (physical pixels) of the monitor where the cursor was when the
    /// latest notification was requested.
    work: RECT,
}

impl OsdManager {
    fn new() -> Self {
        Self {
            output: None,
            input: None,
            work: RECT { left: 0, top: 0, right: 1920, bottom: 1080 },
        }
    }

    fn slot(&self, flow: Flow) -> Option<&OsdSlot> {
        match flow {
            Flow::Output => self.output.as_deref(),
            Flow::Input => self.input.as_deref(),
        }
    }

    fn slot_mut(&mut self, flow: Flow) -> &mut Option<Box<OsdSlot>> {
        match flow {
            Flow::Output => &mut self.output,
            Flow::Input => &mut self.input,
        }
    }

    /// Stack visible notifications bottom-up: input at the bottom, output above it
    /// when both are visible. A single visible slot always sits at the anchor.
    fn layout(&mut self) {
        let scale = [self.output.as_deref(), self.input.as_deref()]
            .into_iter()
            .flatten()
            .find(|s| s.visible)
            .map(|s| s.scale)
            .unwrap_or(1.0);
        let gap = (10.0 * scale) as i32;
        let margin = (96.0 * scale) as i32;
        let mut bottom = self.work.bottom - margin;
        for flow in [Flow::Input, Flow::Output] {
            let Some(slot) = self.slot(flow) else {
                continue;
            };
            if !slot.visible {
                continue;
            }
            let width = slot.width;
            let height = slot.height;
            let hwnd = slot.hwnd;
            let alpha = slot.alpha;
            let x = self.work.left + (self.work.right - self.work.left - width) / 2;
            let y = bottom - height;
            bottom = y - gap;
            unsafe {
                let _ = SetWindowPos(hwnd, Some(windows::Win32::UI::WindowsAndMessaging::HWND_TOPMOST), x, y, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA);
                let corner: u32 = 2; // DWMWCP_ROUND
                let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &corner as *const u32 as *const core::ffi::c_void, std::mem::size_of::<u32>() as u32);
            }
        }
    }
}

pub fn show(flow: Flow, label: &str, name: &str, dark: bool, auto: bool) {
    MANAGER.with(|cell| {
        let mut mgr = cell.borrow_mut();
        if mgr.slot(flow).is_none() {
            let mut boxed = Box::new(OsdSlot {
                hwnd: HWND::default(),
                visible: false,
                label: String::new(),
                name: String::new(),
                dark,
                alpha: 240,
                duration_ms: 1500,
                scale: {
                    let dpi = unsafe { GetDpiForSystem() };
                    if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 }
                },
                flow,
                width: 10,
                height: 10,
            });
            let ptr = &mut *boxed as *mut OsdSlot as *mut core::ffi::c_void;
            match create_window(ptr) {
                Ok(hwnd) => {
                    boxed.hwnd = hwnd;
                    *mgr.slot_mut(flow) = Some(boxed);
                }
                Err(_) => return,
            }
        }

        unsafe {
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let monitor = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(monitor, &mut mi);
            mgr.work = mi.rcWork;
        }

        let (hwnd, duration) = {
            let Some(slot) = mgr.slot_mut(flow) else {
                return;
            };
            slot.label = label.to_string();
            slot.name = name.to_string();
            slot.dark = dark;
            slot.flow = flow;
            slot.alpha = if auto { 215 } else { 248 };
            slot.duration_ms = if auto { 1800 } else { 1600 };
            slot.visible = true;
            let (w, h) = measure_slot(slot);
            slot.width = w;
            slot.height = h;
            (slot.hwnd, slot.duration_ms)
        };
        mgr.layout();
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, true);
            let _ = UpdateWindow(hwnd);
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = KillTimer(Some(hwnd), SLOT_TIMER);
            let _ = SetTimer(Some(hwnd), SLOT_TIMER, duration, None);
        }
    });
}

pub fn destroy() {
    MANAGER.with(|cell| {
        let mut mgr = cell.borrow_mut();
        for flow in [Flow::Output, Flow::Input] {
            if let Some(slot) = mgr.slot_mut(flow).take() {
                unsafe {
                    let _ = DestroyWindow(slot.hwnd);
                }
            }
        }
    });
}

fn create_slot_fonts(scale: f32) -> (HFONT, HFONT) {
    let face = wide(FONT_FACE);
    unsafe {
        let label_font = CreateFontW(
            (17.0 * scale) as i32, 0, 0, 0, FW_SEMIBOLD.0 as i32, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY, DEFAULT_PITCH.0 as u32, PCWSTR(face.as_ptr()),
        );
        let name_font = CreateFontW(
            (20.0 * scale) as i32, 0, 0, 0, FW_SEMIBOLD.0 as i32, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY, DEFAULT_PITCH.0 as u32, PCWSTR(face.as_ptr()),
        );
        (label_font, name_font)
    }
}

fn measure_slot(slot: &OsdSlot) -> (i32, i32) {
    unsafe {
        let (label_font, name_font) = create_slot_fonts(slot.scale);
        let hdc = GetDC(None);
        let label_w = measure(hdc, label_font, &slot.label);
        let name_w = measure(hdc, name_font, &slot.name);
        ReleaseDC(None, hdc);
        let _ = DeleteObject(label_font.into());
        let _ = DeleteObject(name_font.into());
        let s = slot.scale;
        let padding = (22.0 * s) as i32;
        let gap = (14.0 * s) as i32;
        let width = (padding * 2 + label_w + gap + name_w).clamp((240.0 * s) as i32, (620.0 * s) as i32);
        let height = (58.0 * s) as i32;
        (width, height)
    }
}

fn palette(flow: Flow, dark: bool) -> (COLORREF, COLORREF, COLORREF) {
    // Returns (background, direction label, device name). COLORREF is 0x00BBGGRR.
    if dark {
        let bg = COLORREF(0x001E_1C1C);
        let name = COLORREF(0x00F7_F5F5);
        let label = match flow {
            Flow::Output => COLORREF(0x00FA_A560), // #60A5FA blue
            Flow::Input => COLORREF(0x0080_DE4A),  // #4ADE80 green
        };
        (bg, label, name)
    } else {
        let bg = COLORREF(0x00FA_FAFC);
        let name = COLORREF(0x001B_1818);
        let label = match flow {
            Flow::Output => COLORREF(0x00EB_6325), // #2563EB blue
            Flow::Input => COLORREF(0x004A_A316),  // #16A34A green
        };
        (bg, label, name)
    }
}

unsafe fn measure(hdc: HDC, font: HFONT, text: &str) -> i32 {
    unsafe {
        let old = SelectObject(hdc, font.into());
        let mut rect = RECT::default();
        let mut w = wide(text);
        let len = w.len().saturating_sub(1);
        DrawTextW(hdc, &mut w[..len], &mut rect, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
        SelectObject(hdc, old);
        rect.right - rect.left
    }
}

fn create_window(lp_param: *mut core::ffi::c_void) -> Result<HWND, windows::core::Error> {
    unsafe {
        let hinstance = windows::Win32::System::LibraryLoader::GetModuleHandleW(None)?;
        let class = wide(OSD_CLASS);
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(osd_wndproc),
            hInstance: hinstance.into(),
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        let _ = RegisterClassExW(&wc);
        let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        let hwnd = CreateWindowExW(ex, PCWSTR(class.as_ptr()), w!("AudioSwitch"), WS_POPUP, 0, 0, 10, 10, None, None, Some(hinstance.into()), Some(lp_param))?;
        Ok(hwnd)
    }
}

unsafe extern "system" fn osd_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_NCCREATE => {
                let cs = lparam.0 as *const windows::Win32::UI::WindowsAndMessaging::CREATESTRUCTW;
                let ptr = (*cs).lpCreateParams;
                SetWindowLongPtrW(hwnd, windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA, ptr as isize);
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_ERASEBKGND => LRESULT(1),
            WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
            WM_TIMER => {
                let ptr = GetWindowLongPtrW(hwnd, windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA) as *mut OsdSlot;
                if !ptr.is_null() {
                    let slot = &mut *ptr;
                    let _ = KillTimer(Some(hwnd), SLOT_TIMER);
                    slot.visible = false;
                    let _ = ShowWindow(hwnd, SW_HIDE);
                    MANAGER.with(|cell| cell.borrow_mut().layout());
                }
                LRESULT(0)
            }
            WM_PAINT => {
                let ptr = GetWindowLongPtrW(hwnd, windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA) as *const OsdSlot;
                if ptr.is_null() {
                    return DefWindowProcW(hwnd, msg, wparam, lparam);
                }
                let slot = &*ptr;
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                let (bg, label_color, name_color) = palette(slot.flow, slot.dark);
                let brush: HBRUSH = CreateSolidBrush(bg);
                let mut full_rect = RECT::default();
                let _ = GetClientRect(hwnd, &mut full_rect);
                FillRect(hdc, &full_rect, brush);
                let _ = DeleteObject(brush.into());

                let (label_font, name_font) = create_slot_fonts(slot.scale);
                SetBkMode(hdc, TRANSPARENT);
                let label_w = measure(hdc, label_font, &slot.label);
                let sc = slot.scale;
                let pad = (22.0 * sc) as i32;
                let gap = (14.0 * sc) as i32;
                let h = full_rect.bottom;

                let old = SelectObject(hdc, label_font.into());
                SetTextColor(hdc, label_color);
                let mut r = RECT { left: pad, top: 0, right: pad + label_w + (4.0 * sc) as i32, bottom: h };
                let mut wl = wide(&slot.label);
                let len = wl.len().saturating_sub(1);
                DrawTextW(hdc, &mut wl[..len], &mut r, DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER);
                SelectObject(hdc, old);

                let old = SelectObject(hdc, name_font.into());
                SetTextColor(hdc, name_color);
                let mut r2 = RECT { left: pad + label_w + gap, top: 0, right: full_rect.right - pad, bottom: h };
                let mut wn = wide(&slot.name);
                let len = wn.len().saturating_sub(1);
                DrawTextW(hdc, &mut wn[..len], &mut r2, DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS | DT_VCENTER);
                SelectObject(hdc, old);

                let _ = DeleteObject(label_font.into());
                let _ = DeleteObject(name_font.into());
                let _ = EndPaint(hwnd, &ps);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}
