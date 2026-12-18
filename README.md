# Chocobar

Chocobar is a small bar that sticks to the top of your terminal window. It shows your computer's CPU, memory, temperature, battery and more, plus your token usage and coding subscriptions at a glance. It is lightweight - about **30 MB of memory** and **under 1% of your total CPU** (about 3% of a single core) - so it can sit on your screen all day. Customization lives in one plain text file, `config.json`. All data stays local: the bar reads the logs your tools already write on your disk and never uploads anything. Once you switch a subscription plan on, it asks that plan's own website how much quota you have left, using the login that plan already saved here.

## What it looks like

The bar, doing its job on top of a working terminal:

![The chocobar bar on top of a terminal](docs/img/bar-terminal.png)

The token dashboard - how many tokens you used today, this week, and over time, with a heatmap and a per-app breakdown:

![Chocobar token dashboard](docs/img/tokens-dashboard.png)

The subscription board - how much of each plan's quota you have left, before you hit a limit:

![Chocobar subscription board](docs/img/subscriptions-board.png)

## Features

Chocobar puts a thin, soft bar right above your terminal, and it follows that window as you move it around your screen - so it is always where you are already looking. On the bar sit small readouts for the things you care about while you work: your processor and graphics card, how much of your memory is in use, how hot the CPU is running, the volume, the battery, and the time. The CPU, temperature, and memory readouts take a limit you choose and turn a warning color once they cross it, so a problem catches your eye before it becomes a surprise.

If you use AI coding tools, the bar keeps count for you. It reads the session logs those tools already write on your own disk and adds up how many tokens you have spent, then shows that on the bar and in a dashboard. The dashboard lays out your usage as a daily heatmap, summary cards for today and the last week and month, a breakdown by app and by model, and request counts. A separate board watches your subscription plans and shows, for each one, how much of each time window you have left - so you can see a plan nearing its cap at a glance instead of finding out when it stops working.

None of this is tied to one company or one tool. Every source - a token store, a subscription plan, even a custom chip that prints the output of any command you like - is declared by you in the config file, so a new tool is one small entry away, never a code change. The whole look is yours too: the colors, the font, the spacing, which chips appear, how rounded the corners are, and how see-through the bar is. A right-click menu gives you the two boards, a reload, and a quick way to edit the config, and every change applies the moment you save the file.

## Install and run

Chocobar is a native Win32 executable: one file, no runtime, no Electron, no
Node. Download `chocobar.exe` from the [latest release](https://github.com/mnsky-tyan/chocobar/releases/latest)
and run it.

It needs no installer and no administrator rights. On the first run it writes an
annotated config template to `%USERPROFILE%\.wizbar\config.json` and reads that
file from then on; every setting hot-reloads on save, so you can edit it while
the bar is running. To start over, delete the file and relaunch.

The bar follows the terminal window it sits on and hides when that window is
minimized. Right-click the bar (or its tray icon) for the tray menu: the two
dashboards, `Start with Windows`, `Edit config`, `Open config folder`,
`Check for updates`, `Reload` and `Quit`.

**Updating** is a manual step: pick `Check for updates` from the tray menu (it
opens the releases page), download the new `chocobar.exe`, quit the running bar
from its tray menu, replace the file, and run it again. Your config is untouched -
it lives in `%USERPROFILE%\.wizbar\`, never next to the executable.

### Build from source

`native/build.sh` assembles the parts in `native/src/` and cross-compiles with
a mingw toolchain (system `x86_64-w64-mingw32-gcc` when one is on `PATH`,
otherwise Nix - `native/README.md` owns the toolchain details):

```bash
bash native/build.sh   # produces native/chocobar.exe
```

## Configuration

The native bar keeps its whole configuration in one JSON file:

```
%USERPROFILE%\.wizbar\config.json
```

Point it somewhere else with `chocobar.exe --config <path>` or the `WIZBAR_CONFIG` environment variable (`--config` wins). The file is **hot-reloaded on save** - no restart. On first use of a path the bar writes an annotated template there; after that the bar never writes the file again, so hand edits, comments, and personal wiring all survive (the tray menu's `Start with Windows` item is the one setting that lives in the registry instead, precisely so it cannot be overwritten).

Everything below is optional: delete a key and the built-in default applies. Sizes are CSS pixels (the bar scales them by the display DPI), colors are `#RRGGBB`.

Every `Default` in the tables below is that built-in fallback. The complete starting point at the end of this section is built on those defaults but is NOT the fallback itself: it adds example wiring - two token sources, a label, a custom toggle chip, and the four subscription providers - with the sources, label, and chip switched on and the providers listed but switched off until you enable them. Paste it and the bar scans those two example stores; leave the file as the template wrote it and nothing is read. The template the bar writes on a first run ships a softer look on purpose - a taller bar, the `Segoe Print` font, and a pastel tint - and it leaves the token scan and the subscription board switched off, so an untouched install reads nothing; deleting a key from it brings the fallback listed below back.

### `bar` - the strip itself

| Key | Default | What it does |
|---|---|---|
| `height` | `24` | Bar height in CSS px. |
| `width` | `0` | Bar width in CSS px when `follow` is `false` (`0` = auto-fit chips or `align: 2` full screen). |
| `x` / `y` | centered / `gap` | Fixed bar position in CSS px when `follow` is `false`. |
| `follow` | `true` | Follow a target window (`terminal.className` / `terminal.title`). Set `false` for a fixed bar at `x`, `y`, `width`, `height`. |
| `gap` | `8` | Vertical offset between the terminal's top edge and the bar above it. |
| `fontSize` | `12` | Chip text size. |
| `fontFamily` | `"Cascadia Mono"` | Chip font. Takes a CSS font stack (`"'Segoe Print', cursive"` works); empty falls back to Segoe UI. |
| `backgroundTint` | `"#FBF2E2"` | The cream tint you see through the acrylic. |
| `backgroundAlpha` | `110` | How solid the tint is (0-255). |
| `backdrop` | `"acrylic"` | `"acrylic"` for the translucent tint (no DWM blur is applied), `"solid"` for a flat opaque bar. |
| `radius` | `8` | Corner radius, 0-26. |

### `theme` - colors and icons

| Key | Default | What it does |
|---|---|---|
| `fg` | `"#080808"` | Primary text. |
| `fgDim` | `"#5a5245"` | Secondary text (subtitles, captions). |
| `pink` | `"#E8C7D0"` | Light pink (hover fills, accents). |
| `pinkDeep` | `"#D493AA"` | The signature pink: pie rings, check marks, highlights. |
| `pinkBg` | `"#FEF7F9"` | Dashboard page background. |
| `warn` | `"#A00000"` | Warning color (thresholds, near-cap). |
| `good` | `"#006400"` | Success color (OK pills, charging battery). |
| `yellow` | `"#B8A96A"` | Stale/neutral marker. |
| `divider` | `"#D9CCB2"` | Hairlines and dashed separators. |
| `iconColor` | `""` | Color of every built-in icon; empty follows `pinkDeep`. |
| `iconOpacity` | `90` | Icon opacity 0-100 (90 matches the Electron bar). |
| `heatmap` | 5 shades | The daily-heatmap ramp, light to dark. |
| `icons` | `[]` | Your own SVG icons, see below. |

**Own icons** - each entry in `theme.icons` defines a named icon in the same 24-unit viewBox the built-ins use, stroked with width `w`. Reference it from `modules.custom[].icon` by name; names match on their first 23 characters (the stored limit), and defining a name twice replaces it, so this is hot-reload friendly:

```json
"icons": [ { "name": "moon", "d": "M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8z", "w": 2.2 } ]
```

### `modules` - the chips

Every module takes `enabled` (default `true` unless noted). The three leftmost toggles and the metric chips:

| Key | Default | What it does |
|---|---|---|
| `modules.gpu` | on | GPU usage chip (Windows Performance Counters). |
| `modules.cpu` | on | CPU usage chip. |
| `modules.cputemp` | on | CPU temperature chip (HWiNFO shared memory; `–` without it). |
| `modules.ram` | on | Memory usage chip. |
| `modules.volume` | on | System volume chip (Core Audio). |
| `modules.battery` | on | Battery chip. Green while charging, red only when low **and** on battery. |
| `modules.clock` | on | Local time; `format` below. |
| `modules.cpu.warnAt` | `85` | CPU % that turns the value red. |
| `modules.cputemp.warnAt` | `85` | Temperature (deg C) that turns red. |
| `modules.ram.warnAt` | `90` | Memory % that turns red. |
| `modules.clock.format` | `"{MMM} {dd} ({Wkk}) {HH}:{mm}"` | Clock format; `{Wkk}` is the weekday (`Mon`..`Sun`). |
| `modules.shortcut` | off | The bolt chip: `label` (chip text) and `command` (anything your shell can launch). |
| `modules.pet` | off | The bow chip: `label` (optional prefix), `exePath` (companion exe). Launches/stops it, state read from the live process. |
| `modules.custom` | `[]` | Your own chips, see below. |

**Custom chips** - each entry renders one more chip, right of the built-ins:

```json
{ "enabled": true, "icon": "moon", "label": "Focus", "color": "",
  "title": "Toggle the focus script", "toggle": true,
  "command": "C:\\tools\\focus.bat" }
```

- `icon`: a built-in name, a `theme.icons` name, a nerd-font glyph, or an emoji.
- `label`: chip text; empty = icon only. `color`: chip color; empty = theme default. `title`: hover tooltip.
- `command`: what a click runs. `toggle: true` holds an on/off state per run and appends ` on` / ` off` to the command.

**Command-output chips** - set `intervalMs` and the command is polled on a timer instead of on click, and its stdout becomes the chip text. This is the escape hatch for any metric the bar has no reader for:

```json
{ "enabled": true, "icon": "gpu", "label": "",
  "command": "nvidia-smi --query-gpu=temperature.gpu --format=csv,noheader",
  "intervalMs": 5000, "format": "$v C", "warnAbove": 80 }
```

- `intervalMs`: poll period (minimum 1000). The command runs through `cmd.exe /c`, so pipes and redirects work.
- `format`: wraps the value; `$v` is the trimmed stdout. Without `$v` the format is shown verbatim.
- `warnAbove` / `warnBelow`: colour the value red outside that band. Either alone is fine; omit both to disable. The band reads the command's raw output, and the colour starts on the first poll that produces output - a chip with no value yet never looks hot.

The poll runs on its own thread, so a command that takes a second never hitches the bar; a command gets five seconds and is then killed, and only its first line of output is used. A failed command keeps the last good text rather than blanking the chip; before the first poll that produces output the chip reads as an em dash.

### `tokens` - the usage dashboard

| Key | Default | What it does |
|---|---|---|
| `enabled` | `true` | Master switch: off = zero scans, no chip, empty dashboard. |
| `rescanMinutes` | `1` | Minutes between session-store scans (clamped 1-60). |
| `cachePath` | `""` | Usage-history seed file; empty = `~/.wizbar/token-cache.json`. |
| `appFilter` | `[]` | Harness allowlist: only these app ids are counted (empty = all). |
| `labels` | `{}` | Display names, e.g. `{ "pi": "pi-wsl" }`; aggregation keys stay raw. |
| `sources` | `[]` | Every session store the live scan reads - a user-declared array, see below. |
| `estimateMissingUsage` | `true` | Estimate turns whose route reports no usage at all. On by default - see "When a route reports no usage at all" below. |

**`tokens.sources[]`** - the list of session stores, so tracking a new harness is a config line and nothing else. Up to 8 sources; extras are ignored with no error, so keep the list short enough to count.

```json
"sources": [
  { "app": "pi",  "path": "~/.pi/agent/sessions",  "enabled": true, "recursive": true },
  { "app": "zai", "path": "~/.zai/agent/sessions", "enabled": true }
]
```

- `app`: the aggregation key (and the `labels` lookup key), up to 19 characters - longer names are truncated at that, because every consumer of the key (the dashboard rows, the `appFilter`, the `labels` table) stores exactly that much. Omitted = the nearest dot-directory in the expanded path with its dot stripped, so `~/.pi/agent/sessions` becomes `pi` and `~/.claude/projects` becomes `claude`; a path with no dot-directory anywhere falls back to the store folder's own name.
- `path`: the store. `~` is profile-relative; a UNC path works too.
- `enabled`: per-source switch, honoured only when `tokens.enabled` is on. Defaults to **on** - adding an entry is the act of turning it on; the shipped template leaves its two examples off.
- `recursive`: descend into per-project subdirectories. Defaults to **on** - a flat store has no subdirectories to descend into, a nested one needs it, so the default is right for both.
- `fileName`: in a directory walk, read only the files with this base name (case-insensitive), however deep `recursive` goes. Antigravity's brain keeps every transcript four times - `<brain>/*/.system_generated/logs/transcript.jsonl`, `transcript_full.jsonl`, and the same rows again under `chunks/transcript/` and `chunks/transcript_full/` - so a recursive source over `~/.gemini/antigravity/brain` counted every response four times until it said `"fileName": "transcript.jsonl"`. Empty or absent = every `.jsonl` the walk meets. A source whose `path` is a single file always reads exactly that file, whatever else sits beside it.
- `fields`: rename the usage keys for a harness that spells them differently, e.g. `{ "input": "prompt_tokens", "output": "completion_tokens" }`. The six keys are `input`, `output`, `cacheRead`, `cacheWrite`, `timestamp`, `model`; all default to the pi/zai spelling.
- `timestampFormat`: `"epoch"` (default) reads a numeric millisecond timestamp; `"iso"` decodes an ISO-8601 string (`2026-10-14T23:05:06.62443192+08:00`, `Z` accepted) into epoch milliseconds, applying the offset so the record lands on the right day.
- `providers` / `exclude`: comma-separated (or array) provider names, matched whole against the line's provider field, case-insensitively - never as a substring, because route names nest (`mimo` inside `mimo-desktop`; `Mimo` still routes to `mimo`). `providers` is an include list (empty = every provider), `exclude` a skip list (empty = none).
- `record`: a record-type needle for stores that log several record shapes in one file. The line must carry the value as its JSON `type` field to count - `"record": "token_usage_record"` counts only lines whose `"type"` value is `"token_usage_record"`, so a mention of that word in any other field's data does not count. This exists for codex rollouts, whose `event_msg/token_count` summaries carry CUMULATIVE session totals (counting them re-counts the whole session on every turn) while the `token_usage_record` rows carry the per-response usage. Empty = every line that matches the fields counts.
- `modelSetting`: for a store whose usage rows carry NO model of their own and name the model only in a setting-change notice on another row - Antigravity's brain transcripts (`~/.gemini/antigravity/brain/*/.system_generated/logs/transcript.jsonl`), where every `PLANNER_RESPONSE` row has its usage and the selection reaches the file as `The user changed setting `Model Selection` from None to Gemini 4 Hydrogen (Medium).` inside the next `USER_INPUT` row. The model in effect for a row is the newest notice ABOVE it in the same file, the effort qualifier (`(Low)`, `(Medium)`, `(XHigh)`, ...) is dropped so one model stays one row whatever effort it ran at, and the row's own `model` field still wins when it has one. The value is the setting's name; it defaults to `Model Selection` (a store without such a notice simply never matches), and `""` switches the lookup off. Without it those rows landed on no model at all and the board credited their tokens elsewhere.

Stores must contain newline-terminated `.jsonl` records with usage numbers. `fields` maps key names, not JSON paths; SQLite stores are not live readers. Set `tokens.enabled: true` as well as enabling your source. The declared `app` appears in the dashboard automatically; `tokens.labels` can rename its display row.

**Two ledgers, one request.** When two stores both hold the same request - a gateway that logs every call it serves, plus the session file of the client that made it - counting both double-counts it. Give the store that owns the traffic a `providers` list, and the other an `exclude` list naming the same providers. The gateway's own numbers then win and the client's copy of those requests is skipped, with no dedup table and no id matching. A worked example, with Magpie as the gateway and pi as the client:

```json
"sources": [
  { "app": "pi", "path": "~/.pi/agent/sessions", "enabled": true, "recursive": true,
    "exclude": ["magpie-qoder", "magpie-cline", "magpie-workbuddy",
                "magpie-workbuddy-cn", "magpie-agy", "magpie-opencode",
                "magpie-zcode", "magpie-kilo"] },
  { "app": "magpie", "path": "~/.config/magpie-runtime/magpie", "enabled": true,
    "recursive": false, "timestampFormat": "iso", "ledger": true,
    "totalFields": "input,output",
    "fields": { "input": "in", "output": "out", "cacheRead": "cache_read", "cacheWrite": "cache_write", "timestamp": "t" },
    "providers": ["qoder", "cline", "workbuddy-ai", "workbuddy", "opencode-zen",
                  "antigravity", "kilo", "zcode"] }
]
```

Why those two halves: a Magpie record carries no session file of its own, so a subagent run - which the harness never writes to disk - is invisible without it. On the pi side, every request that DID reach a session file is one Magpie also logged, and the two ledgers report identical numbers for it; the `exclude` list is what stops that overlap being counted twice. The two lists must name the SAME set of providers: check the `exclude` list against the routes your own session files actually carry, or a route missing from it is counted twice. `tokens.estimateMissingUsage` is a session-file idea and should stay off for a gateway source, which reports exact usage for every request including the aborted ones - or flag that source `"ledger": true`, which disables the estimator for it outright. Note `path` names the DIRECTORY holding the store (Magpie's is `~/.config/magpie-runtime/magpie`, and its ledger file `usage.jsonl` is picked up by the extension filter), and the gateway's `fields` must map `timestamp` to its own key - Magpie calls it `t` - because a `timestampFormat: "iso"` value is decoded from the mapped key.

The first scan after each start rebuilds history from the seed and session logs, so a large store can take time to populate. Later scans read only appends. Sources enabled later recover the eligible live history too. With a legacy seed, only files newer than the seed file and records beyond its latest timestamp contribute to that live half (for a `ledger` source, zero-usage rows below the boundary also count as calls; see below). A legacy seed file is optional; a fresh install reconstructs its totals without one.

Usage semantics per store are in the Token accounting section below.

**`tokens.estimateMissingUsage`** and its `tokens.estimate` overrides are described in their own section further down.

A config from before the array form (`"sources": { "pi": { "sessionsDir": ... } }`) is still read: each key becomes the app and its `sessionsDir` the store, and one log line says the legacy form was converted. Migrate to the array form at your convenience - entries without a `sessionsDir` (the old sqlite-backed stores) are skipped, as they always were.

### `subs` - the subscription board

| Key | Default | What it does |
|---|---|---|
| `enabled` | `false` | Master switch for the board and the gauge chip. |
| `intervalMinutes` | `2` | Minutes between quota polls (clamped 1-1440). |
| `fetchTimeoutMs` | `20000` | Per-provider deadline: WinHTTP's connect and receive timeouts (resolve and send stay 5s). Clamped 1000-120000. |
| `rotateSec` | `60` | Seconds each plan stays on the rotating gauge chip (5-3600). |
| `width` / `height` | `880` / `580` | Board window size in CSS px. |
| `providers` | `[]` | Up to 6 entries. Each enabled provider gets a panel; if they cannot all fit the board height, the ones that fit are drawn and the rest are skipped (logged under `general.debug`). |

Each provider entry:

```json
{ "type": "antigravity", "enabled": true, "label": "Antigravity",
  "authPath": "", "clientId": "", "clientSecret": "" }
```

**Where each provider looks for a login.** Chocobar never asks you to log in itself.
It reads the login file that another tool already saved, so you point each entry at
that tool's file. The path is yours to choose; the file's **shape** is not - each
reader expects a specific layout, listed below.

| `type` | Config keys | The file it reads | What that file must contain |
|---|---|---|---|
| `chatgpt` | `authPath` | a Codex CLI login, by default `~/.codex/auth.json` | `{ "auth_mode": "chatgpt", "tokens": { "access_token": "..." } }` |
| `zai` | `configPath`, `provider` | a Z.ai CLI config, by default `~/.zcode/v2/config.json` | `{ "provider": { "<provider>": { "enabled": true, "options": { "apiKey": "..." } } } }`; `provider` selects the key (default `builtin:zai-coding-plan`) |
| `antigravity` | `authPath`, or `vscdbPath` | **no default** - whichever file your tool writes it to | `{ "antigravity": { "access": "...", "refresh": "...", "expires": <epoch ms>, "projectId": "..." } }` |
| `generic` | `url`, `auth`, `windows` | any REST endpoint, declared here | see below |

- `authPath` / `configPath`: `~` expands to `%USERPROFILE%`, and an absolute or UNC
  path works too. `antigravity` has **no built-in default** on purpose: which file
  holds an Antigravity login depends on the tool you signed in with, and a wrong
  guess would not just read a stranger's file - a refreshed token is written back to
  it. Point it at your own file, or leave it empty and use `vscdbPath`.
- `enabled`: per-provider switch, honoured only when the `subs` master above is on. Defaults to **on** - declaring a provider is the act of turning it on; the first-run template ships its four examples off.
- `type`: `chatgpt` (reads `authPath`, a Codex CLI login), `zai` (reads `configPath` + `provider`), `antigravity` (reads `authPath`, a Google Cloud Code login), `generic` (a REST quota endpoint declared entirely in config, below).
- `plan`: pins the head band's plan name. The z.ai quota endpoint answers with only a tier level (`lite`), while the same subscription reads `GLM Coding Lite` in the ZCode desktop app; `"plan": "GLM Coding Lite"` names it the way the app does. Empty = the fetched name (`chatgpt` reports a real `plan_type`, so it needs no override).
- `vscdbPath`: Antigravity only - an IDE `state.vscdb` needle-scanned for an access token when `authPath` has none. This one needs no login file from a CLI, so it is the simplest option if you sign in through the Antigravity IDE.
- `clientId` / `clientSecret`: the Antigravity token refresh needs them (the Google desktop-client pair); there is no other quota source to fall back to, so a token that needs refreshing without them leaves the panel with no data. They are personal - keep them in your own config file, never in the repo.
- One `antigravity` entry renders ONE panel with two rows, Gemini and Claude/GPT, straight from `fetchAvailableModels` on both Google endpoints: production is authoritative per family, so the daily endpoint only fills a family production does not report and the 5h pool survives. Each row is labeled with the pool it holds (`5h` or `day`); no IDE or language server is required.

**If your tool is not one of these**, you do not need a new Chocobar feature: the
`generic` type below can describe any JSON quota endpoint in config. And if your
tool stores a plain token you would rather not keep on disk at all, `auth` accepts
`env` (an environment variable) or `literal` (the value inline in `config.json`).

**`type: "generic"`** - any REST quota endpoint, declared entirely in config. This is what makes a new subscription plan a config edit rather than a code change:

```json
{ "type": "generic", "enabled": true, "label": "MyPlan",
  "url": "https://api.example.com/v1/quota", "method": "GET",
  "auth": { "header": "Authorization", "prefix": "Bearer ",
            "path": "~/.example/auth.json", "key": "access_token" },
  "headers": { "Accept": "application/json" },
  "windows": [
    { "label": "5h", "used": "$.data.five_hour.used",
      "total": "$.data.five_hour.limit", "reset": "$.data.five_hour.resets_at" },
    { "label": "week", "remaining": "$.data.weekly.remaining",
      "total": "$.data.weekly.limit" }
  ] }
```

- `url` / `method` / `body`: the request. `method` is `GET` unless it says `POST`; `body` is the raw POST body.
- `auth`: one object, or an array of them (up to 3 per provider). Each entry renders `header: prefix <value>`, where the value comes from `path` + `key` (read from a JSON file at fetch time), `env` (an environment variable), or `literal` (the config itself). Nothing is persisted. A `key` that starts with `$` is a JSON path, so a secret nested inside the file is reachable (`"auth": { "path": "~/x/auth.json", "key": "$.auth.token" }`); any other `key` is one flat top-level key.
- `headers`: static `Name: value` lines, sent after the resolved auth.
- `windows[]`: a `label` plus the JSON paths carrying the numbers, up to 6 per provider. Paths are `$.a.b[0].c`. A window needs any two of `used` / `remaining` / `total`; the third is derived. `reset` is an ISO-8601 timestamp.
- `require`: a path that must be present, for endpoints that answer `200` with an error body.
- `insecure`: authorize plain `http` (the scheme decides TLS; without this flag an `http://` URL is refused). Documented risk: it sends the token in the clear.

**Layout across providers**: zero providers shows the `No providers enabled.` empty state; each enabled provider gets one full-width panel with its quota windows side by side inside. Up to five fit comfortably; with six (the maximum) the panels compress and any that still overflow the board height are skipped, with a `general.debug` log line naming how many of the declared panels fit. A failed poll keeps that provider's last good windows marked stale on the board. The gauge chip rotates through your enabled plans, one entry per `rotateSec`, showing each plan's weekly window (or its lowest window when the plan reports no weekly one); it reads `stale` only when every plan that has a number failed its last poll - one timeout no longer blanks a chip that still has fresh data.

### `dashboard`, `terminal`, `general`

| Key | Default | What it does |
|---|---|---|
| `dashboard.width` / `dashboard.height` | `900` / `520` | Token dashboard window size. |
| `terminal.className` | `""` | Window class(es) to follow (comma-separated, case-insensitive). Empty = probe supported terminals by class. |
| `terminal.title` | `""` | Optional title substring a followed window must contain (case-insensitive). Empty = any window of a matched class qualifies. |
| `general.showTray` | `true` | Show the tray icon. |
| `general.autoStart` | `true` | **First-run only** default for the `Start with Windows` menu item (writes the HKCU Run value). After the first run the menu is the control. If you later move the exe, the bar repoints the Run value to the path you are actually running - so "start with Windows" follows the file. |
| `general.debug` | `false` | Verbose `[wizbar]` logging to `~/.wizbar/native.log`; on Linux the subs board's panels-fit line prints to stderr. |
| `general.checkUpdates` | `false` | **Reports only** (never downloads or installs). On startup, one request to the GitHub releases API compares the running version with the latest release; when you are behind, one `[wizbar]` log line and the tray tooltip say so. Leave it off and the bar makes no network request of its own. |

### Keys the native build ignores

The bar grew out of an Electron app, and a few old keys still appear in configs from that era. The native parser does not read them: `bar.position`, `bar.insetX`, `bar.segmentSpacing`, `bar.roundCorners`, `modules.bluetooth`, `tokens.showOnBar`, `tokens.dashboard`, `tokens.heatmapWeeks`, `tokens.sources.zcode` / `tokens.sources.opencode` (those two stores come from the `cachePath` seed, as the retired app last wrote them; the legacy `sources` object itself is converted, but these two keys carry no `sessionsDir`, so nothing scans them), `theme.surfaces`, `terminal.reattachToExisting`. Deleting them is safe; adding them back does nothing.

### A complete starting point

```json
{
  "bar": { "height": 24, "gap": 8, "fontSize": 12, "fontFamily": "Cascadia Mono",
           "backgroundTint": "#FBF2E2", "backgroundAlpha": 110,
           "backdrop": "acrylic", "radius": 8 },
  "theme": { "fg": "#080808", "fgDim": "#5a5245", "pink": "#E8C7D0",
             "pinkDeep": "#D493AA", "warn": "#A00000", "good": "#006400",
             "divider": "#D9CCB2", "iconColor": "", "iconOpacity": 90,
             "heatmap": ["#F1ECD8", "#F6D8E0", "#EFB7C7", "#E28FB0", "#C95E8F"] },
  "dashboard": { "width": 900, "height": 520 },
  "modules": {
    "gpu": { "enabled": true },
    "cpu":  { "enabled": true, "warnAt": 85 },
    "cputemp": { "enabled": true, "warnAt": 85 },
    "ram":  { "enabled": true, "warnAt": 90 },
    "volume": { "enabled": true },
    "battery": { "enabled": true },
    "clock": { "enabled": true, "format": "{MMM} {dd} ({Wkk}) {HH}:{mm}" },
    "shortcut": { "enabled": false, "label": "", "command": "" },
    "pet": { "enabled": false, "label": "", "exePath": "" },
    "custom": [ { "enabled": true, "icon": "moon", "label": "Focus",
                  "command": "C:\\tools\\focus.bat", "toggle": true } ]
  },
  "tokens": { "enabled": true, "appFilter": [], "cachePath": "",
              "estimateMissingUsage": true,
              "labels": { "pi": "pi-wsl" },
              "sources": [ { "app": "zai", "path": "~/.zai/agent/sessions", "enabled": true },
                           { "app": "pi",  "path": "~/.pi/agent/sessions", "enabled": true,
                             "recursive": true } ] },
  "subs": { "enabled": false, "intervalMinutes": 2, "fetchTimeoutMs": 20000,
            "rotateSec": 60, "width": 880, "height": 580,
            "providers": [
              { "type": "chatgpt", "enabled": false, "label": "ChatGPT",
                "authPath": "~/.codex/auth.json" },
              { "type": "zai", "enabled": false, "label": "Z.ai",
                "configPath": "~/.zcode/v2/config.json",
                "provider": "builtin:zai-coding-plan" },
              { "type": "antigravity", "enabled": false, "label": "Antigravity",
                "authPath": "",
                "clientId": "", "clientSecret": "" },
              { "type": "generic", "enabled": false, "label": "MyPlan",
                "url": "https://api.example.com/v1/quota", "method": "GET",
                "auth": { "header": "Authorization", "prefix": "Bearer ",
                          "path": "~/.example/auth.json", "key": "access_token" },
                "headers": { "Accept": "application/json" },
                "windows": [
                  { "label": "5h", "used": "$.data.five_hour.used",
                    "total": "$.data.five_hour.limit",
                    "reset": "$.data.five_hour.resets_at" },
                  { "label": "week", "remaining": "$.data.weekly.remaining",
                    "total": "$.data.weekly.limit" }
                ] }
            ] },
  "terminal": { "className": "", "title": "" },
  "general": { "showTray": true, "autoStart": true, "debug": false, "checkUpdates": false }
}
```

## Linux

A floating Linux bar (cpu, gpu, ram, temperature, volume, battery, clock, the
token count, the subscription gauge and the pet chip) lives in `linux/` and is
built with `bash linux/build.sh`. It shares the same core - the config parser,
the session scanner and the aggregation are the same code - and with
`bar.align: 1` it rides just above the active terminal. See `linux/README.md`
for the build, the measured cost, and what is per-OS.

**The released asset is the bar to run.** Releases attach `chocobar-linux` next
to `chocobar.exe`, built from the tag by the same workflow that builds the
Windows exe.

**From the release** - the attached `chocobar-linux`:

```sh
gh release download <tag> --pattern chocobar-linux
# The asset is built on the `ubuntu-latest` runner (Ubuntu 24.04, glibc 2.39)
# and linked dynamically, so it needs glibc 2.39 or newer: Ubuntu 24.04, Debian
# 13 and up. An older distro fails at load with "GLIBC_2.39 not found" - use the
# source build below there instead.
# The runtime libraries the asset is linked against; most desktops already have
# them, and a distro without them fails at load with "error while loading shared
# libraries" naming the missing one
sudo apt install libx11-6 libxrender1 libxfixes3 libxcursor1 libcairo2 \
                 libdbus-1-3 libfontconfig1 libcurl4t64 libxinerama1
mkdir -p ~/.local/bin
install -m 0755 chocobar-linux ~/.local/bin/chocobar-linux
# the GPU chip needs the perf counters capability, and only that capability:
sudo setcap cap_perfmon+ep ~/.local/bin/chocobar-linux
# the menu's "Start on login" item toggles this unit, so install it too
# (from a checkout of this repo - the release ships the binary only):
cp linux/chocobar.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now chocobar.service
```

**From source** - works today, and the way to run the bar on a distro older
than the asset's glibc floor:

```sh
sudo apt install libx11-dev libxrender-dev libxfixes-dev libxcursor-dev \
                 libcairo2-dev libdbus-1-dev libfontconfig1-dev libcurl4-openssl-dev \
                 libxinerama-dev
bash linux/build.sh
mkdir -p ~/.local/bin
install -m 0755 linux/build/chocobar-linux ~/.local/bin/chocobar-linux
# the GPU chip needs the perf counters capability, and only that capability:
sudo setcap cap_perfmon+ep ~/.local/bin/chocobar-linux
# the menu's "Start on login" item toggles this unit, so install it too:
cp linux/chocobar.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now chocobar.service
```

A build made by hand is fine for development, but the bar the user runs should
be the released one: that is the only way to know which code is running.

## Token accounting

Every total in the bar and dashboard follows the common usage-dashboard convention (ccusage & co):

```
total = input + output + cache read + cache write
```

The total counts every token the provider processed. The `input` and `output` columns are the raw, cache-EXCLUSIVE counts, and the `cache R` / `cache W` columns break the rest of the total down - together they sum to the total, with nothing hidden and nothing doubled. Reasoning tokens, where a store reports them separately, are stored as a breakdown only and never added (providers include them in their own totals).

This is the general convention - the providers themselves total it this way, verified on real stores:

- pi/zai transcripts: the provider's own `usage.totalTokens` equals `input + output + cacheRead + cacheWrite` exactly on every record checked.
- opencode: the store's own `tokens.total` equals `input + output + cache.read + cache.write` on sampled rows (outliers differ by exactly their `reasoning` - opencode adds reasoning to its total, we keep it as a breakdown).
- zcode DB: `computed_total_tokens` equals `input_tokens + output_tokens + reasoning_tokens`, and `input_tokens` already contains the cache columns - i.e. the DB's own total includes cache too.
- ccusage, the reference usage dashboard for Claude-shaped APIs, defines its Total column the same way (input + output + cache creation + cache read).

Per source, the raw numbers come from the provider's own usage records:

| Source | Record read | Provider-reported semantics | Stored input (raw) |
|---|---|---|---|
| `zcode` (+ legacy `zai` DB turns) | `turn_usage` row in the zcode SQLite DB | `computed_total_tokens == input_tokens + output_tokens + reasoning_tokens`, so `input_tokens` already INCLUDES the cache columns | `input_tokens - cacheWrite - cacheRead` |
| `zai` / `pi` sessions | assistant `message.usage` in the session JSONL | `usage.totalTokens == input + output + cacheRead + cacheWrite`, so `input` EXCLUDES cache | `usage.input` as stored |
| `opencode` | assistant message `tokens` in the SQLite `message.data` JSON (or the legacy `msg_*.json` tree) | `input + output + cache.read + cache.write` (input excludes cache) | `tokens.input` as stored |
| `mimo` | assistant message `tokens` from the local desktop API | `input + output + cache.read + cache.write` (input excludes cache) | `tokens.input` as stored |
| `subscription` | your plan-usage JSON (`used` / `total` per plan) | n/a (credits, not tokens) | never mixed into token totals |

Every row is a per-store semantics note, not something you declare: the shipped bar scans only the JSONL session stores in `tokens.sources[]`, and `zcode` / `opencode` / `mimo` / `subscription` have no native reader.

Exact read sites, for reference: the shipped bar reads whatever `tokens.sources[]` declares in `native/src/p_tokens.c` (the needle scan and the per-file byte cursor; the `aggRecord` aggregation itself is `native/src/p_agg.c`'s, the part the macOS build shares), and every displayed total follows `rowTotal = input + output + cacheRead + cacheWrite`.

#### Per-source totals: `tokens.sources[].totalFields`

The convention above is the DEFAULT, applied per source: `totalFields` absent means all four fields feed the total. A store whose tool does NOT count the cache columns in its own headline number can name the subset - a comma-separated, case-insensitive list of `input`, `output`, `cacheRead`, `cacheWrite` - and the dashboard's cards, heatmap and app/model totals then read exactly what that tool prints, while the table columns keep the full four-field breakdown:

```json
{ "app": "magpie", "path": "~/.config/magpie/usage.jsonl", "ledger": true, "totalFields": "input,output" }
```

Magpie's `usage` prints `in + out` as "tokens" and lists the cache columns beside it, so without the mask the dashboard read ~13x the tool's number on a cache-heavy day. The mask rides with the record everywhere: the live scan and the seed cache both apply the source's mask (matched by app label), estimated turns are masked too, and the columns above are never affected.

`tokens.sources[].ledger` (default `false`) declares a source that is a LEDGER of requests - one parsed row is one call - rather than a session transcript. A row that parses but carries **no usage at all is still a call** (the request happened and billed nothing), including across a legacy seed boundary (the legacy cache never recorded aborted requests, and zero usage cannot double-count tokens), so CALLS reads the ledger's own row count - the only number you can check with `wc -l` - and the estimator never runs on it: it works from the transcript around a turn, and a ledger row has none, so a zero-usage row used to vanish from CALLS while the row count said otherwise (measured on Magpie's ledger: 3,507 rows). The flag is per source on purpose, NOT inferred from the path's shape: the same store spelled as a directory and spelled as a single file are the same kind of store, and the session stores that need the estimator keep it - there a zero row is a turn that may never have reached the API, and estimating it from the transcript is the point. Every bar start re-reads every source once anyway (the first scan rebuilds the in-memory aggregates from scratch), so a change to this flag takes effect at the next start without double counting.

### When a route reports no usage at all

A route that is a real API answers with a usage block, so the numbers above are exact. A route that is a **local app or CLI driven through a bridge** - CodeBuddy reached through the workbuddy daemon, the MiMo desktop, the `agy` CLI - has no API to answer, so its turns arrive with an all-zero usage object. With `estimateMissingUsage: false`, those turns are dropped, exactly as if they never happened. That is the honest number, and it is why a bridged route otherwise shows nothing. With `true` (the default), the bar estimates those turns from the prompt and output text instead.

`tokens.estimateMissingUsage: true` estimates those turns from the transcript they were sent in. It is **on by default**, and you can override the constants under `tokens.estimate`. The table below is what the estimate tracks. It cannot say "this many tokens really happened" - only the wire knows that, and for these routes the wire is silent - so turn it off with `estimateMissingUsage: false` if you prefer a hole you know about to a guess you do not.

```json
"tokens": {
  "estimateMissingUsage": true,
  "estimate": { "inputFactor": 1.10, "saturateTokens": 160000, "outputFactor": 1.04 }
}
```

**How a turn is chosen.** Per session file, per route: a turn is estimated only when its own route has not reported a real number earlier in that file, as the file is read - including bytes already consumed by earlier scans, which the per-file cursor persists, so a turn appended later is judged against routes that reported before it. One session routinely mixes a reporting route with a bridged one - on the store this was measured against, 824 of 1,028 CodeBuddy turns sit in such files, where a whole-file rule would discard every one of them as an abort. No route name is compiled in; the decision comes from what reported in that file, so a new harness needs no code change and a route that starts reporting is picked up the same day.

**How the numbers are derived.**

- The prompt is the whole transcript so far - every message, not only the usage-bearing ones - at about four characters per token, scaled by `inputFactor`.
- It then **saturates** at `saturateTokens` and stops growing, however long the transcript gets. This is the important part: a long session's raw character count runs to tens of millions of tokens, so without the cap a single turn estimates at more than any model accepts.
- The completion side is just the turn's own reply text, scaled by `outputFactor`.
- The estimated prompt is stored as `input` with both cache columns zero, so `rowTotal` still equals the tokens that turn really cost.

**Accuracy** - measured on 20,777 turns that did report usage, over their own transcripts:

| transcript size | median estimated / reported |
|---|---|
| under 200k | 1.02 |
| 200k-400k | 0.96 |
| 400k-1M | 0.91 |
| over 1M | 1.00 |

The aggregate error is under half a percent. A **single** turn is not trustworthy: compaction is a step, so a turn is either close or several times off and nothing in the record says which. Use the result for per-model and per-app totals - which is everything the dashboard shows - and not for a per-session or per-day figure.

The constants are machine-specific, because they absorb how one harness's transcripts grow and compact. If your store disagrees, override them under `tokens.estimate`; the built-ins are 1.10, 160000 and 1.04.

**What it cannot reach.** opencode, the mimo history cache and the subscription board keep no recoverable transcript text, so no pi-side estimator can fill those in; they stay at zero and their totals stay whatever the store reported. pi and zcode self-correct from their own reported turns, so they do not need this at all.

## Use the bar and dashboard

- Click the diamond (tokens) chip for the dashboard, the gauge (subscription) chip for the plan board.
- Right-click the bar or tray icon for dashboards, reload, config, and quit actions; the menu closes on an outside click or Esc.
- The clock format supports `{Wkk}` (weekday, `Mon`..`Sun`), for example `{MMM} {dd} ({Wkk}) {HH}:{mm}` renders `Sep 17 (Thu) 23:33` in local time.
- The bar follows the terminal you are in: the foreground window wins when it is a supported terminal, otherwise the probe walks the documented class list in order and returns the first window that also passes the `terminal.title` filter. Following is sticky - the bar keeps one terminal until it closes, then re-probes (foreground terminal first). Chocobar runs as a single instance, so launching it a second time does nothing; use the tray menu or a chip click instead.
- If there is no room above a terminal, the bar hides until room returns instead of relocating unexpectedly.
- Launch with a specific config file: `chocobar --config <path>` (or the `WIZBAR_CONFIG` environment variable). The file gets the annotated template on first use, so personal wiring stays in personal files while a fresh install just works.

## Defaults and privacy

The shipped defaults read nothing: every usage source and board provider is switched off, so an untouched install performs no scan and no request even though the template names example store paths. The tokens and subscription chips are not on the bar at all until you switch those masters on; with nothing wired behind them they then show an em dash instead of a number. Chocobar has no telemetry. The opt-in `general.checkUpdates` probe (off by default) is the only request the bar makes on its own; a subscription plan you switch on asks that plan's own API with the login that plan already saved here, and a custom chip or shortcut command you set up yourself reaches the network on its own.

Internal compatibility paths and filenames still use `wizbar`, including `~/.wizbar`. The application and all user-visible strings use Chocobar (the two tray menu items, `Reload chocobar` and `Quit chocobar`, keep the lowercase spelling).

## Tests

`npm test` runs two halves. The first, `scripts/portable_regression.js`, is
headless and needs no GUI. The second, `linux/tests/behaviour.sh`, drives the
real Linux bar: it starts a PRIVATE Xvfb display and a private D-Bus, drives a
private pointer with XTEST and waits out the bar's 30 s staleness window, so it
needs Xvfb, xdotool, xwininfo, xprop, xdpyinfo, gdbus, dbus-send, dbus-daemon,
gcc, the `libxtst-dev` headers it compiles its pointer driver against, and
`python3-dbus` plus `python3-gi` for the KWin stub, and it takes a few minutes;
where one of those is missing it skips cleanly on a developer machine and fails
in CI. Nothing it does touches the user's session: the display, the bus, the
HOME and the pointer it drives are all throwaway.

`linux/tests/smoke.sh` is the quick product smoke on its own, outside the
`npm test` gate: the built bar on a private display, bus and HOME, waited for
its window and for one scan of a seeded store, then stopped by the PID it
captured. Under a second. `linux/tests/selfheal_check.c` is the kwinrc self-heal's own driver
(seventeen file shapes, each compared byte for byte); the behaviour suite runs
it in its last section.

```bash
npm test
```

The suite decodes the first-run config template the bar writes (`g_template` in `native/src/p_ui.c`), parses it as JSONC and asserts it ships neutral: every usage source off, no SQLite paths, pet and subscription board off, no personal identifiers, an empty `authPath` on the `antigravity` provider (so the reader never falls back to a vendor store), and the blind-turn estimator on by default with no override block.

It then guards the estimator itself in `native/src/p_tokens.c` and its parser in `native/src/chocobar.c`: that a blind turn is decided by its own route rather than a compiled-in provider list, that the per-file transcript total and the set of reporting routes persist in the cursor file, that the prompt is capped, that only an all-zero usage block is ever estimated, and that the flag and its three constants default the way the docs say.

CI also runs `scripts/token_regression.py` on Windows against a console harness compiled from the production scanner. Its isolated profiles test first scans, separate-process restarts, appends, seed rereads with unchanged and changed timestamps, master off/on, sources enabled by config reload after a disabled startup, app/model/request totals and per-app attribution, cursor serialization (including the estimator's per-file route list), the estimator's per-route rule - nested route names matched as exact elements, and enabling the estimator mid-run repairing its cursor state without re-counting a file - the record-type gate (with `record` set, a line counts only when its JSON `type` field carries that value, so cumulative summaries and a mention of the string in another field's data contribute nothing), that the `antigravity` provider never invents a credential path when the config names none, and that omitting a config key keeps its built-in default. Warm scans must not reread unchanged files or double-count. This is executable counting coverage, separate from the portable source/config checks above. See [native test instructions](native/README.md#executable-token-regressions).

## License

[MIT](LICENSE). The bundled `jsmn` parser retains its own license notice in `native/vendor/jsmn.h`.

## Layout

The shipped bar is the native Win32 build in `native/`. The Electron app it replaced has been removed from the repository; its old config surface is what "Keys the native build ignores" documents. The authoritative list of source parts is the `PARTS` array at the top of `native/build.sh` - the table below is descriptive prose.

```text
native/src/chocobar.c   config parser
native/src/p_metrics.c  cpu / ram / temp / volume / battery / gpu / pet polls
native/src/p_subs.c     subscription quota fetchers (WinHTTP)
native/src/p_svg.c      chip icon path data + flattener (shared geometry, all platforms)
native/src/p_icons.c    the Windows icon renderer (GDI+)
native/src/p_tokens.c   live session-log scan and byte cursors
native/src/p_agg.c      token aggregation: per-app / per-model / per-day totals
native/src/p_ui.c       bar window, chips, follow loop, tray, dashboards, wWinMain entry
native/src/p_utils.c    logging, string, and config helpers
native/README.md        native build, run, and verification notes
linux/                  Linux front-end: floating X11 bar, Linux metrics, cairo icons, and linux/tests/ (behaviour.sh + xclick.c/xmonitor.c + kwstub.py + selfheal_check.c, and smoke.sh, the standalone product smoke) which CI builds and drives
macos/                  macOS front-end (Win32 adapter + bar) over the shared core parts
scripts/                the portable regression suite (node scripts/portable_regression.js, half of `npm test` with the Linux behaviour suite) and the Windows token regression runner
```
