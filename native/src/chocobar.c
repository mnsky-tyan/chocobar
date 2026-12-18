// chocobar.c - native Win32 Chocobar bar (v1.0 native rewrite, phase 1)
//
// One translation unit, zero runtime dependencies beyond Windows itself.
// Reads the SAME config file as the Electron build (%USERPROFILE%\.wizbar
// config.json or --config <path>); keys it does not implement are ignored.
//
// Implemented: acrylic bar (DWM system backdrop), terminal follow with
// z-glue and move/size hands-off, chips (cpu/cputemp/ram/volume/battery/
// clock + shortcut/pet/custom, incl. command-output chips), tray, hot-reload,
// template materialization, single instance, no-activate click behavior, the
// token dashboards, the subscription board (chatgpt / zai / antigravity /
// config-only generic), theme.icons, and autostart.
// Still absent: bluetooth (modules.bluetooth is an ignored key).
// Render path: GDI into a premultiplied DIB + UpdateLayeredWindow - no
// D2D/DComp, both fail to present on this machine (native/README.md).

#define WIN32_LEAN_AND_MEAN
#define COBJMACROS
// -municode already defines these (it is what selects the wide Win32 entry point);
// the guard keeps a bare gcc invocation from redefining them identically
#ifndef UNICODE
#define UNICODE
#endif
#ifndef _UNICODE
#define _UNICODE
#endif
#define INITGUID

#include <initguid.h>
#include <windows.h>
#include <windowsx.h>
#include <dwmapi.h>
#include <pdh.h>
#include <shellapi.h>
#include <mmdeviceapi.h>
#include <endpointvolume.h>
#include <tlhelp32.h>
#include <stdio.h>
#include <wctype.h>
#include <stdint.h>
#include "jsmn.h"
#include "version.h"

// Link directives for the MSVC build only: this project is compiled with
// the mingw cross toolchain, which links the same libs explicitly (build.sh
// passes -l flags) and warns on an unknown pragma, so keep them MSVC-only.
#ifdef _MSC_VER
#pragma comment(lib, "dwmapi.lib")
#pragma comment(lib, "pdh.lib")
#pragma comment(lib, "ole32.lib")
#pragma comment(lib, "gdi32.lib")
#pragma comment(lib, "winhttp.lib")
#pragma comment(lib, "msimg32.lib")
#pragma comment(lib, "user32.lib")
#pragma comment(lib, "shell32.lib")
#pragma comment(lib, "advapi32.lib")
#endif

// On Windows this is one translation unit, so a static forward declaration
// ahead of its definition in p_ui.c is correct and load bearing. The macOS
// build amalgamates the core parts into ONE translation unit (core_tu.c) by the
// same concatenation-order mechanism native/build.sh uses - that amalgamation
// is the portability mechanism, and macos/build.sh's drift guard exists to keep
// the order - while writeLogA itself is defined with external linkage in the
// adapter's separate TU. Declaring it static here would give the amalgamated TU
// internal linkage and fail to link. CHOCOBAR_PORTABLE is defined only by the
// macOS build, so the Windows path is untouched.
#ifndef CHOCOBAR_PORTABLE
static void writeLogA(const char *s); // p_ui
#endif

#define APP_CLASS   L"ChocobarBar"
#define APP_MUTEX   L"ChocobarSingleInstanceMutex"
#define WM_TRAY     (WM_APP + 1)
#define TIMER_METRICS 1
#define TIMER_FOLLOW  2
#define TIMER_CONFIG  3
// a live token source: the JSONL session store the in-process scan reads.
// Declared by the user in tokens.sources[], so any harness that logs per-message
// usage as JSONL is supported without a code change. `app` is the aggregation
// key (and the tokens.labels lookup key); the field names default to the pi/zai
// shape and can be overridden per source for a harness that spells them
// differently.
typedef struct {
    int enabled;
    char app[20];           // aggregate key ("pi", "zai", anything); 19 chars is what
                            // g_appName and the appFilter/labels tables hold
    wchar_t *sessionsDir;   // ~ prefixed = profile relative, else absolute/UNC
    wchar_t *fileName;      // fileName: in a recursive walk, read ONLY the files
                            // with this base name (Antigravity keeps every brain
                            // transcript four times: transcript.jsonl,
                            // transcript_full.jsonl and two chunk directories -
                            // one of them is the store, the rest are copies).
                            // NULL/empty = every .jsonl the walk meets
    int recursive;          // descend into per-project subdirectories
    char kIn[24], kOut[24], kCr[24], kCw[24], kTs[24], kModel[24];
    int tsIso;              // timestampFormat: "iso" - the ts value is a string
    char provList[256];     // providers: include list (empty = all)
    char exclList[256];     // exclude: skip these providers (empty = none)
    char record[64];        // record: a quoted JSON string the line must carry to
                            // count (empty = every line). For stores that log
                            // several record types in one file - codex rollouts
                            // carry BOTH cumulative token_count summaries and
                            // per-response token_usage_record rows; counting the
                            // cumulative ones re-counts the whole session per
                            // turn, so the source names "token_usage_record".
    unsigned totalMask;     // which fields feed the TOTAL the cards, the heatmap
                            // and the route cards rank by: bit1 input, bit2
                            // output, bit4 cacheRead, bit8 cacheWrite. Default
                            // all four (the pi/zai convention). A tool that
                            // reports cache separately from its headline usage -
                            // magpie's `usage` prints in+out as "tokens" and lists
                            // the cache columns beside it - names the subset, so
                            // the dashboard's number is the tool's number.
    unsigned ledger;        // this source is a LEDGER of requests (one parsed
                            // row = one call), not a session transcript: a row
                            // with no usage is still a call that billed nothing,
                            // and the estimator never runs (it needs transcript
                            // text around the turn, which a ledger row has none
                            // of). Set per source: a gateway store spelled as a
                            // directory and one spelled as a single file are the
                            // same kind of store.
    char modelSetting[48];  // modelSetting: the name of the setting whose change
                            // notices announce the model in effect, for a store
                            // whose records carry no model of their own (see
                            // tokModelNotice). Defaults to Antigravity's
                            // "Model Selection"; "" = never read a notice.
} TokSource;

// the longest provider/route name the matcher accepts, on BOTH sides: the
// reader that pulls a provider out of a ledger line and the config list that
// names it. A shorter cap on one side would truncate a long route to a prefix
// that then compares equal to a config entry naming that prefix (false match),
// or leave a long config entry unable to match anything at all.
#define TOK_PROV_MAX 63

#define MAX_TOK_SRC 8
#define MAX_CUSTOM 16
#define MAX_SUBS 6
#define MAX_USER_ICONS 16
#define MAX_GEN_AUTH 3
#define MAX_GEN_WIN 6
#define MAX_GEN_PATH 96

// one auth credential for a generic provider: where the secret comes from and
// which header carries it. Resolved at fetch time, never persisted.
typedef struct {
    wchar_t header[40];     // header name, e.g. "authorization"
    wchar_t prefix[48];     // prepended verbatim, e.g. "Bearer "
    wchar_t *path;          // JSON file to read the token from
    char key[MAX_GEN_PATH]; // path inside that file, e.g. "access_token"
    wchar_t *env;           // environment variable holding the token
    wchar_t *literal;       // token written straight into the config
} GenAuth;

// one quota window of a generic provider: label plus the paths that carry the
// numbers. A window with neither used nor remaining is skipped.
typedef struct {
    wchar_t label[24];
    char used[MAX_GEN_PATH];
    char remaining[MAX_GEN_PATH];
    char total[MAX_GEN_PATH];
    char reset[MAX_GEN_PATH];
} GenWin;

// a config-defined icon: name (referenced by modules.custom[].icon), SVG path
// data in the 24-unit viewBox the built-in icons use, and a stroke width.
typedef struct {
    wchar_t *name, *d;
    double w;
} UserIcon;

// ---------------------------------------------------------------- util ----
// jsmn helpers live with the config parser below; declared here so the source
// and provider parsers above can use them
static int jobjGet(const char *js, const jsmntok_t *t, int obj, const char *key);
static int jtokSpan(const jsmntok_t *t, int i);
static void jstrCopyA(char *dst, int cch, const char *js, const jsmntok_t *t, int i,
                      const char *dflt);
static void subsPathExpand(const wchar_t *in, wchar_t *out, int outCch); // p_utils: profile-path logic shared by config + tokens

// one bounded, NUL-terminated UTF-8 copy of a config string. Every reader of
// the aggregation key decodes it back as UTF-8 (aggRecord's appFilter loop,
// appLabelW), so a copy that narrowed each wchar to one byte would store
// invalid bytes for a non-ASCII name and the key would never round-trip - the
// allowlist would silently drop every record of that source. The copy also
// stops inside cch and only on a whole character, because a half-copied
// sequence is a key no lookup can ever match either.
static void tokUtf8Copy(const wchar_t *w, char *out, int cch) {
    out[0] = 0;
    if (!w || !*w || cch < 2) return;
    char tmp[128];
    int cap = (int)sizeof(tmp);
    if (cap > cch - 1) cap = cch - 1;
    int take = lstrlenW(w), n = 0;
    while (take > 0) {
        n = WideCharToMultiByte(CP_UTF8, 0, w, take, tmp, cap, NULL, NULL);
        if (n > 0) break; // the whole prefix fit: complete sequences only
        if (w[take - 1] >= 0xD800 && w[take - 1] <= 0xDBFF) take--; // half a surrogate pair
        take--;
    }
    if (n <= 0) return;
    memcpy(out, tmp, (size_t)n);
    out[n] = 0;
}

// derive an aggregate key from a session-store path when the config does not
// name one: ~/.pi/agent/sessions -> "pi", ~/.claude/projects -> "claude".
// The path is EXPANDED first (a config string may carry a ~) and trailing
// separators are dropped, because the key must describe the real store, not
// the text the user pasted. The walk from the store end then stops at the
// NEAREST dot-directory and strips its dot. With no dot-directory anywhere the
// store folder's own name is the key - stable but generic, so a source like
// that is better served by an explicit app.
static void tokAppFromDir(const wchar_t *dir, char *out, int cch) {
    out[0] = 0;
    if (!dir || !*dir || cch < 2) return;
    wchar_t buf[MAX_PATH];
    subsPathExpand(dir, buf, MAX_PATH);
    int len = (int)lstrlenW(buf);
    while (len > 0 && (buf[len-1] == L'\\' || buf[len-1] == L'/')) buf[--len] = 0;
    if (len <= 0) { lstrcpyA(out, "app"); return; }
    wchar_t *name = NULL, *nameEnd = NULL;
    int i = len; // one past the end of the component being tested
    while (i > 0) {
        int j = i;
        while (j > 0 && buf[j-1] != L'\\' && buf[j-1] != L'/') j--;
        if (j < i) { // a real component [j, i); doubled separators yield none
            wchar_t *comp = buf + j;
            if (!name) { name = comp; nameEnd = buf + i; } // the store folder
            if (comp[0] == L'.' && comp[1] && comp[1] != L'.') {
                name = comp + 1; nameEnd = buf + i; // dot stripped, same end
                break;
            }
        }
        i = j - 1; // step over the separator; j == 0 ends the walk
    }
    if (!name || !*name || !lstrcmpW(name, L".") || !lstrcmpW(name, L"..")) {
        lstrcpyA(out, "app");
        return;
    }
    // the component is a run inside buf: terminate it in place and convert it
    // as one key, exactly the way tokAppSet stores an explicit app
    wchar_t tail = *nameEnd;
    *nameEnd = 0;
    tokUtf8Copy(name, out, cch);
    *nameEnd = tail;
    if (!out[0]) lstrcpyA(out, "app");
}

// copy one usage-field name out of the config, falling back to the default
static void tokFieldCopy(char *dst, int cch, const char *js, jsmntok_t *t, int obj,
                         const char *key, const char *dflt) {
    jstrCopyA(dst, cch, js, t, jobjGet(js, t, obj, key), dflt);
}

// copy a JSON string value into a narrow buffer, returning its length (-1 when
// absent or not a string). The jsmn token already delimits the value, so no
// quote scan is needed here.
static int jsmnStrCopy(const char *js, const jsmntok_t *tk, char *dst, int cch) {
    if (cch < 2) return -1;
    dst[0] = 0;
    if (!tk || tk->type != JSMN_STRING) return -1;
    int n = tk->end - tk->start;
    if (n > cch - 1) n = cch - 1;
    memcpy(dst, js + tk->start, (size_t)n);
    dst[n] = 0;
    return n;
}

// flatten a JSON array of strings (or one bare string) into a comma-joined
// list for the exact-element match below. Two entries that concatenate without
// a separator would otherwise read as one provider.
static void tokListCopy(char *dst, int cch, const char *js, jsmntok_t *t, int obj,
                        const char *key) {
    dst[0] = 0;
    int v = jobjGet(js, t, obj, key);
    if (v < 0) return;
    int seen = 0;
    int dropped = 0;
    if (t[v].type == JSMN_ARRAY) {
        if (t[v].size > 64) {
            char msg[160];
            snprintf(msg, sizeof(msg),
                     "[wizbar] tokens: a source's '%s' list has more than 64 entries; later entries were dropped, so the routing is incomplete", key);
            writeLogA(msg);
        }
        int cnt = t[v].size; if (cnt > 64) cnt = 64;
        int k = v + 1;
        for (int i = 0; i < cnt; i++) {
            if (t[k].type == JSMN_STRING) {
                char one[TOK_PROV_MAX + 1];
                int n = jsmnStrCopy(js, &t[k], one, sizeof(one));
                if (n > 0) {
                    int need = (seen ? 1 : 0) + n;
                    if (seen + need > cch - 1) { dropped = 1; break; }
                    if (seen) dst[seen++] = ',';
                    memcpy(dst + seen, one, (size_t)n);
                    seen += n; dst[seen] = 0;
                }
            }
            k += jtokSpan(t, k);
        }
        if (dropped) {
            char msg[160];
            snprintf(msg, sizeof(msg),
                     "[wizbar] tokens: a source's '%s' list is longer than the %d-byte cap; later entries were dropped, so the routing is incomplete",
                     key, cch - 1);
            writeLogA(msg);
        }
        return;
    }
    if (t[v].type == JSMN_STRING) {
        int raw = t[v].end - t[v].start;
        int n = jsmnStrCopy(js, &t[v], dst, cch);
        if (n < 0) dst[0] = 0;
        if (raw > cch - 1) {
            char msg[160];
            snprintf(msg, sizeof(msg),
                     "[wizbar] tokens: a source's '%s' list is longer than the %d-byte cap; later entries were dropped, so the routing is incomplete",
                     key, cch - 1);
            writeLogA(msg);
        }
        return;
    }
    // present but neither an array nor a string: the list stays empty, which
    // for an include list silently means "every provider" and reintroduces the
    // double-count the list exists to prevent. Say so instead of failing quiet.
    writeLogA("[wizbar] tokens: a source's provider list is neither an array nor a string; ignoring it (an empty include list counts every provider)");
}

// case-insensitive compare of exactly n bytes, portable to both front-ends (no
// _strnicmp on the macOS core, and adding a shim there would touch a file only
// CI can compile). Matches the case-insensitive sibling matches in this
// pipeline.
static int tokNIeq(const char *a, const char *b, int n) {
    for (int i = 0; i < n; i++) {
        unsigned char ca = (unsigned char)a[i], cb = (unsigned char)b[i];
        if (ca >= 'A' && ca <= 'Z') ca = (unsigned char)(ca - 'A' + 'a');
        if (cb >= 'A' && cb <= 'Z') cb = (unsigned char)(cb - 'A' + 'a');
        if (ca != cb) return 0;
    }
    return 1;
}

// exact element test against a comma-joined provider list. A substring test is
// wrong here for the same reason it was wrong in tokRealHas: route names nest
// (mimo inside mimo-desktop, workbuddy inside workbuddy-2), so "mimo" would
// swallow every mimo-desktop record. An empty list means "no opinion" - the
// caller decides which side that is. Matching is case-insensitive to agree with
// every sibling key match in the pipeline (the app allowlist, the label lookup,
// the model key, timestampFormat itself).
static int tokProvIn(const char *list, const char *pv, int pl) {
    if (!list || !*list || !pv || pl <= 0) return 0;
    const char *p = list;
    while (*p) {
        const char *e = strchr(p, ',');
        const char *segEnd = e ? e : p + strlen(p);
        if ((int)(segEnd - p) == pl && tokNIeq(p, pv, pl)) return 1;
        if (!e) break;
        p = e + 1;
    }
    return 0;
}

// --------------------------------------------------------------- config ----
typedef struct {
    int enabled;
    wchar_t *icon, *label, *color, *title, *command;
    int toggle;
    // command-output chip: when intervalMs > 0 the command is polled and its
    // stdout becomes the chip text (the escape hatch for any metric the bar
    // does not know about). format is wrapped around the trimmed output.
    int intervalMs;
    wchar_t *format;
    double warnAbove, warnBelow;   // -1 = disabled
} CustomChip;

// subscription provider (chip fetcher; mirrors config.subs.providers)
typedef struct {
    int type;            // 0 = chatgpt, 1 = zai, 2 = antigravity, 3 = generic
    int enabled;
    wchar_t *label;
    wchar_t *authPath;     // chatgpt auth.json; antigravity: only a user-set path, no default
    wchar_t *clientId;     // google desktop oauth pair for the cloud fallback:
    wchar_t *clientSecret; // user config only, never compiled in or committed
    wchar_t *configPath;   // zai config.json
    wchar_t *vscdbPath;    // antigravity IDE fallback token store
    wchar_t *providerName; // zai provider key
    wchar_t *planName;     // display name for the plan, overriding whatever the
                           // fetch derives. The z.ai quota endpoint answers with
                           // only a tier level ("lite"), while the ZCode desktop
                           // app names the same subscription "GLM Coding Lite";
                           // config.plan pins the board's head band to the name
                           // the user actually recognises. Empty = keep the
                           // fetched name, so nothing changes for providers that
                           // report a real plan string (chatgpt plan_type).
    // ---- generic (type 3): a REST quota endpoint declared entirely in config
    wchar_t *url;          // https://host/path (http allowed with insecure)
    wchar_t *method;       // GET (default) or POST
    wchar_t *reqBody;      // POST body
    wchar_t *headerBlob;   // static "Name: value\r\n" lines, pre-joined
    int insecure;          // 1 = allow plain http (sends the token in clear)
    char requirePath[MAX_GEN_PATH]; // response must contain this path
    int nAuth; GenAuth auth[MAX_GEN_AUTH];
    int nWin;  GenWin  win[MAX_GEN_WIN];
} SubsProvider;

typedef struct {
    int height, gap, fontSize, backgroundAlpha;
    // bar.align: where the strip sits horizontally.
    //   0 = centre (the Windows bar's behaviour, and the default)
    //   1 = match the ACTIVE WINDOW's width and x (the "as long as the
    //       terminal" look; a front-end that cannot read another window's
    //       geometry falls back to centre)
    //   2 = span the whole screen width
    int barAlign;
    int barFollow;              // bar.follow (bool, default 1): follow a window vs static rect
    int barX, barY, barWidth;   // bar.x, bar.y, bar.width (CSS px); barWidth <= 0 = auto
    int barHasX, barHasY;       // 1 when bar.x / bar.y were explicitly provided
    wchar_t *tint, *backdrop, *fontFamily;

    wchar_t *fg, *fgDim, *pink, *pinkDeep, *divider, *warn, *pinkBg, *yellow, *good;

    int mGpu, mCpu, mCpuTemp, mRam, mVolume, mBattery, mClock;
    int cpuWarnAt, ramWarnAt, tempWarnAt;

    int shortcutEnabled;
    wchar_t *shortcutLabel, *shortcutCommand;

    int petEnabled;
    wchar_t *petLabel, *petExePath;

    CustomChip custom[MAX_CUSTOM];
    int customCount;

    wchar_t *terminalClassName;
    wchar_t *terminalTitle;   // substring match on the terminal's window title
    wchar_t *clockFormat;
    int showTray;
    int autoStart;            // fresh installs register the Run value (default on)
    int debug;                 // general.debug: extra scan logging
    int checkUpdates;          // general.checkUpdates: ONE GitHub version probe at
                               // startup (default off: a fresh install never
                               // touches the network). Reports only - never
                               // downloads or installs anything.

    int subsEnabled, subsIntervalMin, subsTimeoutMs, subsRotateSec;
    SubsProvider subsProviders[MAX_SUBS];
    int subsProviderCount;

    // make-everything-tunable surface
    wchar_t *iconColor;         // bar icon stroke color (default = pinkDeep)
    int iconOpacity;            // 0..100, icon alpha over the tint
    int barRadius;              // bar corner radius in CSS px (0 = square)
    wchar_t heatmap[5][12];     // dashboard ramp, hex colors light -> dark
    int dashW, dashH;           // token dashboard popup, CSS px
    int subsW, subsH;           // subscriptions board popup, CSS px
    wchar_t *tokenCachePath;    // override for ~/.wizbar/token-cache.json
    wchar_t tokensApps[16][20]; // harness allowlist for token stats (empty = all)
    int tokensAppCount;
    // tokens.labels: display-name overrides for the dashboard rows, keyed by
    // the raw source key (e.g. "pi" -> "pi-wsl" when the store is on WSL)
    wchar_t tokLabelKeys[16][20];
    wchar_t tokLabelVals[16][40];
    int tokLabelCount;
    int tokensEnabled;            // master switch: off = zero scans
    int tokEstimate;              // tokens.estimateMissingUsage: fill blind turns with an estimate
    double tokEstIn;              // chars->prompt-token factor before saturation
    double tokEstSat;             // the prompt stops growing here (compaction)
    double tokEstOut;             // chars->completion-token factor
    int tokensRescanSec;          // tokens.rescanMinutes -> seconds between scans
    TokSource tokSrc[MAX_TOK_SRC];  // JSONL session stores for the live scan
    int tokSrcCount;
    UserIcon icons[MAX_USER_ICONS]; // theme.icons[]: new named icons
    int iconCount;
} Config;

double g_scale = 1.0;        // display scale (dpi/96): config values are in DIPs (shared)
double g_iconOpacity = 1.0;  // theme.iconOpacity/100 (used by the icon renderer)

// The live config is swapped wholesale by loadConfig while the provider fetch
// threads (each holds a SubsProvider* across a multi-second HTTP call) and the
// command-chip poll read it, so it lives behind an indirection: a swap installs
// a new generation and retires the previous one, and the last reader frees it.
static Config g_cfgGen0;              // generation 0: the static buffer, never heap-freed
static Config *g_cfgCur = &g_cfgGen0;
#define g_cfg (*g_cfgCur)
static FILETIME g_cfgMtime;
static int g_cfgLoaded = 0;

static wchar_t *jdup(const char *js, const jsmntok_t *t) {
    wchar_t *w = utf8ToWide(js + t->start, t->end - t->start);
    if (!w) return NULL;
    // decode JSON escapes in place (jsmn keeps \n \uXXXX ... literal, and
    // JSON.parse in the Electron app decodes them - parity requires it too)
    int r = 0, wr = 0;
    for (; w[r]; r++) {
        if (w[r] != L'\\') { w[wr++] = w[r]; continue; }
        r++;
        switch (w[r]) {
            case L'"':  w[wr++] = L'"';  break;
            case L'\\': w[wr++] = L'\\'; break;
            case L'/':  w[wr++] = L'/';  break;
            case L'b':  w[wr++] = L'\b'; break;
            case L'f':  w[wr++] = L'\f'; break;
            case L'n':  w[wr++] = L'\n'; break;
            case L'r':  w[wr++] = L'\r'; break;
            case L't':  w[wr++] = L'\t'; break;
            case L'u': {
                unsigned cp = 0;
                int ok = 1;
                for (int k = 1; k <= 4; k++) {
                    wchar_t c = w[r + k];
                    unsigned d;
                    if (c >= L'0' && c <= L'9') d = (unsigned)(c - L'0');
                    else if (c >= L'a' && c <= L'f') d = (unsigned)(c - L'a' + 10);
                    else if (c >= L'A' && c <= L'F') d = (unsigned)(c - L'A' + 10);
                    else { ok = 0; break; }
                    // w[r+1] being the terminator lands here too: a truncated
                    // escape at the token's end must not read (or advance)
                    // past the buffer, which is exactly n+1 wide chars wide
                    cp = cp * 16 + (d & 15);
                }
                if (ok) {
                    r += 4;
                    if (cp) w[wr++] = (wchar_t)cp; // invalid 0000: drop
                } else {
                    w[wr++] = L'u'; // degraded to the literal, like default
                }
                break;
            }
            case 0: w[wr++] = L'\\'; break;
            default: w[wr++] = w[r]; break;
        }
    }
    w[wr] = 0;
    return w;
}

// find key `key` (len `kl`) among the children of object token `obj`
// total token count of the subtree rooted at i (jsmn stores trees contiguously)
static int jtokSpan(const jsmntok_t *t, int i) {
    if (t[i].type == JSMN_PRIMITIVE || t[i].type == JSMN_STRING) return 1;
    int n = 1;
    for (int c = 0; c < t[i].size; c++) {
        // object children come in key+value PAIRS; array children are single tokens
        if (t[i].type == JSMN_OBJECT) n += 1 + jtokSpan(t, i + n + 1);
        else n += jtokSpan(t, i + n);
    }
    return n;
}

// Every walker above and below (jobjGet, each "k += 1 + jtokSpan(t, k + 1)"
// loop) pairs an object's children by t[i].size and trusts the pairs to tile
// the token array exactly. jsmn's non-strict mode breaks that promise WITHOUT
// failing the parse: a stray token or a primitive key inside an object leaves
// it with an odd child count, the fill pass still returns a positive count,
// and the pairing then steps past the array's end - a config carrying one
// stray token read one token past the allocation under AddressSanitizer. So
// the tree is checked ONCE, right after a parse and before any walker sees
// it, with the two facts jsmn does guarantee even for a malformed document:
// every token lies inside its parent's brackets, and the declared children
// must land exactly on the parent's span. Depth is capped because the walkers
// recurse once per nesting level. Returns 1 when the tree is walkable.
#define JSMN_MAX_DEPTH 128

// span of the subtree at i the way jtokSpan will walk it, or -1 when that walk
// would leave the array or its parent's brackets
static int jtokVerify(const jsmntok_t *t, int i, int ntok, int depth) {
    if (i < 0 || i >= ntok || depth > JSMN_MAX_DEPTH) return -1;
    if (t[i].type == JSMN_PRIMITIVE || t[i].type == JSMN_STRING) return 1;
    if (t[i].type != JSMN_OBJECT && t[i].type != JSMN_ARRAY) return -1;
    int isObj = (t[i].type == JSMN_OBJECT);
    int n = 1;
    for (int c = 0; c < t[i].size; c++) {
        // an object's value sits one past its key; an array's child is the
        // next token. The key itself needs no test: tokens are in document
        // order, so a leaf before an in-brackets value is inside too.
        int child = i + n + isObj;
        int s = jtokVerify(t, child, ntok, depth + 1);
        // the orphan half of a broken pair is the value past the closing brace
        if (s < 0 || t[child].end > t[i].end) return -1;
        n += isObj + s;
    }
    return n;
}

static int jtokTreeValid(const jsmntok_t *t, int ntok) {
    int i = 0;
    while (i < ntok) {
        int s = jtokVerify(t, i, ntok, 0);
        if (s < 0 || i + s > ntok) return 0;
        i += s;
    }
    return 1;
}

static int jobjGet(const char *js, const jsmntok_t *t, int obj, const char *key) {
    if (obj < 0 || t[obj].type != JSMN_OBJECT) return -1;
    int kids = t[obj].size;
    int kl = (int)strlen(key);
    int k = obj + 1;
    for (int j = 0; j < kids; j++) {
        const jsmntok_t *kt = &t[k];
        if (kt->type == JSMN_STRING && kt->end - kt->start == kl &&
            memcmp(js + kt->start, key, kl) == 0) return k + 1;
        // advance past key + value subtree (object values hold key/value pairs)
        k += 1 + jtokSpan(t, k + 1);
    }
    return -1;
}

// a PRIMITIVE token that actually carries a number: jsmn lumps null/true/false
// into the same JSMN_PRIMITIVE type, and atoi/atof on those silently returned 0
// where the caller's default meant "not set"
static int jNumOk(const char *js, const jsmntok_t *t, int i) {
    if (i < 0 || t[i].type != JSMN_PRIMITIVE) return 0;
    for (int k = t[i].start; k < t[i].end; k++) {
        char c = js[k];
        if ((c >= '0' && c <= '9') || c == '-' || c == '+') return 1;
    }
    return 0;
}

// the guard + bounded copy every numeric getter needs; only the final
// conversion differs between them, and keeping that here means the 31-digit
// cap and the failure semantics are decided in exactly one place
static int jNumCopy(const char *js, const jsmntok_t *t, int i, char *b, int cch) {
    if (!jNumOk(js, t, i)) return 0;
    int len = t[i].end - t[i].start;
    if (len <= 0 || len >= cch) return 0;
    memcpy(b, js + t[i].start, len); b[len] = 0;
    return 1;
}

static int jintTok(const char *js, const jsmntok_t *t, int i, int def) {
    char b[32];
    if (!jNumCopy(js, t, i, b, (int)sizeof(b))) return def;
    // strtol saturates where atoi overflows - undefined for a 20-digit value,
    // and a wrap can land inside the range a caller's check accepts. Clamped
    // to int, a corrupt number reads as the largest value of its sign, which
    // every range check already handles.
    long v = strtol(b, NULL, 10);
    if (v > 0x7fffffffL) return 0x7fffffff;
    if (v < -0x7fffffffL - 1) return -0x7fffffff - 1;
    return (int)v;
}

// a JSON number read as a double (theme.icons[].w); atof is locale-stable
// enough for the plain decimals a config can carry
static double jdoubleTok(const char *js, const jsmntok_t *t, int i, double def) {
    char b[32];
    return jNumCopy(js, t, i, b, (int)sizeof(b)) ? atof(b) : def;
}

// a JSON number read as a long long (cursor sizes/mtimes are beyond int range)
static long long jllTok(const char *js, const jsmntok_t *t, int i, long long def) {
    char b[32];
    return jNumCopy(js, t, i, b, (int)sizeof(b)) ? _atoi64(b) : def;
}

static wchar_t *jstrTok(const char *js, const jsmntok_t *t, int i, const wchar_t *def) {
    if (i >= 0 && t[i].type == JSMN_STRING) {
        wchar_t *w = jdup(js, &t[i]);
        if (w) return w;
    }
    return def ? wideDup(def) : NULL;
}

// Replace *slot from obj[key], keeping the field's CURRENT value as the default
// for an absent key. The old value is freed only once the replacement is in
// hand: wideFree zeroes the slot, so the older `wideFree(&c->x); c->x =
// jstrTok(..., c->x);` idiom handed jstrTok a NULL default and silently erased
// every built-in default when the user deleted that key (the shipped promise is
// "delete a key and the built-in default applies").
static void jstrReplace(const char *js, const jsmntok_t *t, int i, wchar_t **slot) {
    if (i < 0 || t[i].type != JSMN_STRING) return;
    wchar_t *w = jdup(js, &t[i]);
    if (!w) return;
    wideFree(slot);
    *slot = w;
}

static int jboolDefault(const char *js, const jsmntok_t *t, int i, int def) {
    if (i < 0 || t[i].type != JSMN_PRIMITIVE) return def;
    int len = t[i].end - t[i].start;
    if (len == 4 && memcmp(js + t[i].start, "true", 4) == 0) return 1;
    if (len == 5 && memcmp(js + t[i].start, "false", 5) == 0) return 0;
    return def;
}

// copy a JSON string into a bounded narrow buffer (generic paths/key names)
static void jstrCopyA(char *dst, int cch, const char *js, const jsmntok_t *t, int i,
                      const char *dflt) {
    if (dflt) lstrcpynA(dst, dflt, cch); else dst[0] = 0;
    if (i < 0 || t[i].type != JSMN_STRING) return;
    int n = t[i].end - t[i].start;
    if (n <= 0 || n >= cch) return;
    memcpy(dst, js + t[i].start, (size_t)n);
    dst[n] = 0;
}

// one auth entry of a generic provider: "header: prefix <value>" where the
// value comes from a JSON file, an environment variable, or the config itself.
static void genParseAuth(const char *js, const jsmntok_t *t, int obj, GenAuth *ga) {
    memset(ga, 0, sizeof(*ga));
    wchar_t *h = jstrTok(js, t, jobjGet(js, t, obj, "header"), L"Authorization");
    lstrcpynW(ga->header, h, 40); wideFree(&h);
    wchar_t *p = jstrTok(js, t, jobjGet(js, t, obj, "prefix"), L"Bearer ");
    lstrcpynW(ga->prefix, p, 48); wideFree(&p);
    ga->path   = jstrTok(js, t, jobjGet(js, t, obj, "path"), NULL);
    jstrCopyA(ga->key, sizeof(ga->key), js, t, jobjGet(js, t, obj, "key"), "access_token");
    ga->env    = jstrTok(js, t, jobjGet(js, t, obj, "env"), NULL);
    ga->literal = jstrTok(js, t, jobjGet(js, t, obj, "literal"), NULL);
}

// one quota window: a label plus the response paths carrying the numbers
static void genParseWin(const char *js, const jsmntok_t *t, int obj, GenWin *gw) {
    memset(gw, 0, sizeof(*gw));
    wchar_t *l = jstrTok(js, t, jobjGet(js, t, obj, "label"), L"");
    lstrcpynW(gw->label, l, 24); wideFree(&l);
    jstrCopyA(gw->used,      sizeof(gw->used),      js, t, jobjGet(js, t, obj, "used"),      "");
    jstrCopyA(gw->remaining, sizeof(gw->remaining), js, t, jobjGet(js, t, obj, "remaining"), "");
    jstrCopyA(gw->total,     sizeof(gw->total),     js, t, jobjGet(js, t, obj, "total"),     "");
    jstrCopyA(gw->reset,     sizeof(gw->reset),     js, t, jobjGet(js, t, obj, "reset"),     "");
}

// join static header lines into one \r\n-separated blob for WinHTTP
static wchar_t *genHeadersBlob(const char *js, const jsmntok_t *t, int obj) {
    int h = jobjGet(js, t, obj, "headers");
    if (h < 0 || t[h].type != JSMN_OBJECT) return NULL;
    int n = t[h].size, k = h + 1, cch = 256;
    wchar_t *blob = (wchar_t *)HeapAlloc(GetProcessHeap(), 0, (size_t)cch * sizeof(wchar_t));
    if (!blob) return NULL;
    int len = 0;
    for (int i = 0; i < n; i++) {
        wchar_t *nm = jstrTok(js, t, k, NULL);
        wchar_t *vl = jstrTok(js, t, k + 1, NULL);
        k += 1 + jtokSpan(t, k + 1);
        if (nm && vl) {
            int need = len + lstrlenW(nm) + lstrlenW(vl) + 8;
            if (need >= cch) {
                while (cch <= need) cch *= 2;
                wchar_t *nb = (wchar_t *)HeapReAlloc(GetProcessHeap(), 0, blob, (size_t)cch * sizeof(wchar_t));
                if (!nb) { wideFree(&nm); wideFree(&vl); wideFree(&blob); return NULL; }
                blob = nb;
            }
            len += swprintf(blob + len, cch - len, L"%ls: %ls\r\n", nm, vl);
        }
        wideFree(&nm); wideFree(&vl);
    }
    if (!len) { wideFree(&blob); return NULL; }
    return blob;
}

// a type-3 provider: url, optional auth list, static headers, quota windows.
// Everything a new service needs lives here, so wiring one up is a config edit.
static void genParse(SubsProvider *sp, const char *js, const jsmntok_t *t, int obj) {
    sp->url       = jstrTok(js, t, jobjGet(js, t, obj, "url"), NULL);
    sp->method    = jstrTok(js, t, jobjGet(js, t, obj, "method"), L"GET");
    sp->reqBody   = jstrTok(js, t, jobjGet(js, t, obj, "body"), NULL);
    sp->insecure  = jboolDefault(js, t, jobjGet(js, t, obj, "insecure"), 0);
    jstrCopyA(sp->requirePath, sizeof(sp->requirePath), js, t,
              jobjGet(js, t, obj, "require"), "");
    // auth may be one object or a list of them (api key + bearer, say)
    int a = jobjGet(js, t, obj, "auth");
    if (a >= 0) {
        if (t[a].type == JSMN_OBJECT) {
            genParseAuth(js, t, a, &sp->auth[0]);
            sp->nAuth = 1;
        } else if (t[a].type == JSMN_ARRAY) {
            int n = t[a].size; if (n > MAX_GEN_AUTH) n = MAX_GEN_AUTH;
            int k = a + 1;
            for (int i = 0; i < n && sp->nAuth < MAX_GEN_AUTH; i++) {
                if (t[k].type == JSMN_OBJECT)
                    genParseAuth(js, t, k, &sp->auth[sp->nAuth++]);
                k += jtokSpan(t, k);
            }
        }
    }
    sp->headerBlob = genHeadersBlob(js, t, obj);
    // windows[]: a label plus the paths carrying the numbers
    int w = jobjGet(js, t, obj, "windows");
    if (w >= 0 && t[w].type == JSMN_ARRAY) {
        int n = t[w].size; if (n > MAX_GEN_WIN) n = MAX_GEN_WIN;
        int k = w + 1;
        for (int i = 0; i < n && sp->nWin < MAX_GEN_WIN; i++) {
            if (t[k].type == JSMN_OBJECT)
                genParseWin(js, t, k, &sp->win[sp->nWin++]);
            k += jtokSpan(t, k);
        }
    }
}

// release every generic allocation; called from the config teardown so a
// reload cannot leak the previous set of paths
static void genFree(SubsProvider *sp) {
    wideFree(&sp->url); wideFree(&sp->method); wideFree(&sp->reqBody);
    wideFree(&sp->headerBlob);
    for (int i = 0; i < sp->nAuth; i++) {
        wideFree(&sp->auth[i].path);
        wideFree(&sp->auth[i].env);
        wideFree(&sp->auth[i].literal);
    }
    sp->nAuth = 0;
    sp->nWin = 0;
}


static void freeConfig(Config *c) {
    wideFree(&c->tint); wideFree(&c->backdrop); wideFree(&c->fontFamily);
    wideFree(&c->fg); wideFree(&c->fgDim); wideFree(&c->pink); wideFree(&c->pinkDeep); wideFree(&c->divider);
    wideFree(&c->iconColor); wideFree(&c->tokenCachePath);
    wideFree(&c->yellow); wideFree(&c->good);
    wideFree(&c->warn); wideFree(&c->pinkBg);
    wideFree(&c->shortcutLabel); wideFree(&c->shortcutCommand);
    wideFree(&c->petLabel); wideFree(&c->petExePath);
    wideFree(&c->terminalClassName);
    wideFree(&c->terminalTitle);
    wideFree(&c->clockFormat);
    for (int i = 0; i < c->customCount; i++) {
        wideFree(&c->custom[i].icon); wideFree(&c->custom[i].label);
        wideFree(&c->custom[i].color); wideFree(&c->custom[i].title);
        wideFree(&c->custom[i].command); wideFree(&c->custom[i].format);
    }
    c->customCount = 0;
    for (int i = 0; i < c->subsProviderCount; i++) {
        SubsProvider *sp = &c->subsProviders[i];
        wideFree(&sp->label); wideFree(&sp->authPath);
        wideFree(&sp->configPath); wideFree(&sp->vscdbPath);
        wideFree(&sp->providerName);
        wideFree(&sp->planName);
        wideFree(&sp->clientId);
        wideFree(&sp->clientSecret);
        genFree(sp);
    }
    for (int i = 0; i < c->tokSrcCount; i++) {
        wideFree(&c->tokSrc[i].sessionsDir);
        wideFree(&c->tokSrc[i].fileName);
    }
    c->tokSrcCount = 0;
    for (int i = 0; i < c->iconCount; i++) {
        wideFree(&c->icons[i].name); wideFree(&c->icons[i].d);
    }
    c->iconCount = 0;
}

// ---- config lifetime -------------------------------------------------------
// A reader pins the generation it is about to walk; loadConfig retires the
// generation it replaces and the last reader out frees it, so an in-flight
// fetch can never read a provider struct the UI thread has already freed.
static CRITICAL_SECTION g_cfgGenLock;
static long g_cfgGenRefs = 0;
// generations a reader may still walk, newest last (empty whenever nobody pins)
static Config **g_cfgRetired = NULL;
static int g_cfgRetiredN = 0, g_cfgRetiredCap = 0;

static const Config *cfgPin(void) {
    EnterCriticalSection(&g_cfgGenLock);
    const Config *v = g_cfgCur;
    g_cfgGenRefs++;
    LeaveCriticalSection(&g_cfgGenLock);
    return v;
}

static void cfgUnpin(void) {
    EnterCriticalSection(&g_cfgGenLock);
    if (--g_cfgGenRefs <= 0) {
        g_cfgGenRefs = 0;
        while (g_cfgRetiredN > 0) {
            Config *r = g_cfgRetired[--g_cfgRetiredN];
            freeConfig(r);
            if (r != &g_cfgGen0) HeapFree(GetProcessHeap(), 0, r);
        }
    }
    LeaveCriticalSection(&g_cfgGenLock);
}

// remember a replaced generation until its last reader is done
static void cfgRetire(Config *old) {
    if (g_cfgRetiredN == g_cfgRetiredCap) {
        int cap = g_cfgRetiredCap ? g_cfgRetiredCap * 2 : 8;
        Config **p = (Config **)HeapReAlloc(GetProcessHeap(), 0, g_cfgRetired,
                                            (SIZE_T)cap * sizeof(Config *));
        if (!p) return; // cannot be tracked: lose it rather than free a live one
        g_cfgRetired = p;
        g_cfgRetiredCap = cap;
    }
    g_cfgRetired[g_cfgRetiredN++] = old;
}

// install a freshly parsed generation (caller keeps no reference to it)
static void cfgInstall(Config *next) {
    EnterCriticalSection(&g_cfgGenLock);
    Config *old = g_cfgCur;
    g_cfgCur = next;
    if (g_cfgGenRefs > 0) cfgRetire(old); // readers still walk it
    else {
        freeConfig(old);
        if (old != &g_cfgGen0) HeapFree(GetProcessHeap(), 0, old);
    }
    LeaveCriticalSection(&g_cfgGenLock);
}

// the aggregation key: an explicit app name, capacity-capped at the 19 bytes
// every sink stores (cut on a character boundary), else derived from the store
// path
static void tokAppSet(TokSource *ts, const wchar_t *app) {
    if (app && *app) tokUtf8Copy(app, ts->app, sizeof(ts->app));
    else tokAppFromDir(ts->sessionsDir, ts->app, sizeof(ts->app));
}

// the rest of a source entry, shared by the array form and the converted
// legacy object form. Returns 1 when the entry is a usable source (it has a
// store and a key); a sessionless entry is dropped instead of counted.
static int tokSourceFinish(TokSource *ts, const char *js, jsmntok_t *t, int obj) {
    // recursion defaults ON: a flat store has no subdirectories to descend
    // into, a nested one needs it
    ts->recursive = jboolDefault(js, t, jobjGet(js, t, obj, "recursive"), 1);
    ts->ledger = jboolDefault(js, t, jobjGet(js, t, obj, "ledger"), 0);
    int fl = jobjGet(js, t, obj, "fields");
    if (fl >= 0 && t[fl].type == JSMN_OBJECT) {
        tokFieldCopy(ts->kIn,    sizeof(ts->kIn),    js, t, fl, "input",     "input");
        tokFieldCopy(ts->kOut,   sizeof(ts->kOut),   js, t, fl, "output",    "output");
        tokFieldCopy(ts->kCr,    sizeof(ts->kCr),    js, t, fl, "cacheRead", "cacheRead");
        tokFieldCopy(ts->kCw,    sizeof(ts->kCw),    js, t, fl, "cacheWrite","cacheWrite");
        tokFieldCopy(ts->kTs,    sizeof(ts->kTs),    js, t, fl, "timestamp", "timestamp");
        tokFieldCopy(ts->kModel, sizeof(ts->kModel), js, t, fl, "model",     "model");
    } else {
        lstrcpyA(ts->kIn, "input"); lstrcpyA(ts->kOut, "output");
        lstrcpyA(ts->kCr, "cacheRead"); lstrcpyA(ts->kCw, "cacheWrite");
        lstrcpyA(ts->kTs, "timestamp"); lstrcpyA(ts->kModel, "model");
    }
    // timestampFormat: "iso" parses a string timestamp into epoch ms. The
    // default "epoch" is what the pi/zai stores use.
    ts->tsIso = 0;
    int tf = jobjGet(js, t, obj, "timestampFormat");
    if (tf >= 0 && t[tf].type == JSMN_STRING) {
        char v[16];
        int vl = jsmnStrCopy(js, &t[tf], v, sizeof(v));
        if (vl > 0 && lstrcmpiA(v, "iso") == 0) ts->tsIso = 1;
    }
    // provider routing. `providers` is an include list, `exclude` a skip list;
    // both are matched exactly (element test, never a substring - route names
    // nest, mimo inside mimo-desktop). They are how one request is counted
    // once when two ledgers both hold it: the source that owns the traffic
    // lists it, the other excludes it.
    ts->provList[0] = ts->exclList[0] = 0;
    tokListCopy(ts->provList, sizeof(ts->provList), js, t, obj, "providers");
    tokListCopy(ts->exclList, sizeof(ts->exclList), js, t, obj, "exclude");
    // record: the value is stored bare; the matcher anchors it to the record
    // key ("type":"<value>") when parsing, so a line whose type field equals
    // the configured record counts and the same word appearing as another
    // field's data does not
    ts->record[0] = 0;
    {
        int rk = jobjGet(js, t, obj, "record");
        if (rk >= 0 && t[rk].type == JSMN_STRING) {
            int rl = jsmnStrCopy(js, &t[rk], ts->record, sizeof(ts->record));
            if (rl <= 0) ts->record[0] = 0;
        }
    }
    // modelSetting: the setting whose change notices name the model. The
    // matcher anchors on the notice's own wording ("changed setting `<name>`"),
    // so the value is stored bare, like `record`. Antigravity's brain writes no
    // model field on its usage rows and names the model only in this notice, so
    // the default is its setting name; any other transcript that carries no such
    // notice simply never matches, and an explicit "" switches the lookup off.
    ts->modelSetting[0] = 0;
    {
        int mk = jobjGet(js, t, obj, "modelSetting");
        if (mk >= 0 && t[mk].type == JSMN_STRING) {
            int ml = jsmnStrCopy(js, &t[mk], ts->modelSetting, sizeof(ts->modelSetting));
            if (ml <= 0) ts->modelSetting[0] = 0;
        } else {
            snprintf(ts->modelSetting, sizeof(ts->modelSetting), "Model Selection");
        }
    }
    // totalFields: the subset of the four usage fields that feeds the TOTAL
    // (input, output, cacheRead, cacheWrite - comma-separated, case-insensitive,
    // empty or absent = all four). A store whose tool reports the headline
    // usage WITHOUT the cache columns (magpie's `usage` prints in+out as
    // "tokens" and lists the cache columns beside it) names "input,output",
    // so the dashboard's cards read the same number the tool prints while the
    // table columns keep the full breakdown. Same split rule as the provider
    // lists: exact comma-delimited elements, never substrings.
    //
    // An UNKNOWN name rejects the whole list and keeps all four: a typo like
    // "input,outp" would otherwise silently narrow the total to one column and
    // under-report by an order of magnitude, which reads exactly like the bug
    // this option exists to fix. Empty segments (a trailing comma) are skipped.
    ts->totalMask = 0xF;
    {
        int tfk = jobjGet(js, t, obj, "totalFields");
        if (tfk >= 0 && t[tfk].type == JSMN_STRING) {
            char v[80];
            int vl = jsmnStrCopy(js, &t[tfk], v, sizeof(v));
            if (vl > 0) {
                unsigned m = 0;
                int bad = 0;
                const char *p2 = v;
                while (*p2) {
                    const char *e = strchr(p2, ',');
                    const char *se = e ? e : p2 + strlen(p2);
                    while (p2 < se && *p2 == ' ') p2++;
                    while (se > p2 && se[-1] == ' ') se--;
                    int sl = (int)(se - p2);
                    if (sl == 0) { if (!e) break; p2 = e + 1; continue; } // trailing/empty segment
                    if (sl == 5 && tokNIeq(p2, "input", sl)) m |= 1;
                    else if (sl == 6 && tokNIeq(p2, "output", sl)) m |= 2;
                    else if (sl == 9 && tokNIeq(p2, "cacheRead", sl)) m |= 4;
                    else if (sl == 10 && tokNIeq(p2, "cacheWrite", sl)) m |= 8;
                    else bad = 1;
                    if (!e) break;
                    p2 = e + 1;
                }
                if (m && !bad) ts->totalMask = m;
            }
        }
    }
    if (ts->sessionsDir && *ts->sessionsDir && ts->app[0]) return 1;
    wideFree(&ts->sessionsDir);
    return 0;
}

static void parseConfigInto(Config *c, const char *js, jsmntok_t *t, int root) {
    memset(c, 0, sizeof(*c));
    c->height = 24; c->gap = 8; c->fontSize = 12; c->backgroundAlpha = 110;
    c->tint = wideDup(L"#FBF2E2"); c->backdrop = wideDup(L"acrylic");
    c->fontFamily = wideDup(L"Cascadia Mono");
    c->fg = wideDup(L"#080808"); c->fgDim = wideDup(L"#5a5245"); c->pink = wideDup(L"#E8C7D0"); c->pinkDeep = wideDup(L"#D493AA");
    c->iconColor = wideDup(L""); // empty = follow pinkDeep
    c->iconOpacity = 90; // Electron: .seg svg { opacity: 0.9 }
    c->barRadius = 8;
    c->barAlign = 0;
    c->barFollow = 1;
    c->barX = 0; c->barY = 0; c->barWidth = 0;
    c->barHasX = 0; c->barHasY = 0;
    lstrcpynW(c->heatmap[0], L"#F1ECD8", 12); lstrcpynW(c->heatmap[1], L"#F6D8E0", 12);
    lstrcpynW(c->heatmap[2], L"#EFB7C7", 12); lstrcpynW(c->heatmap[3], L"#E28FB0", 12);
    lstrcpynW(c->heatmap[4], L"#C95E8F", 12);
    // sized to a 1440x900 CSS desktop: wide enough that the two
    // tables are not squeezed into half-width columns, tall enough that the
    // content-fit never has to grow it past the screen
    c->dashW = 900; c->dashH = 520; c->subsW = 880; c->subsH = 580;
    c->tokenCachePath = wideDup(L"");
    c->tokensEnabled = 1;
    c->tokensRescanSec = 60;
    c->divider = wideDup(L"#D9CCB2"); c->warn = wideDup(L"#A00000");
    c->pinkBg = wideDup(L"#FEF7F9");
    c->yellow = wideDup(L"#B8A96A"); c->good = wideDup(L"#006400");
    c->mGpu = c->mCpu = c->mCpuTemp = c->mRam = c->mVolume = c->mBattery = c->mClock = 1;
    c->cpuWarnAt = 85; c->ramWarnAt = 90; c->tempWarnAt = 85;
    c->showTray = 1;
    c->autoStart = 1;
    c->debug = 0;
    c->checkUpdates = 0;
    c->clockFormat = wideDup(L"{MMM} {dd} ({Wkk}) {HH}:{mm}");
    c->subsEnabled = 0; c->subsIntervalMin = 2; c->subsTimeoutMs = 20000; c->subsProviderCount = 0;
    c->subsRotateSec = 60;

    if (root < 0 || t[root].type != JSMN_OBJECT) return;
    int bar = jobjGet(js, t, root, "bar");
    if (bar >= 0) {
        c->height     = jintTok(js, t, jobjGet(js, t, bar, "height"), c->height);
        c->gap        = jintTok(js, t, jobjGet(js, t, bar, "gap"), c->gap);
        c->fontSize   = jintTok(js, t, jobjGet(js, t, bar, "fontSize"), c->fontSize);
        c->backgroundAlpha = jintTok(js, t, jobjGet(js, t, bar, "backgroundAlpha"), c->backgroundAlpha);
        jstrReplace(js, t, jobjGet(js, t, bar, "backgroundTint"), &c->tint);
        jstrReplace(js, t, jobjGet(js, t, bar, "backdrop"), &c->backdrop);
        jstrReplace(js, t, jobjGet(js, t, bar, "fontFamily"), &c->fontFamily);
        c->barRadius  = jintTok(js, t, jobjGet(js, t, bar, "radius"), c->barRadius);
        if (c->barRadius < 0) c->barRadius = 0;
        if (c->barRadius > 26) c->barRadius = 26;
        c->barAlign   = jintTok(js, t, jobjGet(js, t, bar, "align"), c->barAlign);
        if (c->barAlign < 0) c->barAlign = 0;
        if (c->barAlign > 2) c->barAlign = 2;
        int fk = jobjGet(js, t, bar, "follow");
        if (fk < 0) fk = jobjGet(js, t, bar, "followWindow");
        c->barFollow = jboolDefault(js, t, fk, 1);
        int xk = jobjGet(js, t, bar, "x");
        if (xk >= 0 && t[xk].type == JSMN_PRIMITIVE) {
            c->barX = jintTok(js, t, xk, 0);
            c->barHasX = 1;
        }
        int yk = jobjGet(js, t, bar, "y");
        if (yk >= 0 && t[yk].type == JSMN_PRIMITIVE) {
            c->barY = jintTok(js, t, yk, 0);
            c->barHasY = 1;
        }
        c->barWidth = jintTok(js, t, jobjGet(js, t, bar, "width"), 0);
        if (c->barWidth < 0) c->barWidth = 0;
        if (c->barWidth > 0 && c->barWidth < 80) c->barWidth = 80;
    }
    int theme = jobjGet(js, t, root, "theme");
    if (theme >= 0) {
        jstrReplace(js, t, jobjGet(js, t, theme, "fg"), &c->fg);
        jstrReplace(js, t, jobjGet(js, t, theme, "fgDim"), &c->fgDim);
        jstrReplace(js, t, jobjGet(js, t, theme, "pink"), &c->pink);
        jstrReplace(js, t, jobjGet(js, t, theme, "iconColor"), &c->iconColor);
        c->iconOpacity = jintTok(js, t, jobjGet(js, t, theme, "iconOpacity"), c->iconOpacity);
        if (c->iconOpacity < 0) c->iconOpacity = 0;
        if (c->iconOpacity > 100) c->iconOpacity = 100;
        {
            int hm = jobjGet(js, t, theme, "heatmap");
            if (hm >= 0 && t[hm].type == JSMN_ARRAY) {
                int cnt = t[hm].size; if (cnt > 5) cnt = 5;
                int k = hm + 1;
                for (int i = 0; i < cnt; i++) {
                    if (t[k].type == JSMN_STRING) {
                        wchar_t *s = jdup(js, &t[k]);
                        if (s) { lstrcpynW(c->heatmap[i], s, 12); wideFree(&s); }
                    }
                    k += jtokSpan(t, k);
                }
            }
        }
        // theme.icons[]: new named icons, referenced by modules.custom[].icon.
        // Each entry is {name, d, w}: an SVG path in the same 24-unit viewBox
        // the built-in icons use, stroked with width w. Defining a name twice
        // replaces it (hot-reload friendly).
        c->iconCount = 0;
        int ic = jobjGet(js, t, theme, "icons");
        if (ic >= 0 && t[ic].type == JSMN_ARRAY) {
            int cnt = t[ic].size; if (cnt > MAX_USER_ICONS) cnt = MAX_USER_ICONS;
            int k = ic + 1;
            for (int i = 0; i < cnt; i++) {
                if (t[k].type == JSMN_OBJECT && c->iconCount < MAX_USER_ICONS) {
                    UserIcon *ui = &c->icons[c->iconCount];
                    memset(ui, 0, sizeof(*ui));
                    ui->name = jstrTok(js, t, jobjGet(js, t, k, "name"), NULL);
                    ui->d = jstrTok(js, t, jobjGet(js, t, k, "d"), NULL);
                    ui->w = jdoubleTok(js, t, jobjGet(js, t, k, "w"), 2.2);
                    if (ui->name && *ui->name && ui->d && *ui->d) c->iconCount++;
                    else { wideFree(&ui->name); wideFree(&ui->d); }
                }
                k += jtokSpan(t, k);
            }
        }
        jstrReplace(js, t, jobjGet(js, t, theme, "pinkDeep"), &c->pinkDeep);
        jstrReplace(js, t, jobjGet(js, t, theme, "divider"), &c->divider);
        jstrReplace(js, t, jobjGet(js, t, theme, "warn"), &c->warn);
        jstrReplace(js, t, jobjGet(js, t, theme, "pinkBg"), &c->pinkBg);
        jstrReplace(js, t, jobjGet(js, t, theme, "yellow"), &c->yellow);
        jstrReplace(js, t, jobjGet(js, t, theme, "good"), &c->good);
    }
    int modules = jobjGet(js, t, root, "modules");
    if (modules >= 0) {
        int m;
        m = jobjGet(js, t, modules, "gpu");      c->mGpu     = m < 0 ? 1 : jboolDefault(js, t, jobjGet(js, t, m, "enabled"), 1);
        m = jobjGet(js, t, modules, "cpu");      c->mCpu     = m < 0 ? 1 : jboolDefault(js, t, jobjGet(js, t, m, "enabled"), 1);
        if (m >= 0) c->cpuWarnAt = jintTok(js, t, jobjGet(js, t, m, "warnAt"), c->cpuWarnAt);
        m = jobjGet(js, t, modules, "cputemp");  c->mCpuTemp = m < 0 ? 1 : jboolDefault(js, t, jobjGet(js, t, m, "enabled"), 1);
        if (m >= 0) c->tempWarnAt = jintTok(js, t, jobjGet(js, t, m, "warnAt"), c->tempWarnAt);
        m = jobjGet(js, t, modules, "ram");      c->mRam     = m < 0 ? 1 : jboolDefault(js, t, jobjGet(js, t, m, "enabled"), 1);
        if (m >= 0) c->ramWarnAt = jintTok(js, t, jobjGet(js, t, m, "warnAt"), c->ramWarnAt);
        m = jobjGet(js, t, modules, "volume");   c->mVolume  = m < 0 ? 1 : jboolDefault(js, t, jobjGet(js, t, m, "enabled"), 1);
        m = jobjGet(js, t, modules, "battery");  c->mBattery = m < 0 ? 1 : jboolDefault(js, t, jobjGet(js, t, m, "enabled"), 1);
        m = jobjGet(js, t, modules, "clock");
        if (m >= 0) {
            c->mClock = jboolDefault(js, t, jobjGet(js, t, m, "enabled"), 1);
            int f = jobjGet(js, t, m, "format");
            if (f >= 0) jstrReplace(js, t, f, &c->clockFormat);
        }
        m = jobjGet(js, t, modules, "shortcut");
        if (m >= 0) {
            c->shortcutEnabled = jboolDefault(js, t, jobjGet(js, t, m, "enabled"), 0);
            c->shortcutLabel   = jstrTok(js, t, jobjGet(js, t, m, "label"), L"");
            c->shortcutCommand = jstrTok(js, t, jobjGet(js, t, m, "command"), L"");
        }
        m = jobjGet(js, t, modules, "pet");
        if (m >= 0) {
            c->petEnabled = jboolDefault(js, t, jobjGet(js, t, m, "enabled"), 0);
            c->petLabel   = jstrTok(js, t, jobjGet(js, t, m, "label"), L"");
            c->petExePath = jstrTok(js, t, jobjGet(js, t, m, "exePath"), L"");
        }
        int arr = jobjGet(js, t, modules, "custom");
        if (arr >= 0 && t[arr].type == JSMN_ARRAY) {
            int n = t[arr].size;
            if (n > MAX_CUSTOM) n = MAX_CUSTOM;
            int k = arr + 1;
            for (int j = 0; j < n; j++) {
                jsmntok_t *e = &t[k];
                int en = -1;
                if (e->type == JSMN_OBJECT) {
                    CustomChip *cc = &c->custom[c->customCount];
                    memset(cc, 0, sizeof(*cc));
                    cc->toggle = 0;
                    en = jobjGet(js, t, k, "enabled");   cc->enabled = jboolDefault(js, t, en, 1);
                    en = jobjGet(js, t, k, "toggle");    cc->toggle  = jboolDefault(js, t, en, 0);
                    cc->icon    = jstrTok(js, t, jobjGet(js, t, k, "icon"), L"");
                    cc->label   = jstrTok(js, t, jobjGet(js, t, k, "label"), L"");
                    cc->color   = jstrTok(js, t, jobjGet(js, t, k, "color"), L"");
                    cc->title   = jstrTok(js, t, jobjGet(js, t, k, "title"), NULL);
                    cc->command = jstrTok(js, t, jobjGet(js, t, k, "command"), L"");
                    // command-output chip: intervalMs > 0 polls the command and
                    // its stdout becomes the chip text; format wraps it and
                    // warnAbove/warnBelow colour it. All three are optional.
                    cc->intervalMs = (int)jintTok(js, t, jobjGet(js, t, k, "intervalMs"), 0);
                    if (cc->intervalMs < 0) cc->intervalMs = 0;
                    if (cc->intervalMs > 0 && cc->intervalMs < 1000) cc->intervalMs = 1000;
                    cc->format = jstrTok(js, t, jobjGet(js, t, k, "format"), NULL);
                    cc->warnAbove = jdoubleTok(js, t, jobjGet(js, t, k, "warnAbove"), -1);
                    cc->warnBelow = jdoubleTok(js, t, jobjGet(js, t, k, "warnBelow"), -1);
                    c->customCount++;
                }
                // advance k past this element
                k += jtokSpan(t, k);
            }
        }
    }
    int subs = jobjGet(js, t, root, "subs");
    if (subs >= 0 && t[subs].type == JSMN_OBJECT) {
        c->subsEnabled = jboolDefault(js, t, jobjGet(js, t, subs, "enabled"), 0);
        c->subsIntervalMin = jintTok(js, t, jobjGet(js, t, subs, "intervalMinutes"), c->subsIntervalMin);
        if (c->subsIntervalMin < 1) c->subsIntervalMin = 1;
        if (c->subsIntervalMin > 1440) c->subsIntervalMin = 1440;
        c->subsTimeoutMs = jintTok(js, t, jobjGet(js, t, subs, "fetchTimeoutMs"), c->subsTimeoutMs);
        if (c->subsTimeoutMs < 1000) c->subsTimeoutMs = 1000;
        if (c->subsTimeoutMs > 120000) c->subsTimeoutMs = 120000;
        // how long each plan stays on the gauge chip before rotating
        c->subsRotateSec = jintTok(js, t, jobjGet(js, t, subs, "rotateSec"), c->subsRotateSec);
        if (c->subsRotateSec < 5) c->subsRotateSec = 5;
        if (c->subsRotateSec > 3600) c->subsRotateSec = 3600;
        c->subsW = jintTok(js, t, jobjGet(js, t, subs, "width"), c->subsW);
        c->subsH = jintTok(js, t, jobjGet(js, t, subs, "height"), c->subsH);
        if (c->subsW < 280) c->subsW = 280;
        if (c->subsH < 180) c->subsH = 180;
    }
    // token stats surface: which cache file + which harness apps to count
    int toks = jobjGet(js, t, root, "tokens");
    if (toks >= 0 && t[toks].type == JSMN_OBJECT) {
        c->tokensEnabled = jboolDefault(js, t, jobjGet(js, t, toks, "enabled"), 1);
        // Estimate a turn whose provider reported no usage at all. A route that is
        // a local app or CLI driven through a bridge (CodeBuddy over workbuddy, the
        // MiMo desktop, the agy CLI) has no API to answer with a usage block, so
        // those turns arrive all-zero and are dropped. See tokEstimate in
        // p_tokens.c. ON by default: the cap is a chosen constant, not a
        // read-out of a real turn, so the number the bar publishes for
        // a bridged route is cap-driven rather than measured. Set it to
        // false if a hole you know about beats a coarse total.
        c->tokEstimate = jboolDefault(js, t, jobjGet(js, t, toks, "estimateMissingUsage"), 1);
        int est = jobjGet(js, t, toks, "estimate");
        c->tokEstIn  = jdoubleTok(js, t, jobjGet(js, t, est, "inputFactor"), 1.10);
        c->tokEstSat = jdoubleTok(js, t, jobjGet(js, t, est, "saturateTokens"), 160000.0);
        c->tokEstOut = jdoubleTok(js, t, jobjGet(js, t, est, "outputFactor"), 1.04);
        if (c->tokEstIn  <= 0) c->tokEstIn  = 1.10;      // a zero or inverted
        if (c->tokEstSat <= 0) c->tokEstSat = 160000.0;  // factor would make the
        if (c->tokEstOut <= 0) c->tokEstOut = 1.04;      // estimate useless
        // minutes -> seconds, clamped 1..60 MINUTES: the metrics tick is 1s, so this
        // is the tick count between token scans
        int rm = jintTok(js, t, jobjGet(js, t, toks, "rescanMinutes"), 1);
        if (rm < 1) rm = 1;
        if (rm > 60) rm = 60;
        c->tokensRescanSec = rm * 60;
        jstrReplace(js, t, jobjGet(js, t, toks, "cachePath"), &c->tokenCachePath);
        int af = jobjGet(js, t, toks, "appFilter");
        if (af >= 0 && t[af].type == JSMN_ARRAY) {
            int cnt = t[af].size; if (cnt > 16) cnt = 16;
            int k = af + 1;
            c->tokensAppCount = 0;
            for (int i = 0; i < cnt; i++) {
                if (t[k].type == JSMN_STRING) {
                    wchar_t *s = jdup(js, &t[k]);
                    if (s) {
                        lstrcpynW(c->tokensApps[c->tokensAppCount], s, 20);
                        c->tokensAppCount++;
                        wideFree(&s);
                    }
                }
                k += jtokSpan(t, k);
            }
        }
        // tokens.labels: { "pi": "pi-wsl" } - dashboard display names. The
        // aggregation keys stay raw (cursors, cache records, the app filter all
        // match on them); only the rendered row text is swapped.
        int lb = jobjGet(js, t, toks, "labels");
        c->tokLabelCount = 0; // re-parsed on every reload
        if (lb >= 0 && t[lb].type == JSMN_OBJECT) {
            int cnt = t[lb].size; if (cnt > 16) cnt = 16;
            int k = lb + 1;
            for (int i = 0; i < cnt; i++) {
                if (t[k].type == JSMN_STRING && t[k + 1].type == JSMN_STRING) {
                    wchar_t *key = jdup(js, &t[k]);
                    wchar_t *val = jdup(js, &t[k + 1]);
                    if (key && val) {
                        lstrcpynW(c->tokLabelKeys[c->tokLabelCount], key, 20);
                        lstrcpynW(c->tokLabelVals[c->tokLabelCount], val, 40);
                        c->tokLabelCount++;
                    }
                    wideFree(&key); wideFree(&val);
                }
                k += 1 + jtokSpan(t, k + 1); // key + whole value subtree
            }
        }
        // tokens.sources[]: EVERY session store the live scan reads, declared
        // by the user. An array of { app, path, enabled, recursive, fields }
        // entries, so a new harness needs a config line and nothing else.
        int srcs = jobjGet(js, t, toks, "sources");
        if (srcs >= 0 && t[srcs].type == JSMN_ARRAY) {
            int n2 = t[srcs].size;
            if (n2 > MAX_TOK_SRC) n2 = MAX_TOK_SRC;
            int k = srcs + 1;
            for (int j = 0; j < n2 && c->tokSrcCount < MAX_TOK_SRC; j++) {
                if (t[k].type == JSMN_OBJECT) {
                    TokSource *ts = &c->tokSrc[c->tokSrcCount];
                    memset(ts, 0, sizeof(*ts));
                    ts->enabled = jboolDefault(js, t, jobjGet(js, t, k, "enabled"), 1);
                    ts->sessionsDir = jstrTok(js, t, jobjGet(js, t, k, "path"), NULL);
                    ts->fileName = jstrTok(js, t, jobjGet(js, t, k, "fileName"), NULL);
                    if (ts->fileName && !*ts->fileName) wideFree(&ts->fileName);   // "" = no filter
                    // app: explicit, else the dot-directory above the store
                    // (~/.pi/agent/sessions -> "pi"). It is the aggregation key
                    // and the tokens.labels lookup key.
                    wchar_t *app = jstrTok(js, t, jobjGet(js, t, k, "app"), NULL);
                    tokAppSet(ts, app);
                    wideFree(&app);
                    if (tokSourceFinish(ts, js, t, k)) c->tokSrcCount++;
                }
                // advance k past this element
                k += jtokSpan(t, k);
            }
        } else if (srcs >= 0 && t[srcs].type == JSMN_OBJECT) {
            // pre-array configs wrote sources as an OBJECT keyed by app
            // ({"pi": {"sessionsDir": ...}}). Without this branch such a
            // config yields zero sources with no word, so the chip and the
            // dashboard silently keep serving the stale cache seed. Convert it:
            // the key becomes the app, sessionsDir the store, enabled carries
            // over. Entries without a sessionsDir (the old zcode/opencode
            // sqlite stores) are skipped exactly as they always were.
            writeLogA("[wizbar] tokens: sources uses the legacy object form - "
                      "converting to the array form; update config.json");
            int k = srcs + 1;
            for (int j = 0; j < t[srcs].size && c->tokSrcCount < MAX_TOK_SRC; j++) {
                // object children are key+value PAIRS
                if (t[k].type == JSMN_STRING && t[k+1].type == JSMN_OBJECT) {
                    TokSource *ts = &c->tokSrc[c->tokSrcCount];
                    memset(ts, 0, sizeof(*ts));
                    ts->enabled = jboolDefault(js, t, jobjGet(js, t, k+1, "enabled"), 1);
                    ts->sessionsDir = jstrTok(js, t, jobjGet(js, t, k+1, "sessionsDir"), NULL);
                    wchar_t *app = jstrTok(js, t, k, NULL); // the key is the app
                    tokAppSet(ts, app);
                    wideFree(&app);
                    if (tokSourceFinish(ts, js, t, k+1)) c->tokSrcCount++;
                }
                k += 1 + jtokSpan(t, k+1); // key + whole value subtree
            }
        }
    }
    // dashboard popup size
    int dash = jobjGet(js, t, root, "dashboard");
    if (dash >= 0 && t[dash].type == JSMN_OBJECT) {
        c->dashW = jintTok(js, t, jobjGet(js, t, dash, "width"), c->dashW);
        c->dashH = jintTok(js, t, jobjGet(js, t, dash, "height"), c->dashH);
        if (c->dashW < 360) c->dashW = 360;
        if (c->dashH < 240) c->dashH = 240;
    }
    int arr = subs >= 0 ? jobjGet(js, t, subs, "providers") : -1;
    if (arr >= 0 && t[arr].type == JSMN_ARRAY) {
        int n2 = t[arr].size;
        if (n2 > MAX_SUBS) n2 = MAX_SUBS;
        int k = arr + 1;
        for (int j = 0; j < n2; j++) {
            jsmntok_t *e = &t[k];
            if (e->type == JSMN_OBJECT && c->subsProviderCount < MAX_SUBS) {
                SubsProvider *sp = &c->subsProviders[c->subsProviderCount];
                memset(sp, 0, sizeof(*sp));
                int en = jobjGet(js, t, k, "enabled"); sp->enabled = jboolDefault(js, t, en, 1);
                wchar_t *ty = jstrTok(js, t, jobjGet(js, t, k, "type"), L"chatgpt");
                sp->type = (ty && lstrcmpiW(ty, L"zai") == 0) ? 1
                         : (ty && lstrcmpiW(ty, L"antigravity") == 0) ? 2
                         : (ty && lstrcmpiW(ty, L"generic") == 0) ? 3 : 0;
                // an absent type falls back to chatgpt by design, but a
                // MISSPELLED one must say so: otherwise a typo silently
                // reads another provider's quota (the chatgpt fetch)
                if (ty && *ty && sp->type == 0 && lstrcmpiW(ty, L"chatgpt") != 0) {
                    char tw[160];
                    snprintf(tw, sizeof(tw), "[wizbar] subs: unknown provider type \"%ls\" - using chatgpt", ty);
                    writeLogA(tw);
                }
                wideFree(&ty);
                sp->label        = jstrTok(js, t, jobjGet(js, t, k, "label"), L"");
                sp->authPath     = jstrTok(js, t, jobjGet(js, t, k, "authPath"), L"");
                sp->clientId     = jstrTok(js, t, jobjGet(js, t, k, "clientId"), L"");
                sp->clientSecret = jstrTok(js, t, jobjGet(js, t, k, "clientSecret"), L"");
                sp->configPath   = jstrTok(js, t, jobjGet(js, t, k, "configPath"), L"");
                sp->vscdbPath    = jstrTok(js, t, jobjGet(js, t, k, "vscdbPath"), L"");
                sp->providerName = jstrTok(js, t, jobjGet(js, t, k, "provider"), L"");
                sp->planName     = jstrTok(js, t, jobjGet(js, t, k, "plan"), L"");
                if (sp->type == 3) genParse(sp, js, t, k);
                c->subsProviderCount++;
            }
            // advance k past this element
            k += jtokSpan(t, k);
        }
    }
    int term = jobjGet(js, t, root, "terminal");
    if (term >= 0) {
        c->terminalClassName = jstrTok(js, t, jobjGet(js, t, term, "className"), L"");
        c->terminalTitle = jstrTok(js, t, jobjGet(js, t, term, "title"), L"");
    }
    int general = jobjGet(js, t, root, "general");
    if (general >= 0) {
        c->showTray = jboolDefault(js, t, jobjGet(js, t, general, "showTray"), 1);
        c->autoStart = jboolDefault(js, t, jobjGet(js, t, general, "autoStart"), 1);
        c->debug = jboolDefault(js, t, jobjGet(js, t, general, "debug"), 0);
        c->checkUpdates = jboolDefault(js, t, jobjGet(js, t, general, "checkUpdates"), 0);
    }
}
