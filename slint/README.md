# Chocobar Slint PoC (`feat/slint-poc`)

Proof-of-concept Rust + Slint frontend (software renderer) over the unchanged shared Chocobar C core.
Lives alongside `native/`, `linux/`, and `macos/` without modifying them or replacing the live `v1.6.10` runtime.

## What is proved here

- Shared C core compiled inside Cargo via `build.rs` (`cc` crate) with the same `PARTS` subsequence drift guard as `linux/build.sh`:
  - POSIX: `chocobar.c`, `p_utils.c`, `p_svg.c`, `p_subs.c`, `p_tokens.c`, `p_agg.c` (+ `macos/src/adapter.m` and `linux/src/{p_metrics_linux,geomdbus,selfheal}.c` on Linux)
  - Windows: adds `native/src/p_metrics.c` (real Win32 CPU/GPU/RAM/temp/vol/battery/pet) and guards off the three `#ifdef CHOCOBAR_PORTABLE` libcurl blocks in `p_subs.c` so `WINHTTP.dll` is used directly (zero libcurl dependency)
- Icon geometry comes straight from `native/src/p_svg.c` via `cbSvgFlatById()` (single source of truth).
- Declarative UI in `ui/bar.slint`, `ui/menu.slint`, `ui/dash.slint`, and `ui/subs.slint` rendered via `MinimalSoftwareWindow` into thin per-OS hosts (`src/platform/linux_x11.rs` and `src/platform/windows_win32.rs`):
  - **Linux X11 (`linux_x11.rs`):** 32-bit ARGB managed bar window (`_NET_WM_STATE_BELOW`, `SKIP_TASKBAR`, `SKIP_PAGER`, `STICKY`, `_MOTIF_WM_HINTS` no decorations, `InputHint=False`, `_NET_WM_USER_TIME=0`, no blur hint, `ShapeInput` click-through corners)
  - **Windows Win32 (`windows_win32.rs`):** zero-extra-crate `extern "system"` host using `WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` + `UpdateLayeredWindow` (top-down 32-bpp premultiplied BGRA DIB section), `EnumWindows` terminal following (`CASCADIA_HOSTING_WINDOW_CLASS`, `ConsoleWindowClass`, `VirtualConsoleClass`, `mintty` + `terminal.className`/`title`), `TrackMouseEvent` hover-leave tracking, `WM_RBUTTONUP` popup menu with `SetCapture` bounds-check, and draggable layered board windows (`WM_CLOSE`/`Esc`/`q`)
  - **Shared behavior across both OSes:** right-click popup menu opened on release, bounds-checked pointer grab, Escape nav, Token Usage board (`docs/img/tokens-dashboard.png` styling + Linux `v1.6.10` day-scoped `BY APP` & `BY MODEL` tables, `keyColor` hashing, heatmap hover tooltip, unmapped layout-fit + open-time centring, title-band drag), Subscriptions board (`docs/img/subscriptions-board.png` styling, SVG donut arcs, `OK`/`STALE`/`NO DATA` pills, dashed rules, local `wallNowLocalMs()` footer timestamp), `Comic Neue` SIL-OFL-1.1 fallback when `Segoe Print` is unavailable

## Measured (release builds)

### Linux (private Xvfb)
- Binary size: `7.6M` (`target/release/chocobar-slint`, stripped, thin LTO, `opt-level = "s"`)
- RSS: `~22.6 MB` bar-only, `~31.0 MB` with Token Usage board open, `~29.4 MB` with Subscriptions board open (vs live C/Cairo `chocobar-linux` `~34.4-41.1 MB` idle)
- Linked UI/graphics libs: zero `cairo`, `libGL`, `vulkan`, `wayland`, or `qt` (`libfontconfig.so.1` retained indirectly by Slint `systemfonts` for CJK/system fallback)
- Incremental release rebuild: `~14s`

### Windows cross-compile (`x86_64-pc-windows-gnu`, verified in Wine)
- Binary size: `15M` (`target/x86_64-pc-windows-gnu/release/chocobar-slint.exe`; `.text` 3.4 MB, `.data` 7.0 MB, `.rdata` 3.8 MB)
- Imported DLLs: built-in Windows system DLLs only (`kernel32`, `user32`, `gdi32`, `ole32`, `oleaut32`, `msvcrt`, `ntdll`, `pdh`, `winhttp`, `dwrite`, `bcryptprimitives`, `api-ms-win-core-*`) - zero `libcurl`, `libgcc`, `libstdc++`, `libwinpthread`, Qt, Cairo, or GPU DLLs
- Wine smoke test (private `WINEPREFIX` on `Xvfb :97`): `--version` prints `1.6.10-slint-poc`; bar (`1100x30+40+24`), Token Usage board (`900x480+190+160`), and Subscriptions board (`880x239+200+280`, fetched via `WINHTTP.dll`) render cleanly with real `p_metrics.c` readings and local clock formatting
- Note: console subsystem is currently left enabled so `--version` prints visibly; add `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` once moving past PoC

## Known gaps in PoC

- Windows `autostart_toggle` (HKCU `Run` registry value) is not wired yet
- `custom[]` / `shortcut` chips, unified bar tooltips, tray icon, and optional `checkUpdates` are not ported yet
- macOS `NSPanel` host + CI `macos-26` screenshot proof not started yet

## Build and test

```bash
# Linux
cd slint
cargo build -j 8 --release
./target/release/chocobar-slint --version

# Windows cross-compile from Linux (requires mingw-w64 + rustup target x86_64-pc-windows-gnu)
CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc \
CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc \
AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar \
cargo build -j 8 --release --target x86_64-pc-windows-gnu
WINEDEBUG=-all wine ./target/x86_64-pc-windows-gnu/release/chocobar-slint.exe --version
```

Never run a dev build against Desktop 1 or the live `DBUS_SESSION_BUS_ADDRESS`; use a private `Xvfb` + private `dbus-daemon` + `CHOCOBAR_NO_SELFHEAL=1` + throwaway `WIZBAR_CONFIG`.

## Third-party licenses

- **Chocobar code:** MIT License (see `../LICENSE`).
- **Slint:** Used under the [Slint Royalty-Free License 2.0](https://slint.dev/docs/slint/src/licenses/LicenseRef-Slint-Royalty-free-2.0.html) (or GPL-3.0-only). **Built with Slint** (https://slint.rs).
- **Comic Neue** (`assets/ComicNeue-Regular.otf`, `assets/ComicNeue-Bold.otf`): SIL Open Font License 1.1 (see `assets/OFL-ComicNeue.txt`).
