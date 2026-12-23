# Changelog

## 0.3.0 — 2026-12-23

- Renamed the project to **AudioSwitch**: executables (`AudioSwitch.exe`, `AudioSwitchSettings.exe`), crates (`audioswitch-core`, `audioswitch-app`, `audioswitch-settings`), window classes, mutexes, config directory (`%APPDATA%\AudioSwitch`), autostart registry value, installer, CI and documentation.
- The MSI keeps the same UpgradeCode and bumps the version to 0.3.0, so installing it over a 0.2.x installation replaces the old version. Settings and config from the previous app-data folder are not migrated; configure the new install once.

## 0.2.2 — 2026-12-22

- Embedded the speaker icon (and version info) as a Windows resource in both `AudioSwitch.exe` and `AudioSwitchSettings.exe`, so Explorer, the taskbar and Alt-Tab show the app logo instead of the generic executable icon.
- `audioswitch-settings` can now be built standalone (added the missing `Win32_Security` feature).
- Settings window only polls the audio snapshot while the Devices page is open, instead of the whole time the window is visible (lower idle CPU).
- Cleaned old release artifacts and build caches from the project tree.

## 0.2.1 — 2026-12-22

- Hotkeys now show the OSD and update state immediately (no 180 ms announce debounce on manual switches); the COM default-endpoint switch skips the redundant endpoint scan when the flow is known.
- Output and input notifications can be shown at the same time as two stacked pills (output on top, input below).
- Notification labels are larger (17 px, device name 20 px); output label is blue, input label is green (light and dark palettes).
- Entire app now uses the Microsoft YaHei UI font (settings window and OSD).
- MSI version 0.2.1 upgrades 0.2.0 / 0.1.0 automatically (same UpgradeCode).

## 0.2.0 — 2026-12-22

- OSD notification now fires for every change of the current output/input device, including changes made outside the app (Windows Settings, other tools, driver rollbacks).
- Added post-switch verification: if an automatic switch does not stick (e.g. a powered-off headset whose endpoint still reports active), the stale device is removed from the fallback history and the notification is corrected.
- Devices page now refreshes the current output/input readout live while the window is open.
- "Always on top" moved into Settings → General as a regular toggle row and persisted in the config.
- Clearer Bluetooth hands-free (HFP) wording with an inline explanation.
- New "How It Works" tab explaining automatic switching, Auto/Prefer/Ignore rules, ordering vs. disconnect fallback, hotkeys and notifications, HFP endpoints, and startup/tray behavior.
- New speaker logo based on Lucide `volume-2` (ISC), rendered to a multi-size ICO.
- MSI keeps the same UpgradeCode; installing 0.2.0 over 0.1.0 upgrades automatically.

## 0.1.0 — 2026-12-22

- Initial release: resident Win32 core, automatic switching with debounce and fallback stack, global hotkeys, OSD, four-row tray menu, GPUI settings window (General / Devices / Hotkeys / About), four languages, per-user MSI and portable zip.
