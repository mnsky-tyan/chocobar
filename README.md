# Chocobar

[![License: MIT](https://img.shields.io/badge/license-MIT-D493AA.svg)](LICENSE)
[![Built with Slint](https://img.shields.io/badge/UI-Rust_%2B_Slint-F0DEE4.svg)](https://slint.rs)
[![Platforms](https://img.shields.io/badge/platforms-Windows_%7C_Linux_%7C_macOS-E8D8C3.svg)](#install-and-run)
[![Latest Release](https://img.shields.io/github/v/release/mnsky-tyan/chocobar?color=D493AA&label=release)](https://github.com/mnsky-tyan/chocobar/releases/latest)

Chocobar is a lightweight floating status bar that sits above your terminal window. It shows live system readouts (GPU, CPU, temperature, memory, volume, battery, clock), tracks local AI coding token usage with a 26-week heatmap dashboard, and watches subscription quotas before you hit a cap.

It stays lean - roughly **30-55 MB of RAM** and **under 1% total CPU** - with zero Electron, zero Node runtime, and zero telemetry. Every visual detail, button, toggle, polled metric, icon, token store, and quota endpoint is configured in one plain JSON/JSONC file (`~/.wizbar/config.json`) that hot-reloads on save.

[Screenshots](#screenshots) · [Icons](#built-in-icons) · [What Is Clickable](#what-is-clickable) · [Install](#install-and-run) · [Customization](#customization) · [Testing](#testing) · [Licenses](#licenses)

## Screenshots

The bar floating above a working terminal:

![Chocobar above a terminal window](docs/img/bar-terminal.png)

Token Usage dashboard (daily heatmap, period summaries, day-scoped app/model breakdowns, request counts):

![Chocobar Token Usage dashboard](docs/img/tokens-dashboard.png)

Subscriptions board (remaining quota rings, reset countdowns, and cap status pills):

![Chocobar Subscriptions board](docs/img/subscriptions-board.png)

## Built-in Icons

All 12 built-in icons share one 24x24 stroke geometry (`native/src/p_svg.c`) across Windows, Linux, and macOS:

![Chocobar built-in icons](docs/img/icons-sheet.png)

| Icon name | Default chip | Appearance | Notes |
|---|---|---|---|
| `bow` | `modules.pet` | Bow tie | Click toggles companion process (`on`/`off`). |
| `diamond` | `tokens` | Rhombus | Defaults to `theme.yellow`; opens Token Usage. |
| `gauge` | `subs` | Arc dial + needle | Rotates active plans; opens Subscriptions. |
| `bolt` | `modules.shortcut` | Lightning bolt | Runs `modules.shortcut.command` on click. |
| `clock` | `modules.clock` | Dial + hands | Local time using `modules.clock.format`. |
| `gpu` | `modules.gpu` | GPU card + fan | Auto-hides if no readable counter exists. |
| `cpu` | `modules.cpu` | IC chip + pins | Turns `theme.warn` at `modules.cpu.warnAt`. |
| `temp` | `modules.cputemp` | Thermometer | Supports `"unit": "C"` or `"F"`. |
| `ram` | `modules.ram` | Memory stick | Turns `theme.warn` at `modules.ram.warnAt`. |
| `vol` | `modules.volume` | Speaker + waves | Switches automatically to `mute` at `0%`. |
| `mute` | `modules.volume` | Speaker + X | Shown when volume is `0%`. |
| `bat` | `modules.battery` | Battery outline | Dynamic inner fill; green when charging, red when low on battery. |

**Add your own icons:** declare named 24x24 SVG stroke paths under `theme.icons[]`, then reference them from `modules.custom[].icon`. You can also pass any built-in name above, a Unicode/Nerd Font codepoint (`"U+2605"`), or an emoji directly:

```json
"theme": {
  "icons": [
    { "name": "moon", "d": "M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8z", "w": 2.2 }
  ]
}
```

## What Is Clickable

Everything interactive highlights with a soft pill on hover, switches to a hand cursor, and shows a tooltip.

### On the bar

| Control | Action |
|---|---|
| **Diamond** (tokens chip) | Opens or closes the **Token Usage** dashboard (switching straight from Subscriptions if open). |
| **Gauge** (subscriptions chip) | Opens or closes the **Subscriptions** board. |
| **Bolt** (`modules.shortcut`) | Runs `modules.shortcut.command` detached. |
| **Bow** (`modules.pet`) | Starts or stops `modules.pet.exePath` and updates `on`/`off`. |
| **Custom buttons** (`modules.custom[]`) | Left-click runs `command` (or `clickCommand`); if `toggle: true`, flips state and passes `on` / `off`. Polled chips (`intervalMs > 0`) run `clickCommand` only when you set one, so polling scripts never fire accidentally on click. |
| **Metric chips** (`gpu`, `cpu`, `cputemp`, `ram`, `volume`, `battery`, `clock`) | Read-only by default. Add `"clickCommand": "..."` to any module (for example `btop` on `cpu` or `pavucontrol` on `volume`) to make it a clickable button. |
| **Right-click anywhere on the bar** (or tray icon) | Opens the frosted context menu (`Token dashboard`, `Subscription dashboard`, `Start on login` / `Start with Windows`, `Edit config`, `Open config folder`, `Check for updates`, `Reload chocobar`, `Quit chocobar`). Closes on outside click or `Esc`. |
| **Left-click tray icon** (Windows) | Toggles the Token Usage dashboard. |

Example bar with custom pills, icons, label prefixes, and right-side actions (`modules.custom[]` + built-in overrides, `bar.spacing: 18`):

![Chocobar custom buttons and pills](docs/img/custom-buttons.png)

*Left: custom SVG `moon` toggle (`Focus off`) and Unicode `U+2605` button (`Notes`). Right: custom `bolt` button (`Build`), clickable `CPU` prefix, Fahrenheit temperature (`T`), RAM, charging battery, and clock.*

### Inside Token Usage & Subscriptions

| Control | Action |
|---|---|
| **Heatmap cell** (Token Usage) | Hover shows a dark tooltip (`YYYY-MM-DD · <tokens>`). Click filters `BY APP` and `BY MODEL` to that day and resizes the board to fit. |
| **Click anywhere outside a cell** (or click the same cell again) | Resets Token Usage back to all-time and restores the full window height. |
| **`refresh`** button | Rescans local token logs immediately (or re-fetches all subscription quotas immediately). |
| **`×`** close button, `Esc`, or `q` | Closes the active dashboard while leaving the bar running. |
| **Title bar** | Left-click and drag to move the dashboard anywhere (including across screen edges). |

## Install and Run

Chocobar ships the unified **Rust + Slint UI** (`slint/`) across **Linux (X11)**, **Windows (Win32 MSVC)**, and **macOS (AppKit `NSPanel`)** over the shared C core as `releases/latest` (starting with `v2.0.0`). First run automatically writes [config.example.json](config.example.json) to `~/.wizbar/config.json` if none exists.

Legacy standalone C builds remain archived under [v1.6.10](https://github.com/mnsky-tyan/chocobar/releases/tag/v1.6.10) (`native/` and `linux/`).

Download binaries from [GitHub Releases (`Latest`)](https://github.com/mnsky-tyan/chocobar/releases/latest). No installer or admin rights are required.

### Linux

```sh
gh release download --repo mnsky-tyan/chocobar --pattern chocobar-linux
sudo apt install libx11-6 libxrender1 libxfixes3 libxcursor1 \
                 libdbus-1-3 libfontconfig1 libcurl4t64
mkdir -p ~/.local/bin
install -m 0755 chocobar-linux ~/.local/bin/chocobar-linux
# Optional: enable the Intel i915 GPU chip via perf counters capability only:
sudo setcap cap_perfmon+ep ~/.local/bin/chocobar-linux
# Optional: install the systemd user unit so "Start on login" toggles it:
cp linux/chocobar.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now chocobar.service
```

### Windows

Download `chocobar-windows.exe` from [releases/latest](https://github.com/mnsky-tyan/chocobar/releases/latest) and launch it. Your config lives at `%USERPROFILE%\.wizbar\config.json` and survives upgrades. (CI-built with MSVC and smoke-tested under Wine; report any native multi-monitor DPI or Acrylic quirks in Issues.)

### macOS

Download and unzip `Chocobar-macos.zip` from [releases/latest](https://github.com/mnsky-tyan/chocobar/releases/latest) (macOS 13+, built and Aqua screenshot-verified on `macos-26-intel`) and run `Chocobar.app`.

### CLI flags

- `--config <path>` (or `WIZBAR_CONFIG` env var, `--config` wins): use a custom config file.
- `--open-dash`: open the Token Usage dashboard on startup.
- `--open-subs`: open the Subscriptions board on startup.
- `--version`: print the version string and exit.
- `-h` / `--help`: print usage and exit.

Chocobar enforces a single-instance lock (`flock` on Unix, named mutex on Windows).

### Build from source

```bash
# Unified Slint UI (Linux / Windows cross-compile / macOS)
cd slint
cargo build -j 8 --release
./target/release/chocobar-slint --version

# Legacy native Win32 (mingw-w64)
bash native/build.sh

# Legacy Linux Cairo bar
bash linux/build.sh
```

See [slint/README.md](slint/README.md), [native/README.md](native/README.md), and [linux/README.md](linux/README.md) for OS-specific toolchain notes.

## Customization

Start from [config.example.json](config.example.json) (automatically written on first run if `~/.wizbar/config.json` is missing). All keys are optional, accept JSONC `//` and `/* */` comments, and hot-reload on save. Colors are `#RRGGBB` and sizes are CSS pixels (DPI-scaled).

### `bar` - the strip

| Key | Default | What it does |
|---|---|---|
| `height` | `24` | Bar height in CSS px (`30` in `config.example.json`). |
| `width` | `0` | Fixed width in CSS px when `follow` is `false` (`0` = auto-fit chips). |
| `x` / `y` | centered / `gap` | Fixed position in CSS px when `follow` is `false`. |
| `follow` | `true` | Follow the target window (`terminal.className` / `terminal.title`). |
| `align` | `0` | `0` = center, `1` = match active terminal width/x, `2` = full screen width. |
| `gap` | `8` | Space between the terminal top edge and the bar. |
| `fontSize` | `12` | Chip text size (`10` in `config.example.json`). |
| `fontFamily` | `"Cascadia Mono"` | CSS font stack (`"Segoe Print"` in `config.example.json`; falls back to bundled `Comic Neue` if missing on POSIX). |
| `backgroundTint` | `"#FBF2E2"` | Strip background color (`"#E8D8C3"` in `config.example.json`). |
| `backgroundAlpha` | `110` | Strip opacity `0-255` (`0` is honored). |
| `backdrop` | `"acrylic"` | `"acrylic"` uses `backgroundAlpha`; `"solid"` forces opaque (`255`). |
| `radius` | `8` | Corner radius `0-26`. |
| `spacing` | `14` | Horizontal gap between chips (`2-64`, Slint UI; `bgColor` pills add `6px` per side, so `14+` keeps adjacent pills separated). |
| `paddingX` | `16` | Left/right inner bar padding (`0-80`, Slint UI). |
| `borderColor` | `theme.divider` | Optional hairline border color (Slint UI). |
| `borderOpacity` | `55` | Hairline border opacity `0-100` (Slint UI). |

### `menu` - right-click popup (Slint UI)

| Key | Default | What it does |
|---|---|---|
| `alpha` | `210` | Popup opacity `80-255` (`210` is slightly see-through over desktop blur). |
| `tint` | auto | Optional `#RRGGBB` override (defaults to a softened pastel derived from `bar.backgroundTint` and `bar.backgroundAlpha`). |
| `radius` | `8` | Corner radius `0-20`. |
| `fontSize` | `9` | Menu text size `7-16`. |

![Chocobar frosted right-click context menu](docs/img/context-menu.png)

*Rendered at the default `menu.alpha: 210` over a mock translucent backdrop; on Linux/KDE, Windows, and macOS the compositor supplies live blur behind the popup.*

### `theme` - colors and custom SVG icons

| Key | Default | What it does |
|---|---|---|
| `fg` / `fgDim` | `"#080808"` / `"#5a5245"` | Primary and secondary text. |
| `pink` / `pinkDeep` | `"#E8C7D0"` / `"#D493AA"` | Hover pill accent and signature ring/highlight pink. |
| `pinkBg` | `"#FEF7F9"` | Dashboard window background. |
| `warn` / `good` / `yellow` | `"#A00000"` / `"#006400"` / `"#B8A96A"` | Alert, healthy/charging, and stale/token colors. |
| `divider` | `"#D9CCB2"` | Hairlines and dashed separators. |
| `iconColor` / `iconOpacity` | `""` (`pinkDeep`) / `90` | Default icon color and opacity `0-100` (`0` is honored). |
| `heatmap` | 5 shades | Daily usage ramp, light to dark. |
| `icons` | `[]` | Up to 16 named 24x24 SVG paths (`{ "name", "d", "w" }`). |

### `modules` - built-ins and custom buttons

Every built-in module (`gpu`, `cpu`, `cputemp`, `ram`, `volume`, `battery`, `clock`, `shortcut`, `pet`) accepts `enabled`. In the Slint UI, built-ins also accept optional `label` (verbatim text prefix - include a trailing space like `"CPU "`), `color`, `iconColor`, and `clickCommand` (and `tokens`/`subs` accept `label`, `color`, `iconColor`). `cpu`, `cputemp`, and `ram` accept `warnAt`; `cputemp` accepts `"unit": "C" | "F"`; `clock` accepts `format` (`{MMM}`, `{dd}`, `{Wkk}`, `{HH}`, `{mm}`, `{ss}`).

**Custom buttons, toggles, and polled chips (`modules.custom[]`, up to 16):**

```json
{
  "enabled": true,
  "side": "left",
  "icon": "moon",
  "label": "Focus",
  "activeLabel": "Focus on",
  "offLabel": "Focus off",
  "color": "#5a5245",
  "iconColor": "#D493AA",
  "activeColor": "#006400",
  "bgColor": "#F0DEE4",
  "title": "Toggle focus mode",
  "toggle": true,
  "command": "focus-script"
}
```

- `side`: `"left"` (default) or `"right"` (Slint UI).
- `icon`: built-in name, `theme.icons[]` name, `"U+XXXX"`, or emoji.
- `label`, `activeLabel`, `offLabel`: text for normal buttons or toggle states (`toggle: true` appends ` on` / ` off` to `command` and preserves state across config reloads).
- `color`, `iconColor`, `activeColor`, `bgColor`: independent text, icon, active-toggle, and rounded pill fill colors (Slint UI).
- `title`: hover tooltip.
- `intervalMs`: polls `command` in the background (min `1000` ms, **5 s kill timeout**, first trimmed line only, `$v` substitution via `format`, optional `warnAbove` / `warnBelow` red thresholds). Pair with `clickCommand` to make a polled chip open a tool on click.

### `dashboard`, `tokens`, `subs`, `terminal`, `general`

| Key | Default | What it does |
|---|---|---|
| `dashboard.width` / `height` | `900` / `520` | Token Usage window size in CSS px. |
| `dashboard.fontFamily` | `bar.fontFamily` | Optional separate font stack for both dashboards (Slint UI). |
| `dashboard.modelRows` | `13` | Cap for `BY MODEL` rows (`1-50`, Slint UI). |
| `tokens.enabled` | `true` (`false` in `config.example.json`) | Master switch for local session log scanning. |
| `tokens.rescanMinutes` | `1` | Scan interval `1-60` minutes. |
| `tokens.cachePath` | `""` | Optional legacy seed JSON path (defaults to `~/.wizbar/token-cache.json`). |
| `tokens.appFilter` | `[]` | Allowlist of raw app keys (empty = all). |
| `tokens.labels` | `{}` | Display-name map, e.g. `{ "pi": "pi-wsl" }`. |
| `tokens.sources[]` | `[]` | Up to 8 JSONL stores (`app`, `path`, `enabled`, `recursive`, `fileName`, `fields`, `timestampFormat`, `providers`, `exclude`, `record`, `modelSetting`, `ledger`, `totalFields`). |
| `tokens.estimateMissingUsage` | `true` | Estimates bridged routes reporting all-zero usage (`tokens.estimate`: `inputFactor`, `saturateTokens`, `outputFactor`). |
| `subs.enabled` | `false` | Master switch for the gauge chip and Subscriptions board. |
| `subs.intervalMinutes` / `fetchTimeoutMs` / `rotateSec` | `2` / `20000` / `60` | Quota poll interval, per-provider timeout, and chip rotation cadence. |
| `subs.width` / `height` | `880` / `580` | Subscriptions board size in CSS px. |
| `subs.providers[]` | `[]` | Up to 6 entries: `chatgpt`, `zai`, `antigravity` (explicit `authPath` or `vscdbPath`, optional `clientId`/`clientSecret`), or `generic` REST endpoint (`url`, `method`, `body`, `auth`, `headers`, `windows[]`, `require`, `insecure`). |
| `terminal.className` / `title` | `""` / `""` | Window class(es) and optional title substring to follow. |
| `general.showTray` / `autoStart` / `debug` / `checkUpdates` | `true` / `true` / `false` / `false` | Tray icon, autostart default, verbose logging, and opt-in GitHub version check. |

### Token accounting & privacy

Every total follows `total = input + output + cache read + cache write` (unless a source sets `totalFields`, e.g. `"input,output"` for gateway ledgers alongside `"ledger": true`).

Chocobar has **no telemetry**. On a fresh install using `config.example.json`, `tokens.enabled` and `subs.enabled` start `false`, so nothing is scanned and no quota API is called until you opt in. `general.checkUpdates` makes a single read-only request to the GitHub Releases API when enabled. All personal credentials stay strictly in your local files, never in the repo. Internal config folder paths keep the historical `~/.wizbar` name for compatibility.

## Testing

```bash
# Rust unit tests, format, clippy, and Slint Xvfb behaviour suite
cd slint
cargo fmt --check
cargo clippy -j 8 --all-targets -- -D warnings
cargo test -j 8
bash tests/behaviour.sh ./target/release/chocobar-slint

# Shared C core portable checks + legacy Linux behaviour suite
npm test
```

CI runs `slint-ci.yml` on Linux (`json.tool`, `shellcheck`, `rustfmt`, `clippy`, `cargo test`, release build, `ldd` graphics-lib guard, and `slint/tests/behaviour.sh`), Windows MSVC, and macOS Aqua (`macos-26-intel` screenshot captures), plus `ci.yml` and `scripts/token_regression.py` for the legacy core.

## Layout

```text
config.example.json       default README-matched config template (no secrets)
docs/img/                 README screenshots, custom buttons, context menu, and built-in icons sheet
slint/                    unified Rust + Slint UI over the shared C core
  ui/                     bar, menu, dash, subs, tooltip Slint views
  src/                    main, boards, custom, extra_cfg, format, core_ffi, instance
  src/platform/           thin Linux X11, Windows Win32, and macOS AppKit hosts
  tests/behaviour.sh      tracked Xvfb smoke & behaviour suite
native/                   legacy Win32 C implementation and shared C core (PARTS)
linux/                    legacy Linux X11/Cairo C implementation and test suite
macos/                    shared POSIX Win32 adapter and legacy macOS probe
scripts/                  portable regression checks and Windows token harness
```

## Licenses

- **Chocobar:** [MIT License](LICENSE).
- **Slint:** [Slint Royalty-Free License 2.0](https://slint.dev/docs/slint/src/licenses/LicenseRef-Slint-Royalty-free-2.0.html) (or GPL-3.0-only). Built with Slint (https://slint.rs).
- **Comic Neue** fallback font (`slint/assets/`): SIL Open Font License 1.1 (`slint/assets/OFL-ComicNeue.txt`).
- **jsmn** (`native/vendor/jsmn.h`): retains its original MIT license notice.
