# Chocobar Slint PoC (`feat/slint-poc`)

Proof-of-concept Rust + Slint frontend (software renderer) over the unchanged shared Chocobar C core.
Lives alongside `native/`, `linux/`, and `macos/` without modifying them or replacing the live `v1.6.10` runtime.

## What is proved here

- Shared C core (`chocobar.c`, `p_utils.c`, `p_svg.c`, `p_subs.c`, `p_tokens.c`, `p_agg.c`) compiled inside Cargo via `build.rs` (`cc` crate) with the same `PARTS` subsequence drift guard as `linux/build.sh`.
- Icon geometry comes straight from `native/src/p_svg.c` via `cbSvgFlatById()` (single source of truth).
- Declarative UI in `ui/bar.slint`, `ui/menu.slint`, `ui/dash.slint`, and `ui/subs.slint` rendered via `MinimalSoftwareWindow` into a thin X11 32-bit ARGB host (`src/platform/linux_x11.rs`):
  - managed bar window (`_NET_WM_STATE_BELOW`, `SKIP_TASKBAR`, `SKIP_PAGER`, `STICKY`, `_MOTIF_WM_HINTS` no decorations, `InputHint=False`, `_NET_WM_USER_TIME=0`, no blur hint, `ShapeInput` click-through corners)
  - right-click popup menu opened on `ButtonRelease` (not `ButtonPress`), bounds-checked pointer grab, left-button-only select, Escape nav, release swallow on outside dismiss
  - Token Usage board (`docs/img/tokens-dashboard.png` styling + Linux `v1.6.10` day-scoped `BY APP` & `BY MODEL` tables, `keyColor` hashing, heatmap hover tooltip, unmapped layout-fit + open-time centring, title-band drag, `WM_DELETE_WINDOW`, `Esc`/`q` close)
  - Subscriptions board (`docs/img/subscriptions-board.png` styling, SVG donut arcs, `OK`/`STALE`/`NO DATA` pills, dashed rules, local `wallNowLocalMs()` footer timestamp)
  - `Comic Neue` bundled as SIL-OFL-1.1 fallback when `Segoe Print` is unavailable on POSIX

## Measured on Linux (private Xvfb, release build)

- Binary size: `7.6M` (`target/release/chocobar-slint`, stripped, thin LTO, `opt-level = "s"`)
- RSS: `~22.2 MB` bar-only, `~30.9 MB` with Token Usage board open, `~29.3 MB` with Subscriptions board open (vs live C/Cairo `chocobar-linux` `~34.4-41.1 MB` idle)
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
