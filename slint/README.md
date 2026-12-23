# Chocobar Slint PoC (`feat/slint-poc`)

Proof-of-concept Rust + Slint frontend (software renderer) over the unchanged shared Chocobar C core.
Lives alongside `native/`, `linux/`, and `macos/` without modifying them or replacing the live `v1.6.10` runtime.

## What is proved here

- Shared C core (`chocobar.c`, `p_utils.c`, `p_svg.c`, `p_subs.c`, `p_tokens.c`, `p_agg.c`) compiled inside Cargo via `build.rs` (`cc` crate) with the same `PARTS` subsequence drift guard as `linux/build.sh`.
- Icon geometry comes straight from `native/src/p_svg.c` via `cbSvgFlatById()` (single source of truth).
- Declarative UI in `ui/bar.slint` and `ui/menu.slint` rendered via `MinimalSoftwareWindow` into a thin X11 32-bit ARGB host (`src/platform/linux_x11.rs`):
  - managed window with `_NET_WM_STATE_BELOW`, `SKIP_TASKBAR`, `SKIP_PAGER`, `STICKY`, `_MOTIF_WM_HINTS` (no decorations), `InputHint=False`, `_NET_WM_USER_TIME=0`, no `_KDE_NET_WM_BLUR_BEHIND_REGION`
  - right-click popup menu opened on `ButtonRelease` (not `ButtonPress`), bounds-checked pointer grab, left-button-only select, Escape nav, release swallow on outside dismiss
  - `Comic Neue` bundled as SIL-OFL-1.1 fallback when `Segoe Print` is unavailable on POSIX

## Measured on Linux (private Xvfb, release build)

- Binary size: `6.9M` (`target/release/chocobar-slint`, stripped, thin LTO, `opt-level = "s"`)
- RSS: `22,692 KB` (`~22.2 MB`) vs live C/Cairo `chocobar-linux` `42,124 KB` (`~41.1 MB`)
- Linked UI/graphics libs: zero `cairo`, `libGL`, `vulkan`, `wayland`, or `qt` (`libfontconfig.so.1` retained indirectly by Slint `systemfonts` for CJK/system fallback)
- Incremental release rebuild: `~9.6s`

## Build and test

```bash
cd slint
cargo build -j 8 --release
./target/release/chocobar-slint --version
```

Never run a dev build against Desktop 1 or the live `DBUS_SESSION_BUS_ADDRESS`; use a private `Xvfb` + private `dbus-daemon` + `CHOCOBAR_NO_SELFHEAL=1` + throwaway `WIZBAR_CONFIG`.

## Third-party licenses

- **Chocobar code:** MIT License (see `../LICENSE`).
- **Slint:** Used under the [Slint Royalty-Free License 2.0](https://slint.dev/docs/slint/src/licenses/LicenseRef-Slint-Royalty-free-2.0.html) (or GPL-3.0-only). **Built with Slint** (https://slint.rs).
- **Comic Neue** (`assets/ComicNeue-Regular.otf`, `assets/ComicNeue-Bold.otf`): SIL Open Font License 1.1 (see `assets/OFL-ComicNeue.txt`).
