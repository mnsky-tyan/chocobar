# Chocobar Slint Unified UI (`feat/slint-poc`)

Single Rust + Slint frontend (software renderer) over the unchanged shared Chocobar C core, verified across **Linux (X11)**, **Windows (Win32 MSVC + MinGW GNU)**, and **macOS (AppKit `NSPanel`, macOS 26.7.3 Aqua)**.
Lives alongside `native/`, `linux/`, and `macos/` without modifying them. Pre-releases `v1.7.0-slint.1` through `v1.7.0-slint.8` ship side by side while `v1.6.10` remains `releases/latest` until promoted.

## Architecture

- **Shared UI (`ui/`):** `bar.slint`, `menu.slint`, `dash.slint`, `subs.slint`, `tooltip.slint` - Windows visual baseline (`docs/img/*.png`) + Linux `v1.6.10` functional improvements (day-scoped `BY APP` & `BY MODEL`, `keyColor` hashing, unmapped layout-fit + open-time centring).
- **Shared C core (compiled in `build.rs` via `cc`, `PARTS` drift-guarded against `native/build.sh`):**
  - POSIX (Linux / macOS): `chocobar.c`, `p_utils.c`, `p_svg.c`, `p_subs.c`, `p_tokens.c`, `p_agg.c` + `macos/src/adapter.m` (uses system `libcurl`).
  - Windows: adds `native/src/p_metrics.c` (real Win32 CPU/GPU/RAM/temp/vol/battery/pet), normalizes CRLF on checkout, and guards off the three `#ifdef CHOCOBAR_PORTABLE` libcurl blocks in `p_subs.c` so `WINHTTP.dll` is used directly (zero libcurl dependency).
- **Shared Rust logic (`src/`):** `main.rs`, `core_ffi.rs`, `boards.rs`, `format.rs`, `extra_cfg.rs` (zero-dependency JSONC reader for `bar.backdrop`, `bar.spacing`, `bar.paddingX`, `bar.borderColor`, `bar.borderOpacity`, `menu.*`, `dashboard.fontFamily`/`modelRows`, built-in `label`/`color`/`iconColor`/`clickCommand`/`unit`, and custom `side`/`iconColor`/`bgColor`/`activeColor`/`activeLabel`/`offLabel`/`clickCommand`), `custom.rs` (`modules.custom[]` background poller with 5 s timeout, first-line trim, `$v` formatter, warn bands, identity-preserving toggles, `theme.icons[]` SVG + `U+XXXX` glyphs), shortcut chip, first-run `config.example.json` writer, unified Slint tooltip window, opt-in `general.checkUpdates` probe via `p_subs.c`, `Comic Neue` SIL-OFL-1.1 fallback font when `Segoe Print` is missing.
- **Thin per-OS hosts (`src/platform/`):**
  - **Linux (`linux_x11.rs`):** 32-bit ARGB managed window (`BELOW`, `SKIP_TASKBAR`, `SKIP_PAGER`, `STICKY`, `_MOTIF_WM_HINTS` undecorated, `InputHint=False`, `_NET_WM_USER_TIME=0`, no blur hint on bar, rounded `_KDE_NET_WM_BLUR_BEHIND_REGION` on popup menu only, `ShapeInput` click-through corners), `_NET_WM_MOVERESIZE` border-crossing board drag with `ConfigureNotify` sync, `WM_CLASS` hints (`chocobar`, `chocobar-menu`, `chocobar-tip`, `chocobar-dash`, `chocobar-subs`), `systemd --user` autostart toggle, KWin geometry D-Bus follower.
  - **Windows (`windows_win32.rs`):** zero-extra-crate `extern "system"` host with `WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` + `UpdateLayeredWindow` (top-down 32-bpp premultiplied BGRA DIB), `EnumWindows` terminal following, `TrackMouseEvent` (`TME_LEAVE`), `WM_CAPTURECHANGED` drag guard, `WM_RBUTTONUP` popup menu, `Shell_NotifyIconW` tray icon, HKCU `Run` autostart + self-heal, `windows_subsystem = "windows"` with safe `AttachConsole` (only when `STD_OUTPUT_HANDLE` is invalid so piped stdout works cleanly).
  - **macOS (`macos_cocoa.rs` + `macos_host.m` + `macos_metrics.m`):** ARC-compiled Objective-C bridge for non-activating `NSPanel` (`NSStatusWindowLevel`, `CanJoinAllSpaces | FullScreenAuxiliary | Stationary | IgnoresCycle`, `NSApplicationActivationPolicyAccessory`), `CGImage` premultiplied BGRA layer upload, `CGWindowListCopyWindowInfo` frontmost-window tracking, native metrics (`host_statistics` CPU/RAM, `IOKit` battery, `CoreAudio` volume; temp/GPU report `-1.0` honestly).

## Verified matrix

### Local (private `Xvfb :97` + Wine)
- **Linux release (`7.6M` binary):** `ALL_POC_CHECKS_OK` (`23,260 KB` RSS bar-only), `ALL_BOARDS_VERIFIED` (`31,652 KB` Token, `29,984 KB` Subs), `PARITY_OK` (shortcut chip, custom `star` SVG chip `val 7` warn-red, `U+2605` toggle chip, white bordered tooltip `Run: true`); zero `cairo`, `libGL`, `vulkan`, `wayland`, or `qt` (`libfontconfig.so.1` retained indirectly by Slint `systemfonts`).
- **Windows GNU cross-compile (`15M` PE32+ GUI exe):** built-in Windows DLLs only (`kernel32`, `user32`, `gdi32`, `advapi32`, `shell32`, `ole32`, `oleaut32`, `msvcrt`, `ntdll`, `pdh`, `winhttp`, `dwrite`, `bcryptprimitives`, `api-ms-win-core-*`); zero `libcurl`, `libgcc`, `libstdc++`, `libwinpthread`, Qt, Cairo, or GPU DLLs. Wine smoke test verified bar, Token Usage (`900x480`), and WinHTTP Subscriptions (`880x239`) with local HKT timestamps.

### GitHub Actions CI (`.github/workflows/slint-ci.yml`, run `51294061202` on `3f2cad1`)
- **`linux` (`ubuntu-latest`):** green in `2m33s` (`chocobar-slint-linux` artifact `4.27 MB` zipped)
- **`windows` (`windows-latest`, MSVC `/std:c11`):** green in `3m23s` (`chocobar-slint-windows` artifact `4.15 MB` zipped, `Start-Process` `--version` check passed)
- **`macos` (`macos-26-intel`, Aqua `26.7.3`):** green in `10m28s` (`chocobar-slint-macos` artifact `4.27 MB` zipped); captured real Aqua screenshots (`macos_dash.png`, `macos_subs.png`) showing no Dock icon, floating translucent bar with live `host_statistics`/`CoreAudio` metrics, Token Usage board, and `libcurl` Subscriptions board.

## Remaining follow-up notes

- `macos-26` (ARM64) hit GitHub Actions capacity queue timeouts during testing; CI uses `macos-26-intel` (x86_64 macOS 26 Tahoe) for responsive runs.
- Real Windows hardware testing (Acrylic behind strip, Windows Terminal multi-monitor DPI tracking, tray click, HKCU Run autostart) and native macOS interactive verification (right-click menu, terminal-following, tooltips) remain unverified outside Wine/CI snapshots.
- `feat/slint-poc` has not been merged into `main` yet (promote once real Windows hardware testing is complete).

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

# macOS (native)
MACOSX_DEPLOYMENT_TARGET=13.0 cargo build -j 8 --release
./target/release/chocobar-slint --version
```

Never run a dev build against Desktop 1 or the live `DBUS_SESSION_BUS_ADDRESS`; use a private `Xvfb` + private `dbus-daemon` + `CHOCOBAR_NO_SELFHEAL=1` + throwaway `WIZBAR_CONFIG`.

## Third-party licenses

- **Chocobar code:** MIT License (see `../LICENSE`).
- **Slint:** Used under the [Slint Royalty-Free License 2.0](https://slint.dev/docs/slint/src/licenses/LicenseRef-Slint-Royalty-free-2.0.html) (or GPL-3.0-only). **Built with Slint** (https://slint.rs).
- **Comic Neue** (`assets/ComicNeue-Regular.otf`, `assets/ComicNeue-Bold.otf`): SIL Open Font License 1.1 (see `assets/OFL-ComicNeue.txt`).
