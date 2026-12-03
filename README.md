# Purgo

Fast, lightweight memory optimizer for Windows 10/11, written in Rust.
One portable `.exe`, no installer, no runtime.

*Windows 10/11 için Rust ile yazılmış hızlı ve hafif bir bellek optimize edici. Tek, taşınabilir bir `.exe`.*

<p align="center">
  <img src="docs/screenshots/demo.gif" width="380" alt="Purgo: memory, settings, exclusions, history and compact mode">
</p>

<p align="center">
  <img src="docs/screenshots/memory.png" width="300" alt="Memory tab: physical and virtual memory usage and memory areas">
  <img src="docs/screenshots/settings.png" width="300" alt="Settings tab: auto optimization, hotkey and tray icon colors">
  <img src="docs/screenshots/compact.png" width="260" alt="Compact mode">
</p>

## Features

- **8 memory areas**: process working sets, system file cache, modified file cache (disk flush),
  modified page list, standby list (low priority / full), combined page list, registry cache.
  They run in a deliberate order, so each step picks up what the previous one released.
- **Auto optimization**: every N hours and/or when free memory drops below X %, with a cooldown so it can't loop.
- **Windows service** (optional): auto optimization even before anyone logs in.
- **Global hotkey** (default `Ctrl + Alt + M`), conflict detection.
- **Tray icon** with live memory % and custom normal/warning/danger colors; middle-click to optimize.
- **Process exclusion list**, notifications, compact mode, always-on-top, low priority, dark/light theme.
- **Languages**: English, Türkçe, Deutsch, Français, Español, Русский.
- **Run on startup** through Task Scheduler (elevated, no UAC prompt, no 72 h time limit), Start menu shortcut.
- History tab and log file: `%APPDATA%\Purgo\`.

## Command line

| Argument | Effect |
|---|---|
| `--minimized` | start hidden in the notification area |
| `--optimize` | optimize once with the saved areas, print the result, exit code 0/1 |
| `--reset` | delete settings and start with defaults |
| `--install-service` / `--uninstall-service` | manage the background service |
| `--selftest <report.txt>` | end-to-end self-test (needs admin, uses a temp data folder) |

## Build

```powershell
cargo build --release          # -> target\release\purgo.exe
```

If linking fails with `LNK1104` the project path is too long; set a shorter target folder:
`$env:CARGO_TARGET_DIR = "C:\purgo-target"`.

## Tests

```powershell
$env:__COMPAT_LAYER = "RunAsInvoker"; cargo test     # unit tests (no admin)
.\tests\gui-test.ps1 -Exe .\target\release\purgo.exe -Out .\test-out   # 20 UI/tray/hotkey checks
Start-Process .\target\release\purgo.exe -Verb RunAs -ArgumentList '--selftest', "$PWD\selftest.txt"   # 21 admin checks
```

The GUI test briefly moves the mouse to click inside the window.

## Robustness notes

| Common pitfall in memory cleaners | Purgo |
|---|---|
| `AdjustTokenPrivileges` "succeeds" without granting the privilege | checks `ERROR_NOT_ALL_ASSIGNED`, reports per area |
| Admin apps can't auto-start from the `Run` registry key | Task Scheduler logon task with highest privileges |
| Optimization freezes the UI / runs overlap | single background worker, queued duplicates collapsed |
| Low-memory trigger loops forever | cooldown + minimum gap between runs |
| GDI/HICON leak when redrawing the tray icon | bitmaps and old icons freed (verified: 500 redraws, no growth) |
| Tray icon disappears when Explorer restarts | re-added on `TaskbarCreated` |
| Corrupt or BOM-prefixed settings file resets/crashes | BOM accepted; corrupt file backed up to `.bak`; atomic saves |

## Credits

Inspired by [Windows Memory Cleaner](https://github.com/IgorMundstein/WinMemoryCleaner) by Igor Mundstein.
Purgo is an independent implementation; no code was copied.

## License

MIT
