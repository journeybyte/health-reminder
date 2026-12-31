# health-reminder

A lightweight health reminder for Windows and macOS desktop: **stand up · drink water · eye rest (20-20-20)** — a native Rust + GPUI app that lives in the system tray / menu bar. No WebView, fast startup, low footprint.

[简体中文](README.zh-CN.md) · [Project docs](docs/PROJECT.md) · [AGENTS.md](AGENTS.md) · [Contributing](CONTRIBUTING.md) · [Roadmap](docs/ROADMAP.md) · [App details & verification notes (中文)](app/README.md)

![Main window](app/docs/main.png)

## Features

- **Three reminders**, each with its own interval and toggle: eye rest 20-20-20 (with a 20-second countdown ring, auto-closes at zero), drink water, stand up and stretch
- **Bilingual UI (English / 简体中文)**: follows the system language by default; switch anytime with the `Auto · 中文 · English` selector at the bottom of the main window — applies instantly to the main window, reminder cards and tray menu, and is saved to config
- **Main window** (opens on launch): live countdown + progress bar for each reminder; per-reminder "Reset timer / Remind now"; "Reset all"; general settings (eye countdown, snooze length, idle timeout, run at login, language)
- **Direct number input**: step by 1 with −/＋, or click a number field and type a new value (the old value becomes a blue "selected" chip and is replaced as you type; confirm with Enter or by clicking anywhere else, cancel with Esc)
- **Reminder card**: borderless always-on-top toast in the bottom-right corner with a slide-in animation; "Done / Snooze N min"; the eye rest card closes itself when its countdown ends
- **Pause while reminding**: while a card is open all countdowns are frozen (that reminder shows "Reminding…", the other two show "Paused"); after "Done" its next round starts from that moment, the others resume where they left off
- **Idle detection**: pauses timers when keyboard/mouse are idle past the threshold, and resets all timers when you come back
- **Tray icon**: on both Windows and macOS, left click opens the main window (or restores / brings it to front), right click opens the menu (Open main window / Test eye / water / stand / Quit); closing the main window just hides it to the tray / menu bar (on macOS the app stays in the menu bar only, without a Dock icon)
- **System integration**: single instance, run at login (Windows: HKCU Run registry value; macOS: a LaunchAgent in `~/Library/LaunchAgents`; no admin rights needed), settings persisted to `%APPDATA%\health-reminder\config.json` (Windows) or `~/Library/Application Support/health-reminder/config.json` (macOS)
- **Small**: Windows release exe is ~13–14 MB with no console window; macOS ships as a universal binary (Apple Silicon + Intel in one `.app`); line icons are embedded SVGs; the app icon ships multi-size (9 sizes 16–256 embedded in the Windows exe; a 16–1024 `.icns` inside the macOS `.app`)

| Reminder cards (water / stand / eye) | App icon |
| --- | --- |
| ![cards](app/docs/cards.png) | ![app-icon](app/docs/app-icon.png) |

All screenshots in this README show the default English UI. Chinese UI screenshots: [main window](app/docs/zh-CN/main.png) · [cards](app/docs/zh-CN/cards.png) (see [README.zh-CN.md](README.zh-CN.md)).

## Download / Quick start

Grab the build for your platform from [Releases](../../releases) (each release also publishes `SHA256SUMS.txt`):

| Platform | File | How to use |
| --- | --- | --- |
| Windows 10 / 11 x64 | `health-reminder-v*-windows-x64.exe` | Portable single executable — download and run, no installer or extra files needed |
| macOS (Apple Silicon + Intel universal) | `health-reminder-v*-macos-universal.dmg` | Open the DMG, drag `HealthReminder.app` into Applications, then open it |

**Windows note**: the executable is not code-signed yet — if SmartScreen shows a prompt, click *More info → Run anyway*.

**About macOS code signing**: as is standard for commercial distribution, a Developer ID certificate from the Apple Developer Program ($99/year) is used to sign and notarize the app. The CI workflow already supports this path: set the repository secrets `MACOS_CERT_P12`, `MACOS_CERT_PASSWORD`, `MACOS_SIGN_IDENTITY`, `MACOS_NOTARY_APPLE_ID`, `MACOS_NOTARY_TEAM_ID`, `MACOS_NOTARY_PASSWORD` and every build is signed with Developer ID, notarized with `notarytool` and stapled — users can then double-click to open. **Without those secrets** CI ad-hoc signs the app: no developer account required and the feature set is identical, but since there is no notarization, Gatekeeper will stop the first launch after downloading — on macOS 15 or later allow it in System Settings → Privacy & Security → Open Anyway (on macOS 14 or earlier: right-click the app → Open → Open), or run:

```bash
xattr -dr com.apple.quarantine /Applications/HealthReminder.app
```

Build from source:

- Windows (Rust stable, MSVC Build Tools and the Windows SDK):

  ```powershell
  cd app
  cargo build --release
  .\target\release\health-reminder.exe
  ```

- macOS (Rust stable, Xcode Command Line Tools):

  ```bash
  cd app
  cargo build --release           # host architecture
  ./target/release/health-reminder
  ```

  To get the universal `.app` (both architectures merged, icon + Info.plist) just follow the `macos-universal` job script in `.github/workflows/build-release.yml`

Tests: `cargo test` in `app/` runs the unit tests (config ranges, CLI parsing, i18n, timer state machine); GUI behaviour is verified manually with the CLI debug flags below (e.g. `--eye-sec 6 --countdown 4`) — see [CONTRIBUTING.md](CONTRIBUTING.md) for the checklist.

Useful CLI flags (debug overrides apply to this process only and are not saved):

| Flag | Description |
| --- | --- |
| `--hidden` | Start in the tray only, don't open the main window |
| `--autostart` | Passed by the autostart entry (same as `--hidden`) |
| `--lang zh\|en\|auto` | UI language for this process only (not saved); `auto` follows the system language |
| `--log <file>` | Log file path (default `health-reminder.log` in the system temp dir, `%TEMP%` on Windows) |
| `--eye-sec` / `--water-sec` / `--stand-sec <sec>` | Override the interval of a reminder (for testing) |
| `--countdown <sec>` / `--snooze <sec>` / `--idle-sec <sec>` | Override eye countdown / snooze length / idle timeout |
| `--help` | Show usage |

## Configuration

`%APPDATA%\health-reminder\config.json` (Windows) / `~/Library/Application Support/health-reminder/config.json` (macOS). Edit then restart; changes made in the main window are saved immediately:

| Field | Default | Range | Description |
| --- | --- | --- | --- |
| `eye_enabled` / `water_enabled` / `stand_enabled` | `true` | — | Per-reminder switches |
| `eye_interval_min` | 20 | 1–120 | Eye rest interval (minutes) |
| `eye_countdown_sec` | 20 | 1–60 | Eye rest countdown (seconds) |
| `water_interval_min` | 60 | 1–240 | Water interval (minutes) |
| `stand_interval_min` | 60 | 1–240 | Stand-up interval (minutes) |
| `snooze_min` | 5 | 1–30 | Snooze delay (minutes) |
| `idle_reset_min` | 3 | 1–30 | Idle time that counts as "away" (minutes) |
| `language` | `"auto"` | `"auto"` / `"zh"` / `"en"` | UI language; `"auto"` follows the system language |

## Repository layout

```
health-reminder/
├─ app/                   # the app (Rust + GPUI), details in app/README.md
│  ├─ src/                # main / main_window / card / config / i18n / reminder / platform (Windows + macOS) / assets
│  ├─ assets/             # icons/*.svg (UI line icons) + brand/ (app icon source & artifacts: ico / icns / tray-*.rgba)
│  ├─ build.rs            # Windows: embeds app.ico into the exe resource
│  └─ docs/               # screenshots: English by default, zh-CN/ for Chinese
├─ tools/icon-gen/        # icon generator: icon.svg → app.ico / app.icns / tray-32.rgba / tray-22.rgba / preview
├─ docs/                  # PROJECT.md / ARCHITECTURE.md / COMPONENT.md / VALIDATION.md / ROADMAP.md
├─ .github/workflows/     # GitHub Actions: Windows exe + macOS universal .app, aggregate release on tags
├─ LICENSE                # MIT
└─ README.md (English, default) / README.zh-CN.md (简体中文)
```

## Roadmap

Planned enhancements (defer reminders in fullscreen / do-not-disturb / lock screen, multi-monitor: pop up on the monitor with the cursor, optional countdowns for water / stand-up cards, daily stats) are described in [docs/ROADMAP.md](docs/ROADMAP.md).

## Acknowledgements

- [GPUI](https://github.com/zed-industries/zed) and `gpui_platform`
- [tray-icon](https://github.com/tauri-apps/tray-icon)

## License

[MIT](LICENSE) © 2026 journeybyte
