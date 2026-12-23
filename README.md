# AudioSwitch

A lightweight tool for switching audio devices on Windows: connect a headset and it becomes the default output/input automatically; disconnect it and audio falls back to the device you were using before. Global hotkeys cycle devices manually, every change of the current device shows a small on-screen notification, and the resident tray menu has only 4 rows.

Built in Rust with a native Win32 resident core and a [GPUI Kit](https://github.com/longbridge/gpui-kit) settings window (the same native UI stack used by [Argus](https://github.com/Ray-lea/Argus), Apache-2.0).

[简体中文说明](README.zh-CN.md) · [Architecture](docs/architecture.md) · [Changelog](CHANGELOG.md)

## Features

- **Automatic switching** on device connect/disconnect, driven by `IMMNotificationClient` events — no polling.
  - 600 ms debounce with re-verification, so Bluetooth headsets that need 1–3 s to bring up A2DP are handled reliably.
  - Fallback stack: when the current default device disappears, audio returns to the most recently used eligible device that is still online.
  - Post-switch verification: if Windows or a driver rolls the default back shortly after an automatic switch (for example, an endpoint reports active while the physical headset is powered off), the app notices, drops that stale device from the fallback history, and corrects the notification.
  - Per-device rules: **Auto** (default), **Prefer** (always wins while connected), **Ignore** (never auto-switched or cycled).
- **Global hotkeys** to cycle output and input devices independently, configurable with conflict checking.
  - Defaults: `Ctrl+Alt+Down` / `Ctrl+Alt+Up` for output, `Ctrl+Alt+Right` / `Ctrl+Alt+Left` for input.
- **OSD notification on every change** of the current output or input — hotkeys, tray menu, automatic switching, Windows Settings, or another program. Appears on the monitor with the cursor as a rounded pill (direction label + device name), click-through and non-activating.
- **Settings window** (`AudioSwitchSettings.exe`, spawned on demand and freed when closed):
  - **General**: language, theme, launch at startup, start minimized to tray, always on top, auto-switch master switch, OSD toggle.
  - **Devices**: live current output/input readout, per-device rules, cycle order, Bluetooth hands-free (HFP) output toggle with an inline explanation.
  - **Hotkeys**: click-to-record, duplicate/conflict validation, reset to defaults.
  - **How It Works**: explains automatic switching, the three rules, ordering vs. disconnect fallback, hotkeys and notifications, HFP endpoints, and startup/tray behavior.
  - **About**: version, license, source link.
- **Languages**: English, 简体中文, 日本語, 한국어 (follow system or override, applied instantly).
- **Low footprint**: the resident core is a small standalone executable with no UI toolkit linked; the GPUI settings executable only runs while its window is open.

## Install and upgrade

Download from the Releases page:

| File | Purpose |
| --- | --- |
| `AudioSwitch-<version>-x64.msi` | Per-user install to `%LOCALAPPDATA%\Programs\AudioSwitch`, Start-menu shortcut, uninstall removes the autostart registry value. Install a newer version over an old one to upgrade. |
| `AudioSwitch-<version>-x64-portable.zip` | Extract and run `AudioSwitch.exe` from any folder; keep `AudioSwitchSettings.exe` next to it. |

MSI builds are unsigned, so SmartScreen may prompt the first time.

## Usage

- Launch `AudioSwitch.exe` (or use the Start-menu shortcut). On first run the settings window opens; afterwards the core stays in the tray.
- Right-click the tray icon: switch output or input directly, open the main window, or exit.
- Use the hotkeys to cycle output/input; an OSD shows the new device.
- In **Devices**, pick a rule per device:
  - **Auto**: becomes the default when it connects.
  - **Prefer**: while connected it always wins over newly connected devices.
  - **Ignore**: skipped by automatic switching and hotkey/tray cycling (still selectable in Windows Settings).
- The up/down arrows only set the cycle order used by hotkeys and the tray menu. Disconnect fallback is separate: it always follows your most recent usage history.
- Bluetooth headsets usually expose two outputs: stereo A2DP and phone-quality hands-free (HFP). HFP output is hidden by default so auto-switch and cycling never pick the low-quality channel; headset microphones (HFP capture) are always shown.

## Build

Prerequisites:

- Rust 1.100+ (`x86_64-pc-windows-gnu` or `x86_64-pc-windows-msvc`)
- .NET runtime 8 or 10 (only for packaging the MSI with WiX 5.0.2)

```powershell
# Release binaries (core + settings window)
cargo build --release -p AudioSwitch -p audioswitch-settings

# Tests (core logic + live audio endpoint enumeration)
cargo test -p audioswitch-core

# Release binaries + per-user MSI + portable zip (downloads WiX into .tools\wix on first run)
.\build-msi.ps1 -Version 0.3.0
```

## Project layout

```
crates/audioswitch-core        config, hotkeys, i18n, switch state machine, Core Audio interop, autostart
crates/audioswitch-app         AudioSwitch.exe (resident core: tray, hotkeys, OSD, auto-switch)
crates/audioswitch-settings    AudioSwitchSettings.exe (GPUI settings window)
assets/                icon.svg, icon-512.png, icon.ico, make_icon.py
shaders/precompiled    precompiled GPUI D3D11 shader bytecode
installer/             WiX source for the per-user MSI
tools/                 compile_shaders.py
docs/                  architecture.md
build-msi.ps1          builds release binaries, MSI and portable zip
```

## Measured footprint

Release build on Windows 11 build 26300 (x64, 3840×2160 @ 150%):

- `AudioSwitch.exe` (resident core): 1.3 MB on disk, **1.9 MB private bytes / 12.6 MB working set**, 6 threads, and **0 ms CPU over 20 s idle** (0% of one core).
- `AudioSwitchSettings.exe` (GPUI): 8.8 MB on disk, about 71 MB working set / 82 MB private while the window is open, roughly 1.1% of one core idle on non-Devices pages and around 1.5% while the Devices page is polling live state; the process exits when the window is closed.

## Credits

- Speaker glyph: [Lucide](https://github.com/lucide-icons/lucide) `volume-2`, ISC License (see [assets/ICON_LICENSE.txt](assets/ICON_LICENSE.txt)).
- UI framework: [GPUI Kit](https://github.com/longbridge/gpui-kit) / GPUI, Apache-2.0.
- Architecture reference: [SoundSwitch](https://github.com/Belphemur/SoundSwitch) (GPL-2.0); no code was copied from it.

## License

Dual-licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
