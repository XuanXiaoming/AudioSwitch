//! GPUI settings window. Runs in its own process (`AudioSwitchSettings.exe`)
//! so the resident tray process stays tiny.

use audioswitch_core::winutil::system_is_dark;
use audioswitch_core::audio::{AudioHandle, spawn_audio_thread};
use audioswitch_core::autostart;
use audioswitch_core::config::{self, Config, Flow, LanguagePref, RuleMode, ThemePref};
use audioswitch_core::hotkey::KeyCombo;
use audioswitch_core::i18n::{Lang, tr};
use audioswitch_core::rules::Device;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::radio::{Radio, RadioGroup};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme, StyledExt, Theme, ThemeMode, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use std::cell::RefCell;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::core::BOOL;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Input::KeyboardAndMouse::{HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowW, GetWindowTextW, GetWindowThreadProcessId, HWND_NOTOPMOST, HWND_TOPMOST, IsWindowVisible,
    PostMessageW, SetWindowPos, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_SHOWNORMAL,
};

const WM_RELOAD_CONFIG: u32 = 0x8000 + 2;
const TRAY_CLASS: &str = "AudioSwitchTray";
const GITHUB_URL: &str = "https://github.com/XuanXiaoming/AudioSwitch";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    General,
    Devices,
    Hotkeys,
    Guide,
    About,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HotkeyField {
    OutputNext,
    OutputPrev,
    InputNext,
    InputPrev,
}

impl HotkeyField {
    fn all() -> [HotkeyField; 4] {
        [Self::OutputNext, Self::OutputPrev, Self::InputNext, Self::InputPrev]
    }
    fn index(&self) -> usize {
        match self {
            Self::OutputNext => 0,
            Self::OutputPrev => 1,
            Self::InputNext => 2,
            Self::InputPrev => 3,
        }
    }
    fn label_key(&self) -> &'static str {
        match self {
            Self::OutputNext => "hotkeys.output_next",
            Self::OutputPrev => "hotkeys.output_prev",
            Self::InputNext => "hotkeys.input_next",
            Self::InputPrev => "hotkeys.input_prev",
        }
    }
}

fn get_hotkey(cfg: &Config, field: HotkeyField) -> &str {
    match field {
        HotkeyField::OutputNext => &cfg.hotkeys.output_next,
        HotkeyField::OutputPrev => &cfg.hotkeys.output_prev,
        HotkeyField::InputNext => &cfg.hotkeys.input_next,
        HotkeyField::InputPrev => &cfg.hotkeys.input_prev,
    }
}

fn set_hotkey(cfg: &mut Config, field: HotkeyField, value: String) {
    match field {
        HotkeyField::OutputNext => cfg.hotkeys.output_next = value,
        HotkeyField::OutputPrev => cfg.hotkeys.output_prev = value,
        HotkeyField::InputNext => cfg.hotkeys.input_next = value,
        HotkeyField::InputPrev => cfg.hotkeys.input_prev = value,
    }
}

struct SettingsView {
    focus_handle: FocusHandle,
    config: Config,
    lang: Lang,
    page: Page,
    snapshot_devices: Vec<Device>,
    snapshot_defaults: std::collections::HashMap<Flow, Option<String>>,
    audio: AudioHandle,
    recording: Option<HotkeyField>,
    hotkey_error: Option<&'static str>,
    pinned: bool,
}

impl SettingsView {
    fn new(cx: &mut Context<Self>) -> Self {
        let config = config::load();
        let lang = Lang::resolve(config.language);
        let audio = spawn_audio_thread(0);
        let snap = audio.snapshot().unwrap_or_default();
        let start_pinned = config.always_on_top;
        let view = Self {
            focus_handle: cx.focus_handle(),
            config,
            lang,
            page: Page::General,
            snapshot_devices: snap.devices,
            snapshot_defaults: snap.defaults,
            audio,
            recording: None,
            hotkey_error: None,
            pinned: start_pinned,
        };
        // Keep the current-device readout live while the window is open, so hotkey
        // or tray switches are reflected immediately.
        cx.spawn(async move |this, cx| {
            if start_pinned {
                cx.background_executor().timer(std::time::Duration::from_millis(80)).await;
                apply_topmost(true);
            }
            loop {
                cx.background_executor().timer(std::time::Duration::from_millis(400)).await;
                if this
                    .update(cx, |view, cx| {
                        // Only the Devices page shows live device state; polling elsewhere
                        // would wake the COM worker for nothing.
                        if view.page == Page::Devices {
                            view.poll_snapshot(cx);
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        view
    }

    fn poll_snapshot(&mut self, cx: &mut Context<Self>) {
        let Ok(snap) = self.audio.snapshot() else {
            return;
        };
        if snap.devices != self.snapshot_devices || snap.defaults != self.snapshot_defaults {
            self.snapshot_devices = snap.devices;
            self.snapshot_defaults = snap.defaults;
            cx.notify();
        }
    }

    fn set_pinned(&mut self, on: bool, cx: &mut Context<Self>) {
        self.pinned = on;
        self.config.always_on_top = on;
        apply_topmost(on);
        let _ = config::save(&self.config);
        cx.notify();
    }

    fn t(&self, key: &str) -> &'static str {
        tr(self.lang, key)
    }

    fn persist(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let _ = config::save(&self.config);
        let _ = autostart::sync(self.config.autostart);
        notify_core_reload();
        self.lang = Lang::resolve(self.config.language);
        apply_theme(self.config.theme, Some(window), cx);
        cx.notify();
    }

    fn refresh_devices(&mut self, cx: &mut Context<Self>) {
        let snap = self.audio.snapshot().unwrap_or_default();
        self.snapshot_devices = snap.devices;
        self.snapshot_defaults = snap.defaults;
        cx.notify();
    }

    fn default_device_name(&self, flow: Flow) -> String {
        let default_id = self.snapshot_defaults.get(&flow).cloned().flatten();
        default_id
            .and_then(|id| self.snapshot_devices.iter().find(|d| d.flow == flow && d.id == id))
            .map(|d| d.name.clone())
            .unwrap_or_else(|| "-".to_string())
    }

    fn displayed_devices(&self, flow: Flow) -> Vec<Device> {
        let active: Vec<Device> = self
            .snapshot_devices
            .iter()
            .filter(|d| d.flow == flow && d.active && (flow == Flow::Input || self.config.show_hfp || !d.is_hfp()))
            .cloned()
            .collect();
        let mut result: Vec<Device> = Vec::new();
        for key in self.config.order(flow) {
            if let Some(d) = active.iter().find(|d| &d.key == key) {
                if !result.iter().any(|r| &r.key == key) {
                    result.push(d.clone());
                }
            }
        }
        let mut rest: Vec<Device> = active.into_iter().filter(|d| !result.iter().any(|r| r.key == d.key)).collect();
        rest.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        result.extend(rest);
        result
    }

    fn move_device(&mut self, flow: Flow, key: &str, delta: i32, window: &mut Window, cx: &mut Context<Self>) {
        let displayed: Vec<String> = self.displayed_devices(flow).iter().map(|d| d.key.clone()).collect();
        *self.config.order_mut(flow) = displayed;
        self.config.move_in_order(flow, key, delta);
        self.persist(window, cx);
    }

    fn start_recording(&mut self, field: HotkeyField, window: &mut Window, cx: &mut Context<Self>) {
        self.recording = Some(field);
        self.hotkey_error = None;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn on_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.recording else {
            return;
        };
        let ks = &ev.keystroke;
        let key_lower = ks.key.to_ascii_lowercase();
        if key_lower == "escape" || key_lower == "esc" {
            self.recording = None;
            self.hotkey_error = None;
            cx.notify();
            return;
        }
        // Modifier-only presses: keep waiting for the real key.
        if matches!(
            key_lower.as_str(),
            "control" | "ctrl" | "alt" | "option" | "shift" | "platform" | "cmd" | "command" | "win" | "super" | "meta" | "function" | "fn"
        ) {
            return;
        }
        let Some(key_name) = convert_gpui_key(&key_lower) else {
            self.hotkey_error = Some("hotkeys.invalid");
            cx.notify();
            return;
        };
        let mut parts: Vec<&str> = Vec::new();
        if ks.modifiers.control {
            parts.push("Ctrl");
        }
        if ks.modifiers.alt {
            parts.push("Alt");
        }
        if ks.modifiers.shift {
            parts.push("Shift");
        }
        if ks.modifiers.platform {
            parts.push("Win");
        }
        parts.push(&key_name);
        let text = parts.join("+");
        let Ok(combo) = KeyCombo::parse(&text) else {
            self.hotkey_error = Some("hotkeys.invalid");
            cx.notify();
            return;
        };
        if !combo.user_valid() {
            self.hotkey_error = Some("hotkeys.invalid");
            cx.notify();
            return;
        }
        let canonical = combo.to_config_string();
        // Duplicate among our own four actions?
        let duplicate = HotkeyField::all()
            .iter()
            .any(|f| *f != field && get_hotkey(&self.config, *f).eq_ignore_ascii_case(&canonical));
        if duplicate {
            self.hotkey_error = Some("hotkeys.duplicate");
            cx.notify();
            return;
        }
        let current = get_hotkey(&self.config, field).to_string();
        if !current.eq_ignore_ascii_case(&canonical) && !hotkey_available(&combo) {
            self.hotkey_error = Some("hotkeys.conflict");
            cx.notify();
            return;
        }
        set_hotkey(&mut self.config, field, canonical);
        self.recording = None;
        self.hotkey_error = None;
        self.persist(window, cx);
    }

    fn nav_item(&self, page: Page, label: &'static str, cx: &mut Context<Self>) -> impl IntoElement {
        let active = self.page == page;
        let theme_bg_active = cx.theme().accent;
        let theme_fg_active = cx.theme().accent_foreground;
        let theme_fg = cx.theme().foreground;
        let theme_hover = cx.theme().secondary;
        div()
            .id(ElementId::Name(format!("nav-{label}").into()))
            .h_flex()
            .items_center()
            .h(px(36.))
            .px(px(12.))
            .rounded(px(8.))
            .cursor_pointer()
            .text_sm()
            .font_medium()
            .text_color(if active { theme_fg_active } else { theme_fg })
            .when(active, |d| d.bg(theme_bg_active))
            .when(!active, |d| d.hover(|s| s.bg(theme_hover)))
            .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                this.page = page;
                if page == Page::Devices {
                    this.refresh_devices(cx);
                }
                cx.notify();
            }))
            .child(label)
    }

    fn page_header(&self, title: &'static str, subtitle: &'static str, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .gap(px(4.))
            .pb(px(12.))
            .child(div().text_2xl().font_semibold().text_color(cx.theme().foreground).child(title))
            .child(div().text_sm().whitespace_normal().text_color(cx.theme().muted_foreground).child(subtitle))
    }

    fn render_general(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let t = |k: &str| tr(self.lang, k);
        let lang_index = match self.config.language {
            LanguagePref::System => 0,
            LanguagePref::En => 1,
            LanguagePref::ZhCn => 2,
            LanguagePref::Ja => 3,
            LanguagePref::Ko => 4,
        };
        let theme_index = match self.config.theme {
            ThemePref::System => 0,
            ThemePref::Light => 1,
            ThemePref::Dark => 2,
        };
        let lang_radios = RadioGroup::horizontal("lang-group")
            .selected_index(Some(lang_index))
            .on_change(cx.listener(|this, idx: &usize, window, cx| {
                this.config.language = match idx {
                    0 => LanguagePref::System,
                    1 => LanguagePref::En,
                    2 => LanguagePref::ZhCn,
                    3 => LanguagePref::Ja,
                    _ => LanguagePref::Ko,
                };
                this.persist(window, cx);
            }))
            .children([
                Radio::new("lang-0").label(t("lang.system")),
                Radio::new("lang-1").label(t("lang.en")),
                Radio::new("lang-2").label(t("lang.zh")),
                Radio::new("lang-3").label(t("lang.ja")),
                Radio::new("lang-4").label(t("lang.ko")),
            ]);
        let theme_radios = RadioGroup::horizontal("theme-group")
            .selected_index(Some(theme_index))
            .on_change(cx.listener(|this, idx: &usize, window, cx| {
                this.config.theme = match idx {
                    0 => ThemePref::System,
                    1 => ThemePref::Light,
                    _ => ThemePref::Dark,
                };
                this.persist(window, cx);
            }))
            .children([
                Radio::new("theme-0").label(t("theme.system")),
                Radio::new("theme-1").label(t("theme.light")),
                Radio::new("theme-2").label(t("theme.dark")),
            ]);

        let autostart = Switch::new("sw-autostart")
            .checked(self.config.autostart)
            .on_change(cx.listener(|this, checked: &bool, window, cx| {
                this.config.autostart = *checked;
                this.persist(window, cx);
            }));
        let minimized = Switch::new("sw-minimized")
            .checked(self.config.start_minimized)
            .on_change(cx.listener(|this, checked: &bool, window, cx| {
                this.config.start_minimized = *checked;
                this.persist(window, cx);
            }));
        let auto_switch = Switch::new("sw-auto")
            .checked(self.config.auto_switch)
            .on_change(cx.listener(|this, checked: &bool, window, cx| {
                this.config.auto_switch = *checked;
                this.persist(window, cx);
            }));
        let osd = Switch::new("sw-osd")
            .checked(self.config.osd)
            .on_change(cx.listener(|this, checked: &bool, window, cx| {
                this.config.osd = *checked;
                this.persist(window, cx);
            }));
        let always_on_top = Switch::new("sw-always-on-top")
            .checked(self.config.always_on_top)
            .on_change(cx.listener(|this, checked: &bool, _window, cx| {
                this.set_pinned(*checked, cx);
            }));

        let border = cx.theme().border;
        let foreground = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;

        v_flex()
            .gap(px(18.))
            .child(self.page_header(t("nav.general"), t("general.saved_hint"), cx))
            .child(
                card(border)
                    .child(div().text_sm().font_semibold().text_color(muted).child(t("general.section.appearance")))
                    .child(
                        h_flex().items_center().justify_between().gap(px(16.))
                            .child(div().text_sm().font_medium().text_color(foreground).child(t("general.language")))
                            .child(lang_radios),
                    )
                    .child(
                        h_flex().items_center().justify_between().gap(px(16.))
                            .child(div().text_sm().font_medium().text_color(foreground).child(t("general.theme")))
                            .child(theme_radios),
                    ),
            )
            .child(
                card(border)
                    .child(div().text_sm().font_semibold().text_color(muted).child(t("general.section.behavior")))
                    .child(toggle_row(t("general.autostart"), Some(t("general.autostart_hint")), autostart, foreground, muted))
                    .child(toggle_row(t("general.start_minimized"), None, minimized, foreground, muted))
                    .child(toggle_row(t("general.always_on_top"), Some(t("general.always_on_top_hint")), always_on_top, foreground, muted))
                    .child(toggle_row(t("general.auto_switch"), Some(t("general.auto_switch_hint")), auto_switch, foreground, muted))
                    .child(toggle_row(t("general.osd"), None, osd, foreground, muted)),
            )
            .into_any_element()
    }

    fn render_devices(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let t = |k: &str| tr(self.lang, k);
        let border = cx.theme().border;
        let foreground = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let secondary = cx.theme().secondary;
        let secondary_fg = cx.theme().secondary_foreground;
        let warning = cx.theme().warning;

        let out_current = self.default_device_name(Flow::Output);
        let in_current = self.default_device_name(Flow::Input);
        let out_devices = self.displayed_devices(Flow::Output);
        let in_devices = self.displayed_devices(Flow::Input);

        let show_hfp = Switch::new("sw-hfp")
            .checked(self.config.show_hfp)
            .on_change(cx.listener(|this, checked: &bool, window, cx| {
                this.config.show_hfp = *checked;
                this.persist(window, cx);
            }));

        let mut page = v_flex().gap(px(18.)).child(
            h_flex().justify_between().items_start().gap(px(16.))
                .child(div().flex_1().min_w(px(0.)).child(self.page_header(t("nav.devices"), t("devices.hint"), cx)))
                .child(
                    Button::new("refresh-devices")
                        .outline()
                        .label(t("devices.refresh"))
                        .on_click(cx.listener(|this, _: &ClickEvent, _window, cx| this.refresh_devices(cx))),
                ),
        );

        if !self.config.auto_switch {
            page = page.child(
                div()
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(warning)
                    .text_sm()
                    .text_color(warning)
                    .child(t("devices.auto_off_notice")),
            );
        }

        page = page.child(
            card(border)
                .child(current_row(t("devices.current_output"), &out_current, foreground, muted))
                .child(current_row(t("devices.current_input"), &in_current, foreground, muted)),
        );

        page = page.child(
            card(border).child(
                h_flex().items_center().justify_between().gap(px(16.))
                    .child(
                        v_flex().gap(px(2.)).flex_1().min_w(px(0.))
                            .child(div().text_sm().font_medium().text_color(foreground).child(t("devices.show_hfp")))
                            .child(div().text_xs().whitespace_normal().text_color(muted).child(t("devices.show_hfp_hint"))),
                    )
                    .child(show_hfp),
            ),
        );

        for (flow, title_key, devices) in [(Flow::Output, "devices.output", out_devices), (Flow::Input, "devices.input", in_devices)] {
            page = page.child(
                v_flex().gap(px(8.))
                    .child(div().text_sm().font_semibold().text_color(muted).child(t(title_key)))
                    .child(if devices.is_empty() {
                        card(border)
                            .child(div().text_sm().text_color(muted).child(t("devices.none")))
                            .into_any_element()
                    } else {
                        card(border)
                            .gap(px(4.))
                            .children(devices.iter().enumerate().map(|(i, dev)| {
                                self.device_row(flow, dev, i, devices.len(), cx)
                            }))
                            .into_any_element()
                    }),
            );
        }
        let _ = (secondary, secondary_fg, border);
        page.into_any_element()
    }

    fn device_row(&self, flow: Flow, dev: &Device, index: usize, total: usize, cx: &mut Context<Self>) -> AnyElement {
        let t = |k: &str| tr(self.lang, k);
        let foreground = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let secondary = cx.theme().secondary;
        let secondary_fg = cx.theme().secondary_foreground;
        let border = cx.theme().border;
        let rule_index = match self.config.rule_mode(&dev.key) {
            RuleMode::Auto => 0,
            RuleMode::Prefer => 1,
            RuleMode::Ignore => 2,
        };
        let key_for_radio = dev.key.clone();
        let name_for_radio = dev.name.clone();
        let mode_group = RadioGroup::horizontal(ElementId::Name(format!("mode-{}-{index}", dev.key).into()))
            .selected_index(Some(rule_index))
            .on_change(cx.listener(move |this, idx: &usize, window, cx| {
                let mode = match idx {
                    0 => RuleMode::Auto,
                    1 => RuleMode::Prefer,
                    _ => RuleMode::Ignore,
                };
                this.config.set_rule(&key_for_radio, mode, &name_for_radio, flow);
                this.persist(window, cx);
            }))
            .children([
                Radio::new(ElementId::Name(format!("m0-{}-{index}", dev.key).into())).label(t("devices.mode.auto")),
                Radio::new(ElementId::Name(format!("m1-{}-{index}", dev.key).into())).label(t("devices.mode.prefer")),
                Radio::new(ElementId::Name(format!("m2-{}-{index}", dev.key).into())).label(t("devices.mode.ignore")),
            ]);

        let up_key = dev.key.clone();
        let down_key = dev.key.clone();
        let can_up = index > 0;
        let can_down = index + 1 < total;

        let mut badges: Vec<AnyElement> = Vec::new();
        if Some(dev.id.as_str()) == self.snapshot_defaults.get(&flow).cloned().flatten().as_deref() {
            badges.push(badge(t("devices.badge.default"), cx.theme().primary, cx.theme().primary_foreground));
        }
        if dev.is_bluetooth() {
            badges.push(badge(t("devices.badge.bluetooth"), secondary, secondary_fg));
        }
        if dev.is_hfp() {
            badges.push(badge(t("devices.badge.hfp"), secondary, secondary_fg));
        }

        h_flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .py(px(8.))
            .px(px(8.))
            .rounded(px(8.))
            .border_b_1()
            .border_color(border)
            .child(
                v_flex().gap(px(4.)).min_w(px(0.)).flex_1()
                    .child(div().text_sm().font_medium().text_color(foreground).child(dev.name.clone()))
                    .when(!badges.is_empty(), |d| d.child(h_flex().gap(px(4.)).flex_wrap().children(badges))),
            )
            .child(
                h_flex().items_center().gap(px(10.)).flex_shrink_0()
                    .child(mode_group)
                    .child(
                        Button::new(ElementId::Name(format!("up-{}-{index}", dev.key).into()))
                            .ghost()
                            .compact()
                            .label("↑")
                            .tooltip(t("devices.move_up"))
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                if can_up {
                                    this.move_device(flow, &up_key, -1, window, cx);
                                }
                            })),
                    )
                    .child(
                        Button::new(ElementId::Name(format!("down-{}-{index}", dev.key).into()))
                            .ghost()
                            .compact()
                            .label("↓")
                            .tooltip(t("devices.move_down"))
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                if can_down {
                                    this.move_device(flow, &down_key, 1, window, cx);
                                }
                            })),
                    ),
            )
            .into_any_element()
    }

    fn render_hotkeys(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let t = |k: &str| tr(self.lang, k);
        let border = cx.theme().border;
        let foreground = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let danger = cx.theme().danger;

        let rows: Vec<AnyElement> = HotkeyField::all()
            .into_iter()
            .map(|field| {
                let recording = self.recording == Some(field);
                let combo_text = get_hotkey(&self.config, field).to_string();
                let label = if recording { t("hotkeys.press").to_string() } else { combo_text };
                let button_label = t("hotkeys.press");
                h_flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.))
                    .py(px(6.))
                    .child(div().text_sm().font_medium().text_color(foreground).child(t(field.label_key())))
                    .child(
                        Button::new(ElementId::Name(format!("hk-{}", field.index()).into()))
                            .outline()
                            .label(label)
                            .when(recording, |b| b.label(button_label))
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.start_recording(field, window, cx);
                            })),
                    )
                    .into_any_element()
            })
            .collect();

        v_flex()
            .gap(px(18.))
            .child(self.page_header(t("nav.hotkeys"), t("hotkeys.hint"), cx))
            .child(card(border).children(rows))
            .when_some(self.hotkey_error, |d, key| {
                d.child(div().text_sm().text_color(danger).child(tr(self.lang, key)))
            })
            .child(
                h_flex().justify_end().child(
                    Button::new("reset-hotkeys")
                        .outline()
                        .label(t("hotkeys.reset"))
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.config.hotkeys = Default::default();
                            this.recording = None;
                            this.hotkey_error = None;
                            this.persist(window, cx);
                        })),
                ),
            )
            .into_any_element()
    }

    fn render_guide(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let lang = self.lang;
        let t = move |k: &str| tr(lang, k);
        let border = cx.theme().border;
        let foreground = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;
        let sections = [
            ("guide.auto_title", "guide.auto_body"),
            ("guide.rules_title", "guide.rules_body"),
            ("guide.order_title", "guide.order_body"),
            ("guide.hotkey_title", "guide.hotkey_body"),
            ("guide.hfp_title", "guide.hfp_body"),
            ("guide.startup_title", "guide.startup_body"),
        ];
        v_flex()
            .gap(px(14.))
            .child(self.page_header(t("nav.guide"), t("guide.subtitle"), cx))
            .children(sections.iter().map(|(title, body)| {
                card(border)
                    .gap(px(6.))
                    .child(div().text_sm().font_semibold().text_color(foreground).child(t(title)))
                    .child(div().text_sm().whitespace_normal().text_color(muted).child(t(body)))
            }))
            .into_any_element()
    }

    fn render_about(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let t = |k: &str| tr(self.lang, k);
        let border = cx.theme().border;
        let foreground = cx.theme().foreground;
        let muted = cx.theme().muted_foreground;

        v_flex()
            .gap(px(18.))
            .child(self.page_header(t("nav.about"), t("about.built_with"), cx))
            .child(
                card(border)
                    .child(div().text_lg().font_semibold().text_color(foreground).child("AudioSwitch"))
                    .child(div().text_sm().text_color(muted).child(t("about.description")))
                    .child(info_row(t("about.version"), env!("CARGO_PKG_VERSION"), foreground, muted))
                    .child(info_row(t("about.license"), "MIT OR Apache-2.0", foreground, muted))
                    .child(info_row(t("about.source"), GITHUB_URL, foreground, muted)),
            )
            .child(
                h_flex().child(
                    Button::new("open-github")
                        .outline()
                        .label(GITHUB_URL)
                        .on_click(|_: &ClickEvent, _: &mut Window, _: &mut App| open_url(GITHUB_URL)),
                ),
            )
            .into_any_element()
    }
}

impl Render for SettingsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let background = cx.theme().background;
        let foreground = cx.theme().foreground;
        let border = cx.theme().border;
        let muted = cx.theme().muted_foreground;
        let lang = self.lang;
        let t = move |k: &str| tr(lang, k);

        let content: AnyElement = match self.page {
            Page::General => self.render_general(cx),
            Page::Devices => self.render_devices(cx),
            Page::Hotkeys => self.render_hotkeys(cx),
            Page::Guide => self.render_guide(cx),
            Page::About => self.render_about(cx),
        };

        h_flex()
            .id("audioswitch-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| this.on_key_down(ev, window, cx)))
            .size_full()
            .bg(background)
            .text_color(foreground)
            .child(
                v_flex()
                    .w(px(200.))
                    .h_full()
                    .flex_shrink_0()
                    .border_r_1()
                    .border_color(border)
                    .p(px(14.))
                    .gap(px(4.))
                    .child(
                        v_flex().px(px(10.)).pt(px(6.)).pb(px(14.)).gap(px(2.))
                            .child(div().text_base().font_semibold().text_color(foreground).child("AudioSwitch"))
                            .child(div().text_xs().text_color(muted).child(format!("v{}", env!("CARGO_PKG_VERSION")))),
                    )
                    .child(self.nav_item(Page::General, t("nav.general"), cx))
                    .child(self.nav_item(Page::Devices, t("nav.devices"), cx))
                    .child(self.nav_item(Page::Hotkeys, t("nav.hotkeys"), cx))
                    .child(self.nav_item(Page::Guide, t("nav.guide"), cx))
                    .child(self.nav_item(Page::About, t("nav.about"), cx))
                    .child(div().flex_1())
                    .child(div().px(px(10.)).text_xs().text_color(muted).child(t("general.saved_hint"))),
            )
            .child(
                div()
                    .id("audioswitch-content")
                    .flex_1()
                    .min_w(px(0.))
                    .h_full()
                    .overflow_y_scroll()
                    .p(px(28.))
                    .child(content),
            )
    }
}

fn card(border: gpui::Hsla) -> gpui::Div {
    v_flex().gap(px(14.)).p(px(18.)).rounded(px(12.)).border_1().border_color(border)
}

fn toggle_row(title: &'static str, hint: Option<&'static str>, control: Switch, foreground: gpui::Hsla, muted: gpui::Hsla) -> impl IntoElement {
    h_flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .child(
            v_flex().gap(px(2.)).flex_1()
                .child(div().text_sm().font_medium().text_color(foreground).child(title))
                .when_some(hint, |d, h| d.child(div().text_xs().text_color(muted).child(h))),
        )
        .child(control)
}

fn current_row(label: &'static str, value: &str, foreground: gpui::Hsla, muted: gpui::Hsla) -> impl IntoElement {
    h_flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .child(div().text_sm().text_color(muted).child(label))
        .child(div().text_sm().font_medium().text_color(foreground).child(value.to_string()))
}

fn info_row(label: &'static str, value: &str, foreground: gpui::Hsla, muted: gpui::Hsla) -> impl IntoElement {
    h_flex()
        .items_start()
        .justify_between()
        .gap(px(16.))
        .child(div().text_sm().text_color(muted).child(label))
        .child(div().text_sm().text_color(foreground).child(value.to_string()))
}

fn badge(text: &'static str, bg: gpui::Hsla, fg: gpui::Hsla) -> AnyElement {
    div()
        .px(px(6.))
        .py(px(1.))
        .rounded(px(4.))
        .bg(bg)
        .text_xs()
        .text_color(fg)
        .child(text)
        .into_any_element()
}

fn convert_gpui_key(key: &str) -> Option<String> {
    let fixed = match key {
        "up" | "arrowup" => "Up",
        "down" | "arrowdown" => "Down",
        "left" | "arrowleft" => "Left",
        "right" | "arrowright" => "Right",
        "pageup" | "pgup" | "page_up" => "PageUp",
        "pagedown" | "pgdn" | "page_down" => "PageDown",
        "home" => "Home",
        "end" => "End",
        "insert" | "ins" => "Insert",
        "delete" | "del" => "Delete",
        "space" | " " => "Space",
        "tab" => "Tab",
        _ => "",
    };
    if !fixed.is_empty() {
        return Some(fixed.to_string());
    }
    if let Some(rest) = key.strip_prefix('f') {
        if let Ok(n) = rest.parse::<u8>() {
            if (1..=24).contains(&n) {
                return Some(format!("F{n}"));
            }
        }
    }
    let b = key.as_bytes();
    if b.len() == 1 && (b[0] as char).is_ascii_alphanumeric() {
        return Some((b[0] as char).to_ascii_uppercase().to_string());
    }
    None
}

fn hotkey_available(combo: &KeyCombo) -> bool {
    unsafe {
        let mods = combo.mods.win32_bits() | MOD_NOREPEAT.0;
        if RegisterHotKey(None, 0x7A11, HOT_KEY_MODIFIERS(mods), combo.key.vk() as u32).is_ok() {
            let _ = UnregisterHotKey(None, 0x7A11);
            true
        } else {
            false
        }
    }
}

fn apply_theme(pref: ThemePref, window: Option<&mut Window>, cx: &mut App) {
    let dark = match pref {
        ThemePref::Dark => true,
        ThemePref::Light => false,
        ThemePref::System => system_is_dark(),
    };
    Theme::change(if dark { ThemeMode::Dark } else { ThemeMode::Light }, window, cx);
    Theme::update(cx, |theme| {
        theme.font_family = "Microsoft YaHei UI".into();
    });
}

fn notify_core_reload() {
    let class: Vec<u16> = TRAY_CLASS.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let hwnd = FindWindowW(windows::core::PCWSTR(class.as_ptr()), windows::core::PCWSTR::null());
        if let Ok(h) = hwnd {
            if !h.0.is_null() {
                let _ = PostMessageW(Some(h), WM_RELOAD_CONFIG, WPARAM(0), LPARAM(0));
            }
        }
    }
}

fn open_url(url: &str) {
    let url_w: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
    let op = windows::core::w!("open");
    unsafe {
        let _ = ShellExecuteW(
            Some(HWND::default()),
            op,
            windows::core::PCWSTR(url_w.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        );
    }
}

fn focus_existing_window() -> bool {
    let title: Vec<u16> = "AudioSwitch".encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        if let Ok(h) = FindWindowW(windows::core::PCWSTR::null(), windows::core::PCWSTR(title.as_ptr())) {
            if !h.0.is_null() {
                let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(h, windows::Win32::UI::WindowsAndMessaging::SW_SHOW);
                let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(h);
                return true;
            }
        }
    }
    false
}

struct TopmostSearch {
    pid: u32,
    hwnd: HWND,
}

unsafe extern "system" fn topmost_enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    unsafe {
        let ctx = &mut *(lparam.0 as *mut TopmostSearch);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == ctx.pid && IsWindowVisible(hwnd).as_bool() {
            let mut title = [0u16; 64];
            let len = GetWindowTextW(hwnd, &mut title);
            if len > 0 {
                let text = String::from_utf16_lossy(&title[..len as usize]);
                if text == "AudioSwitch" {
                    ctx.hwnd = hwnd;
                    return BOOL(0);
                }
            }
        }
        BOOL(1)
    }
}

fn apply_topmost(on: bool) {
    let mut ctx = TopmostSearch { pid: unsafe { GetCurrentProcessId() }, hwnd: HWND::default() };
    unsafe {
        let _ = EnumWindows(Some(topmost_enum_proc), LPARAM(&mut ctx as *mut TopmostSearch as isize));
        if ctx.hwnd.0.is_null() {
            return;
        }
        let after = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
        let _ = SetWindowPos(ctx.hwnd, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

thread_local! {
    static KEEP_ALIVE: RefCell<Option<gpui::Subscription>> = const { RefCell::new(None) };
}

pub fn run() {
    unsafe {
        use windows::Win32::Foundation::GetLastError;
        use windows::Win32::System::Threading::CreateMutexW;
        let _mutex = match CreateMutexW(None, false, windows::core::w!("Local\\AudioSwitch.Settings")) {
            Ok(h) => {
                if GetLastError().0 == windows::Win32::Foundation::ERROR_ALREADY_EXISTS.0 {
                    focus_existing_window();
                    return;
                }
                h
            }
            Err(_) => return,
        };

        let initial_theme = config::load().theme;
        let app = gpui_kit::application().with_assets(gpui_kit::assets::Assets);
        app.run(move |cx| {
            gpui_kit::init(cx);
            apply_theme(initial_theme, None, cx);
            KEEP_ALIVE.with(|k| {
                *k.borrow_mut() = Some(cx.on_window_closed(|cx, _| cx.quit()));
            });
            let bounds = Bounds::centered(None, size(px(920.), px(620.)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions { title: Some("AudioSwitch".into()), ..Default::default() }),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, |_window, cx| cx.new(SettingsView::new)).detach_and_log_err(cx);
        });
    }
}
