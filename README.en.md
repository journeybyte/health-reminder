# health-reminder

A lightweight health reminder for Windows desktop: **stand up · drink water · eye rest (20-20-20)** — a native Rust + GPUI app that lives in the system tray. No WebView, fast startup, low footprint.

[简体中文](README.md) · [Roadmap](docs/ROADMAP.md) · [App details & verification notes](app/README.md)

![Main window](app/docs/main.png)

## Features

- **Three reminders**, each with its own interval and toggle: eye rest 20-20-20 (with a 20-second countdown ring, auto-closes at zero), drink water, stand up and stretch
- **Main window** (opens on launch): live countdown + progress bar for each reminder; per-reminder "Reset timer / Remind now"; "Reset all"; general settings (eye countdown, snooze length, idle timeout, run at login)
- **Direct number input**: step by 1 with −/＋, or click a number field and type a new value (the old value becomes a blue "selected" chip and is replaced as you type; confirm with Enter or by clicking anywhere else, cancel with Esc)
- **Reminder card**: borderless always-on-top toast in the bottom-right corner with a slide-in animation; "Done / Snooze N min"; the eye rest card closes itself when its countdown ends
- **Pause while reminding**: while a card is open all countdowns are frozen (that reminder shows "Reminding…", the other two show "Paused"); after "Done" its next round starts from that moment, the others resume where they left off
- **Idle detection**: pauses timers when keyboard/mouse are idle past the threshold, and resets all timers when you come back
- **Tray icon**: left click opens the main window (or restores / brings it to front), right click opens the menu (Open / Test eye / water / stand / Quit); closing the main window just hides it to the tray
- **System integration**: single instance, run at login (HKCU Run, no admin needed), settings persisted to `%APPDATA%\health-reminder\config.json`
- **Small**: release exe is ~13 MB with no console window; line icons are embedded SVGs; the app icon ships with 9 sizes (16–256) embedded in the exe

| Reminder cards (water / stand / eye) | App icon |
| --- | --- |
| ![cards](app/docs/cards.png) | ![app-icon](app/docs/app-icon.png) |

## Download / Quick start

Grab `health-reminder-windows-x64.zip` from [Releases](../../releases), unzip and run `health-reminder.exe` (Windows 10 / 11, 64-bit).

Build from source (requires Rust stable, MSVC Build Tools and the Windows SDK):

```powershell
cd app
cargo build --release
.\target\release\health-reminder.exe
```

Useful CLI flags (debug overrides apply to this process only and are not saved):

| Flag | Description |
| --- | --- |
| `--hidden` | Start in the tray only, don't open the main window |
| `--autostart` | Passed by the autostart entry (same as `--hidden`) |
| `--log <file>` | Log file path (default `%TEMP%\health-reminder.log`) |
| `--eye-sec` / `--water-sec` / `--stand-sec <sec>` | Override the interval of a reminder (for testing) |
| `--countdown <sec>` / `--snooze <sec>` / `--idle-sec <sec>` | Override eye countdown / snooze length / idle timeout |
| `--help` | Show usage |

## Configuration

`%APPDATA%\health-reminder\config.json` (edit then restart; changes made in the main window are saved immediately):

| Field | Default | Range | Description |
| --- | --- | --- | --- |
| `eye_enabled` / `water_enabled` / `stand_enabled` | `true` | — | Per-reminder switches |
| `eye_interval_min` | 20 | 1–120 | Eye rest interval (minutes) |
| `eye_countdown_sec` | 20 | 1–60 | Eye rest countdown (seconds) |
| `water_interval_min` | 60 | 1–240 | Water interval (minutes) |
| `stand_interval_min` | 60 | 1–240 | Stand-up interval (minutes) |
| `snooze_min` | 5 | 1–30 | Snooze delay (minutes) |
| `idle_reset_min` | 3 | 1–30 | Idle time that counts as "away" (minutes) |

## Repository layout

```
health-reminder/
├─ app/                   # the app (Rust + GPUI), details in app/README.md
│  ├─ src/                # main / main_window / card / config / reminder / platform / assets
│  ├─ assets/             # icons/*.svg (UI line icons) + brand/ (app icon source & artifacts)
│  ├─ build.rs            # embeds app.ico into the exe resource
│  └─ docs/               # screenshots
├─ tools/icon-gen/        # icon generator: icon.svg → app.ico / tray-32.rgba / preview
├─ docs/ROADMAP.md        # plan for upcoming enhancements
├─ spikes/                # early GPUI proof-of-concept + memory/CPU sampling script
├─ .github/workflows/     # GitHub Actions: build + package exe + release on tags
├─ LICENSE                # MIT
└─ README.md / README.en.md
```

## Roadmap

Planned enhancements (defer reminders in fullscreen / do-not-disturb / lock screen, multi-monitor: pop up on the monitor with the cursor, optional countdowns for water / stand-up cards, daily stats) are described in [docs/ROADMAP.md](docs/ROADMAP.md).

## Acknowledgements

- [GPUI](https://github.com/zed-industries/zed) and `gpui_platform`
- [tray-icon](https://github.com/tauri-apps/tray-icon)

## License

[MIT](LICENSE) © 2026 zhangchaojie
