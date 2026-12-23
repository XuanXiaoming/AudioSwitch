use crate::osd;
use audioswitch_core::winutil::{load_app_icon, system_is_dark, wide};
use audioswitch_core::audio::{AudioHandle, WM_AUDIO_EVENT, WM_DEFAULT_EVENT};
use audioswitch_core::autostart;
use audioswitch_core::config::{self, Config, Flow};
use audioswitch_core::hotkey::KeyCombo;
use audioswitch_core::i18n::{Lang, tr};
use audioswitch_core::rules::{Device, SwitchEngine};
use std::collections::HashMap;
use windows::Win32::Foundation::{GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::Input::KeyboardAndMouse::{HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey};
use windows::Win32::UI::Shell::{NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CREATESTRUCTW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, GWLP_USERDATA, GetCursorPos, GetMessageW, GetWindowLongPtrW, HMENU, MF_CHECKED,
    MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, MSG, PostMessageW, PostQuitMessage, RegisterClassExW,
    RegisterWindowMessageW, SetForegroundWindow, SetWindowLongPtrW, TrackPopupMenu,
    TranslateMessage, TPM_RIGHTBUTTON, TPM_RETURNCMD, WINDOW_EX_STYLE,
    WM_APP, WM_CONTEXTMENU, WM_DESTROY, WM_ENDSESSION, WM_HOTKEY, WM_LBUTTONDBLCLK, WM_NCCREATE, WM_NULL,
    WM_POWERBROADCAST, WM_RBUTTONUP, WM_TIMER, WNDCLASSEXW, WS_OVERLAPPED,
};
use windows::core::PCWSTR;

const TRAY_CLASS: &str = "AudioSwitchTray";
const WM_TRAY: u32 = WM_APP + 1;
const WM_RELOAD_CONFIG: u32 = WM_APP + 2;
const TIMER_DEBOUNCE: usize = 1;
const TIMER_DEFAULT: usize = 2;
const TIMER_VERIFY: usize = 3;
const TRAY_UID: u32 = 1;

const HK_OUTPUT_NEXT: i32 = 1;
const HK_OUTPUT_PREV: i32 = 2;
const HK_INPUT_NEXT: i32 = 3;
const HK_INPUT_PREV: i32 = 4;

const MENU_OUTPUT_BASE: u32 = 1000;
const MENU_INPUT_BASE: u32 = 2000;
const MENU_OPEN_MAIN: u32 = 9001;
const MENU_EXIT: u32 = 9002;

pub struct Core {
    hwnd: HWND,
    config: Config,
    lang: Lang,
    audio: AudioHandle,
    engine: SwitchEngine,
    tray_icon: Option<windows::Win32::UI::WindowsAndMessaging::HICON>,
    tray_added: bool,
    taskbar_created_msg: u32,
    /// Last defaults shown to (or baselined for) the user, per flow.
    announced_defaults: HashMap<Flow, Option<String>>,
    /// A device event is waiting for the auto-switch debounce to fire.
    pending_auto: bool,
    /// A default change arrived while automatic evaluation was pending.
    default_dirty: bool,
    /// Automatic targets waiting for a post-switch verification (device key).
    pending_auto_verify: Vec<(Flow, String)>,
    verify_round: u8,
}

impl Core {
    fn new(hwnd: HWND, mut config: Config, audio: AudioHandle) -> Self {
        let snapshot = audio.snapshot().unwrap_or_default();
        let announced_defaults = snapshot.defaults.clone();
        let engine = SwitchEngine::new(snapshot);
        if config.debounce_ms < 100 || config.debounce_ms > 5000 {
            config.debounce_ms = 600;
        }
        let lang = Lang::resolve(config.language);
        let tray_icon = load_app_icon(32);
        Self {
            hwnd,
            config,
            lang,
            audio,
            engine,
            tray_icon,
            tray_added: false,
            taskbar_created_msg: unsafe { RegisterWindowMessageW(windows::core::w!("TaskbarCreated")) },
            announced_defaults,
            pending_auto: false,
            default_dirty: false,
            pending_auto_verify: Vec::new(),
            verify_round: 0,
        }
    }

    fn add_tray_icon(&mut self) {
        if self.tray_added {
            return;
        }
        unsafe {
            let mut nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: TRAY_UID,
                uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
                uCallbackMessage: WM_TRAY,
                hIcon: self.tray_icon.unwrap_or_default(),
                ..Default::default()
            };
            let tip = wide("AudioSwitch");
            for (dst, src) in nid.szTip.iter_mut().zip(tip.iter()) {
                *dst = *src;
            }
            if Shell_NotifyIconW(NIM_ADD, &nid).as_bool() {
                self.tray_added = true;
            }
        }
    }

    fn remove_tray_icon(&mut self) {
        if self.tray_added {
            unsafe {
                let nid = NOTIFYICONDATAW {
                    cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                    hWnd: self.hwnd,
                    uID: TRAY_UID,
                    ..Default::default()
                };
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            }
            self.tray_added = false;
        }
    }

    fn set_tray_tip(&self, tip: &str) {
        if !self.tray_added {
            return;
        }
        unsafe {
            let mut nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: TRAY_UID,
                uFlags: NIF_TIP,
                ..Default::default()
            };
            let w = wide(tip);
            for (dst, src) in nid.szTip.iter_mut().zip(w.iter()) {
                *dst = *src;
            }
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    fn register_hotkeys(&mut self) {
        unsafe {
            for id in [HK_OUTPUT_NEXT, HK_OUTPUT_PREV, HK_INPUT_NEXT, HK_INPUT_PREV] {
                let _ = UnregisterHotKey(Some(self.hwnd), id);
            }
            let entries = [
                (HK_OUTPUT_NEXT, self.config.hotkeys.output_next.clone()),
                (HK_OUTPUT_PREV, self.config.hotkeys.output_prev.clone()),
                (HK_INPUT_NEXT, self.config.hotkeys.input_next.clone()),
                (HK_INPUT_PREV, self.config.hotkeys.input_prev.clone()),
            ];
            for (id, text) in entries {
                if let Ok(combo) = KeyCombo::parse(&text) {
                    let mods = combo.mods.win32_bits() | MOD_NOREPEAT.0;
                    if RegisterHotKey(Some(self.hwnd), id, HOT_KEY_MODIFIERS(mods), combo.key.vk() as u32).is_err() {
                        log_error(&format!("hotkey conflict: {text}"));
                    }
                }
            }
        }
    }

    fn open_settings(&self) {
        let exe = autostart::current_exe();
        let settings = exe
            .parent()
            .map(|dir| dir.join("AudioSwitchSettings.exe"))
            .unwrap_or_else(|| std::path::PathBuf::from("AudioSwitchSettings.exe"));
        match std::process::Command::new(settings).spawn() {
            Ok(_) => {}
            Err(e) => log_error(&format!("open settings failed: {e}")),
        }
    }

    fn schedule_debounce(&mut self) {
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(Some(self.hwnd), TIMER_DEBOUNCE);
            let _ = windows::Win32::UI::WindowsAndMessaging::SetTimer(Some(self.hwnd), TIMER_DEBOUNCE, self.config.debounce_ms as u32, None);
        }
    }

    fn evaluate(&mut self) {
        let Ok(snapshot) = self.audio.snapshot() else {
            return;
        };
        let actions = self.engine.evaluate(snapshot, &self.config, self.config.auto_switch);
        for action in actions {
            let audioswitch_core::rules::Action::Switch { flow, id, key, auto: _ } = action;
            match self.audio.set_default_for(flow, &id) {
                Ok(()) => self.pending_auto_verify.push((flow, key)),
                Err(e) => log_error(&format!("auto switch failed: {e}")),
            }
        }
        // Announce through the debounced path so a transient intermediate default
        // never reaches the OSD, and verify shortly afterwards that the target stuck.
        self.schedule_default_check();
        if !self.pending_auto_verify.is_empty() {
            self.schedule_verify();
        }
    }

    /// After an automatic switch, re-check the actual OS default. Some endpoints
    /// report ACTIVE while the physical device is unavailable; Windows (or the
    /// driver) can silently roll the default back. In that case drop the stale
    /// device from the fallback history and announce the real default.
    fn verify_auto_switches(&mut self) {
        let pending = std::mem::take(&mut self.pending_auto_verify);
        if pending.is_empty() {
            return;
        }
        let mut still_ok: Vec<(Flow, String)> = Vec::new();
        if let Ok(snapshot) = self.audio.snapshot() {
            for (flow, key) in pending {
                let default_id = snapshot.defaults.get(&flow).cloned().flatten();
                let actual_key = default_id
                    .as_deref()
                    .and_then(|id| snapshot.devices.iter().find(|d| d.flow == flow && d.id == id))
                    .map(|d| d.key.clone());
                if actual_key.as_deref() != Some(key.as_str()) {
                    log_error(&format!(
                        "auto switch did not stick: flow={flow:?} wanted={key} actual={:?}",
                        actual_key
                    ));
                    self.engine.forget(flow, &key);
                } else {
                    still_ok.push((flow, key));
                }
            }
        }
        // Check once more a bit later: Bluetooth/USB stacks can roll a default back
        // several hundred milliseconds after the initial switch.
        if !still_ok.is_empty() && self.verify_round == 0 {
            self.verify_round = 1;
            self.pending_auto_verify = still_ok;
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::SetTimer(Some(self.hwnd), TIMER_VERIFY, 1200, None);
            }
        } else {
            self.verify_round = 0;
            self.pending_auto_verify.clear();
        }
        self.announce_defaults();
    }

    /// Compare the OS defaults with what the user has been told and show an OSD
    /// for every changed flow. This is the single place that produces OSDs, so
    /// manual hotkeys, automatic fallback and changes made outside the app
    /// (Windows Settings, other tools) all behave the same way.
    fn announce_defaults(&mut self) {
        let Ok(snapshot) = self.audio.snapshot() else {
            return;
        };
        for flow in [Flow::Output, Flow::Input] {
            let current = snapshot.defaults.get(&flow).cloned().flatten();
            let previous = self.announced_defaults.get(&flow).cloned().flatten();
            if current != previous {
                self.announced_defaults.insert(flow, current.clone());
                if let Some(id) = current.as_deref() {
                    self.engine.set_default(flow, Some(id.to_string()));
                    if let Some(dev) = snapshot.devices.iter().find(|d| d.flow == flow && d.id == id) {
                        if self.config.osd {
                            self.show_osd(flow, &dev.name, false);
                        }
                    }
                }
            }
        }
        self.update_tray_tip();
    }

    fn schedule_default_check(&mut self) {
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(Some(self.hwnd), TIMER_DEFAULT);
            let _ = windows::Win32::UI::WindowsAndMessaging::SetTimer(Some(self.hwnd), TIMER_DEFAULT, 180, None);
        }
    }

    fn schedule_verify(&mut self) {
        self.verify_round = 0;
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(Some(self.hwnd), TIMER_VERIFY);
            let _ = windows::Win32::UI::WindowsAndMessaging::SetTimer(Some(self.hwnd), TIMER_VERIFY, 600, None);
        }
    }

    fn update_tray_tip(&self) {
        let mut lines = vec!["AudioSwitch".to_string()];
        for flow in [Flow::Output, Flow::Input] {
            let key = match flow {
                Flow::Output => "tray.output",
                Flow::Input => "tray.input",
            };
            let name = self
                .engine
                .default_id(flow)
                .and_then(|id| self.engine.active_devices(flow).iter().find(|d| d.id == id))
                .map(|d| d.name.clone())
                .unwrap_or_else(|| "-".to_string());
            lines.push(format!("{}: {}", tr(self.lang, key), name));
        }
        let tip: String = lines.join("\n").chars().take(120).collect();
        self.set_tray_tip(&tip);
    }

    fn show_osd(&self, flow: Flow, name: &str, auto: bool) {
        let key = match flow {
            Flow::Output => "tray.output",
            Flow::Input => "tray.input",
        };
        let dark = match self.config.theme {
            config::ThemePref::Dark => true,
            config::ThemePref::Light => false,
            config::ThemePref::System => system_is_dark(),
        };
        osd::show(flow, tr(self.lang, key), name, dark, auto);
    }

    fn manual_select(&mut self, flow: Flow, key: &str) {
        let Some(dev) = self.engine.active_devices(flow).iter().find(|d| d.key == key).cloned() else {
            return;
        };
        // Give immediate visual feedback, then perform the COM switch.
        self.engine.on_manual(flow, &dev.key, &dev.id);
        self.announced_defaults.insert(flow, Some(dev.id.clone()));
        self.update_tray_tip();
        if self.config.osd {
            self.show_osd(flow, &dev.name, false);
        }
        if let Err(e) = self.audio.set_default_for(flow, &dev.id) {
            log_error(&format!("manual switch failed: {e}"));
            self.schedule_default_check();
        }
    }

    fn on_hotkey(&mut self, id: i32) {
        let (flow, delta) = match id {
            HK_OUTPUT_NEXT => (Flow::Output, 1),
            HK_OUTPUT_PREV => (Flow::Output, -1),
            HK_INPUT_NEXT => (Flow::Input, 1),
            HK_INPUT_PREV => (Flow::Input, -1),
            _ => return,
        };
        if let Some(dev) = self.engine.cycle(flow, &self.config, delta) {
            // Immediate OSD + state update so hotkeys feel instant; the COM call
            // follows right after and errors are reconciled by a default check.
            self.announced_defaults.insert(flow, Some(dev.id.clone()));
            self.update_tray_tip();
            if self.config.osd {
                self.show_osd(flow, &dev.name, false);
            }
            if let Err(e) = self.audio.set_default_for(flow, &dev.id) {
                log_error(&format!("hotkey switch failed: {e}"));
                self.schedule_default_check();
            }
        }
    }

    fn on_reload_config(&mut self) {
        self.config = config::load();
        if self.config.debounce_ms < 100 || self.config.debounce_ms > 5000 {
            self.config.debounce_ms = 600;
        }
        self.lang = Lang::resolve(self.config.language);
        let _ = autostart::sync(self.config.autostart);
        self.register_hotkeys();
        self.update_tray_tip();
    }

    fn reconcile(&mut self) {
        match self.audio.reconcile() {
            Ok(snapshot) => {
                self.announced_defaults = snapshot.defaults.clone();
                self.pending_auto_verify.clear();
                self.engine = SwitchEngine::new(snapshot);
                self.register_hotkeys();
                if !self.tray_added {
                    self.add_tray_icon();
                }
                self.update_tray_tip();
            }
            Err(e) => log_error(&format!("reconcile failed: {e}")),
        }
    }

    fn menu_devices(&self, flow: Flow) -> Vec<Device> {
        let mut list: Vec<Device> = Vec::new();
        let active = self.engine.active_devices(flow);
        for key in self.config.order(flow) {
            if let Some(d) = active.iter().find(|d| &d.key == key) {
                if !list.iter().any(|x| x.key == d.key) {
                    list.push(d.clone());
                }
            }
        }
        let mut rest: Vec<Device> = active
            .iter()
            .filter(|d| !list.iter().any(|x| x.key == d.key))
            .filter(|d| d.flow == Flow::Input || self.config.show_hfp || !d.is_hfp())
            .cloned()
            .collect();
        rest.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        list.extend(rest);
        list
    }

    fn show_tray_menu(&mut self) {
        unsafe {
            let root = CreatePopupMenu().unwrap_or_default();
            let out_menu = CreatePopupMenu().unwrap_or_default();
            let in_menu = CreatePopupMenu().unwrap_or_default();
            let outputs = self.menu_devices(Flow::Output);
            let inputs = self.menu_devices(Flow::Input);

            fill_device_menu(out_menu, &outputs, Flow::Output, &self.engine, MENU_OUTPUT_BASE, self.lang);
            fill_device_menu(in_menu, &inputs, Flow::Input, &self.engine, MENU_INPUT_BASE, self.lang);

            let out_label = wide(tr(self.lang, "tray.output"));
            let in_label = wide(tr(self.lang, "tray.input"));
            let _ = AppendMenuW(root, MF_POPUP, out_menu.0 as usize, PCWSTR(out_label.as_ptr()));
            let _ = AppendMenuW(root, MF_POPUP, in_menu.0 as usize, PCWSTR(in_label.as_ptr()));
            let _ = AppendMenuW(root, MF_SEPARATOR, 0, None);
            let open_label = wide(tr(self.lang, "tray.open_main"));
            let exit_label = wide(tr(self.lang, "tray.exit"));
            let _ = AppendMenuW(root, MF_STRING, MENU_OPEN_MAIN as usize, PCWSTR(open_label.as_ptr()));
            let _ = AppendMenuW(root, MF_STRING, MENU_EXIT as usize, PCWSTR(exit_label.as_ptr()));

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.hwnd);
            let cmd = TrackPopupMenu(root, TPM_RIGHTBUTTON | TPM_RETURNCMD, pt.x, pt.y, Some(0), self.hwnd, None);
            let _ = PostMessageW(Some(self.hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(root);

            let cmd = cmd.0 as u32;
            match cmd {
                0 => {}
                MENU_OPEN_MAIN => self.open_settings(),
                MENU_EXIT => {
                    let _ = DestroyWindow(self.hwnd);
                }
                c if c >= MENU_OUTPUT_BASE && c < MENU_OUTPUT_BASE + 500 => {
                    if let Some(dev) = outputs.get((c - MENU_OUTPUT_BASE) as usize) {
                        self.manual_select(Flow::Output, &dev.key);
                    }
                }
                c if c >= MENU_INPUT_BASE && c < MENU_INPUT_BASE + 500 => {
                    if let Some(dev) = inputs.get((c - MENU_INPUT_BASE) as usize) {
                        self.manual_select(Flow::Input, &dev.key);
                    }
                }
                _ => {}
            }
        }
    }
}

unsafe fn fill_device_menu(menu: HMENU, devices: &[Device], flow: Flow, engine: &SwitchEngine, base: u32, lang: Lang) {
    unsafe {
        if devices.is_empty() {
            let text = wide(tr(lang, "devices.none"));
            let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, PCWSTR(text.as_ptr()));
            return;
        }
        let current = engine.default_id(flow);
        for (i, dev) in devices.iter().enumerate() {
            let w = wide(&dev.name);
            let flags = if Some(dev.id.as_str()) == current { MF_STRING | MF_CHECKED } else { MF_STRING };
            let _ = AppendMenuW(menu, flags, (base + i as u32) as usize, PCWSTR(w.as_ptr()));
        }
    }
}

fn log_error(msg: &str) {
    use std::io::Write;
    let dir = config::config_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("core.log")) {
        let _ = writeln!(f, "{msg}");
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_NCCREATE {
            let cs = lparam.0 as *const CREATESTRUCTW;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (*cs).lpCreateParams as isize);
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Core;
        if ptr.is_null() {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        let core = &mut *ptr;

        if msg == core.taskbar_created_msg && core.taskbar_created_msg != 0 {
            core.tray_added = false;
            core.add_tray_icon();
            return LRESULT(0);
        }

        match msg {
            WM_TRAY => {
                let event = (lparam.0 as u32) & 0xFFFF;
                match event {
                    WM_RBUTTONUP | WM_CONTEXTMENU => core.show_tray_menu(),
                    WM_LBUTTONDBLCLK => core.open_settings(),
                    _ => {}
                }
                LRESULT(0)
            }
            WM_HOTKEY => {
                core.on_hotkey(wparam.0 as i32);
                LRESULT(0)
            }
            WM_AUDIO_EVENT => {
                core.pending_auto = true;
                core.schedule_debounce();
                LRESULT(0)
            }
            WM_DEFAULT_EVENT => {
                if core.pending_auto {
                    core.default_dirty = true;
                } else {
                    core.schedule_default_check();
                }
                LRESULT(0)
            }
            WM_TIMER => {
                if wparam.0 == TIMER_DEBOUNCE {
                    let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(Some(hwnd), TIMER_DEBOUNCE);
                    core.pending_auto = false;
                    core.default_dirty = false;
                    core.evaluate();
                } else if wparam.0 == TIMER_DEFAULT {
                    let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(Some(hwnd), TIMER_DEFAULT);
                    if !core.pending_auto {
                        core.announce_defaults();
                    }
                    core.default_dirty = false;
                } else if wparam.0 == TIMER_VERIFY {
                    let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(Some(hwnd), TIMER_VERIFY);
                    core.verify_auto_switches();
                }
                LRESULT(0)
            }
            WM_RELOAD_CONFIG => {
                core.on_reload_config();
                LRESULT(0)
            }
            WM_POWERBROADCAST => {
                const PBT_APMRESUMESUSPEND: usize = 0x0007;
                const PBT_APMRESUMEAUTOMATIC: usize = 0x0012;
                if wparam.0 == PBT_APMRESUMEAUTOMATIC || wparam.0 == PBT_APMRESUMESUSPEND {
                    core.reconcile();
                }
                LRESULT(1)
            }
            WM_ENDSESSION => {
                core.remove_tray_icon();
                LRESULT(0)
            }
            WM_DESTROY => {
                core.remove_tray_icon();
                osd::destroy();
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

pub fn run(autostart_launch: bool) -> i32 {
    unsafe {
        // The GPUI manifest already sets PerMonitorV2; this is a no-op when it is
        // active and makes the core standalone-safe otherwise.
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // Single instance: the second launch silently exits.
        let _mutex = match CreateMutexW(None, false, windows::core::w!("Local\\AudioSwitch.Core")) {
            Ok(h) => {
                if GetLastError().0 == windows::Win32::Foundation::ERROR_ALREADY_EXISTS.0 {
                    return 0;
                }
                h
            }
            Err(_) => return 1,
        };

        let first_run = !config::config_path().exists();
        let cfg = config::load();
        if first_run {
            let _ = config::save(&cfg);
        }
        let _ = autostart::sync(cfg.autostart);

        let hinstance = match GetModuleHandleW(None) {
            Ok(h) => h,
            Err(_) => return 1,
        };
        let class = wide(TRAY_CLASS);
        let icon = load_app_icon(32);
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: hinstance.into(),
            hIcon: icon.unwrap_or_default(),
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        RegisterClassExW(&wc);

        let hwnd = match CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(class.as_ptr()),
            windows::core::w!("AudioSwitch Core"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(HINSTANCE(hinstance.0)),
            None,
        ) {
            Ok(h) => h,
            Err(_) => return 1,
        };

        let audio = audioswitch_core::audio::spawn_audio_thread(hwnd.0 as isize);
        let mut core = Box::new(Core::new(hwnd, cfg, audio));
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, &mut *core as *mut Core as isize);
        core.add_tray_icon();
        core.register_hotkeys();
        core.update_tray_tip();

        // First run opens the main window once. Later launches stay in the tray when
        // "Start minimized to tray" is on, and open the window when it is off.
        if first_run || (!autostart_launch && !core.config.start_minimized) {
            core.open_settings();
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        core.remove_tray_icon();
        drop(core);
        0
    }
}

