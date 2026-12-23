// slint/src/c_bridge.c - minimal UTF-8 bridge over the shared Chocobar C core.
//
// Keeps wchar_t conversions on the C side using the core's own
// WideCharToMultiByte / MultiByteToWideChar implementation (macos/src/adapter.m
// on POSIX), so Rust never deals with platform wchar_t width differences or
// SubsWin struct-layout drift.

#include <stddef.h>
#include <stdio.h>
#include <string.h>
#include <time.h>

#ifdef _WIN32
#include <windows.h>
#else
#include "chocobar_core.h"
#endif
#include "version.h"
#include "svg_geometry.h"
#include "subs_types.h"

#ifdef __linux__
#include "linux_metrics.h"
#include "geomdbus.h"
#include "selfheal.h"

static const char *g_geomScript =
#include "geomwatch.js.inc"
;

const char *cbBridgeGeomScript(void) { return g_geomScript; }
int cbBridgeKwinSelfHeal(void) { return cbKwinSelfHeal(); }
void cbBridgeMetricsPrime(void) { linuxMetricsPrime(); }
void cbBridgeMetricsPoll(LinuxMetrics *out) { if (out) linuxMetricsPoll(out); }
int cbBridgePetRunning(const char *path) { return petProcessRunning(path); }
int cbBridgePetStop(const char *path) { return petProcessStop(path); }
int cbBridgePetUsable(const char *path) { return petPathUsable(path); }
#endif

#ifdef __APPLE__
typedef struct {
    double cpu;
    double ram;
    double temp_c;
    int volume;
    int batt_pct;
    int batt_ac;
    int batt_valid;
    double gpu;
    int pet_running;
    long long clock_now;
} MacBridgeMetrics;

extern void macMetricsPrime(void);
extern void macMetricsPoll(MacBridgeMetrics *out);
extern int macPetRunning(const char *path);
extern int macPetStop(const char *path);
extern int macPetUsable(const char *path);

void cbBridgeMetricsPrime(void) { macMetricsPrime(); }
void cbBridgeMetricsPoll(MacBridgeMetrics *out) { if (out) macMetricsPoll(out); }
int cbBridgePetRunning(const char *path) { return macPetRunning(path); }
int cbBridgePetStop(const char *path) { return macPetStop(path); }
int cbBridgePetUsable(const char *path) { return macPetUsable(path); }
#endif

// Core accessors declared in native/src/p_agg.c and p_subs.c
extern void cbCoreInit(void);
extern void cbTokensInit(void);
extern int cbLoadConfig(const wchar_t *path);
extern long long cbScanTokens(void);
extern long long cbTokToday(void);
extern long long cbTokWeek(void);
extern long long cbTokMonth(void);
extern long long cbTokAll(void);
extern unsigned long long cbTokDataVersion(void);
extern int cbCfgTokensEnabled(void);
extern int cbCfgRescanSec(void);
extern int cbCfgHeight(void);
extern int cbCfgGap(void);
extern int cbCfgFontSize(void);
extern int cbCfgAlign(void);
extern int cbCfgBarRadius(void);
extern int cbCfgBgAlpha(void);
extern int cbCfgIconOpacity(void);
extern int cbCfgDashW(void);
extern int cbCfgDashH(void);
extern int cbCfgSubsW(void);
extern int cbCfgSubsH(void);
extern int cbCfgModCpu(void);
extern int cbCfgModRam(void);
extern int cbCfgModTemp(void);
extern int cbCfgModVol(void);
extern int cbCfgModBatt(void);
extern int cbCfgModClock(void);
extern int cbCfgModGpu(void);
extern int cbCfgPetEnabled(void);
extern int cbCfgCpuWarnAt(void);
extern int cbCfgRamWarnAt(void);
extern int cbCfgTempWarnAt(void);
extern int cbCfgSubsRotateSec(void);
extern int cbCfgFollow(void);
extern int cbCfgHasX(void);
extern int cbCfgX(void);
extern int cbCfgHasY(void);
extern int cbCfgY(void);
extern int cbCfgWidth(void);
extern int cbCfgDebug(void);
extern const wchar_t *cbCfgTint(void);
extern const wchar_t *cbCfgFontFamily(void);
extern const wchar_t *cbCfgClockFormat(void);
extern const wchar_t *cbCfgFg(void);
extern const wchar_t *cbCfgFgDim(void);
extern const wchar_t *cbCfgPink(void);
extern const wchar_t *cbCfgPinkDeep(void);
extern const wchar_t *cbCfgPinkBg(void);
extern const wchar_t *cbCfgWarn(void);
extern const wchar_t *cbCfgGood(void);
extern const wchar_t *cbCfgYellow(void);
extern const wchar_t *cbCfgDivider(void);
extern const wchar_t *cbCfgIconColor(void);
extern const wchar_t *cbCfgHeat(int i);
extern const wchar_t *cbCfgPetLabel(void);
extern const wchar_t *cbCfgPetPath(void);
extern const wchar_t *cbCfgTermClass(void);
extern const wchar_t *cbCfgTermTitle(void);
extern const wchar_t *cbCfgShortcutLabel(void);
extern const wchar_t *cbCfgShortcutCommand(void);
extern const wchar_t *cbCfgCustomStrW(int i, int field);
extern const wchar_t *cbCfgUserIconNameW(int i);
extern const wchar_t *cbCfgUserIconDW(int i);
extern double cbCfgUserIconW(int i);
extern int cbBridgeUpdNoteW(wchar_t *out, int cb);
extern int cbBridgeTokAppLabelW(int i, wchar_t *out, int cb);

extern int cbSubsEnabled(void);
extern void cbSubsStart(void);
extern void cbSubsSetRotateSec(int sec);
extern int cbSubsChipRem(void);
extern int cbSubsChipStale(void);
extern int cbSubsChipRotated(wchar_t *txt, int cb, wchar_t *tip, int tipCb);
extern int cbSubsProviderCount(void);
extern int cbSubsProvEnabled(int i);
extern void cbSubsProvLabel(int i, wchar_t *out, int cb);
extern void cbSubsProvPlan(int i, wchar_t *out, int cb);
extern int cbSubsProvWins(int i, SubsWin *out, int max);
extern long long cbSubsFetchedEpochMs(void);
extern void cbSubsRefetchNow(void);
extern void cbSubsFmtNum(long long n, wchar_t *out, int cb);

static int wideToUtf8(const wchar_t *w, char *out, int cap) {
    if (!out || cap <= 0) return 0;
    out[0] = '\0';
    if (!w || !*w) return 0;
    int n = WideCharToMultiByte(65001, 0, w, -1, out, cap, NULL, NULL);
    if (n <= 0) {
        out[0] = '\0';
        return 0;
    }
    return n - 1;
}

const char *cbBridgeVersion(void) { return CB_VER_STR; }

int cbBridgeLoadConfigUtf8(const char *path) {
    if (!path || !*path) return 0;
    wchar_t wide[1024];
    int wl = MultiByteToWideChar(65001, 0, path, -1, wide, 1024);
    if (wl <= 0) return 0;
    return cbLoadConfig(wide);
}

int cbBridgeCfgStr(int key, char *out, int cap) {
    const wchar_t *w = NULL;
    switch (key) {
        case 0: w = cbCfgTint(); break;
        case 1: w = cbCfgFontFamily(); break;
        case 2: w = cbCfgClockFormat(); break;
        case 3: w = cbCfgFg(); break;
        case 4: w = cbCfgFgDim(); break;
        case 5: w = cbCfgPink(); break;
        case 6: w = cbCfgPinkDeep(); break;
        case 7: w = cbCfgWarn(); break;
        case 8: w = cbCfgGood(); break;
        case 9: w = cbCfgYellow(); break;
        case 10: w = cbCfgDivider(); break;
        case 11: w = cbCfgIconColor(); break;
        case 12: w = cbCfgPetLabel(); break;
        case 13: w = cbCfgPetPath(); break;
        case 14: w = cbCfgTermClass(); break;
        case 15: w = cbCfgTermTitle(); break;
        case 16: w = cbCfgPinkBg(); break;
        case 17: w = cbCfgHeat(0); break;
        case 18: w = cbCfgHeat(1); break;
        case 19: w = cbCfgHeat(2); break;
        case 20: w = cbCfgHeat(3); break;
        case 21: w = cbCfgHeat(4); break;
        case 22: w = cbCfgShortcutLabel(); break;
        case 23: w = cbCfgShortcutCommand(); break;
        default: break;
    }
    return wideToUtf8(w, out, cap);
}

int cbBridgeCfgCustomStr(int i, int field, char *out, int cap) {
    return wideToUtf8(cbCfgCustomStrW(i, field), out, cap);
}

int cbBridgeCfgUserIcon(int i, char *name, int nameCap, char *d, int dCap, double *w) {
    if (w) *w = cbCfgUserIconW(i);
    int n = wideToUtf8(cbCfgUserIconNameW(i), name, nameCap);
    wideToUtf8(cbCfgUserIconDW(i), d, dCap);
    return n;
}

int cbBridgeUpdNote(char *out, int cap) {
    wchar_t w[256];
    w[0] = 0;
    if (!cbBridgeUpdNoteW(w, 256)) {
        if (out && cap > 0) out[0] = '\0';
        return 0;
    }
    return wideToUtf8(w, out, cap);
}

int cbBridgeTokAppLabel(int i, char *out, int cap) {
    wchar_t w[64];
    w[0] = 0;
    if (!cbBridgeTokAppLabelW(i, w, 64)) {
        if (out && cap > 0) out[0] = '\0';
        return 0;
    }
    return wideToUtf8(w, out, cap);
}

int cbBridgeSubsChip(char *txt, int txtCap, char *tip, int tipCap) {
    wchar_t wt[32];
    wchar_t wtip[128];
    wt[0] = 0;
    wtip[0] = 0;
    int rem = cbSubsChipRotated(wt, 32, wtip, 128);
    wideToUtf8(wt, txt, txtCap);
    wideToUtf8(wtip, tip, tipCap);
    return rem;
}

int cbBridgeSubsProvLabel(int i, char *out, int cap) {
    wchar_t w[64];
    w[0] = 0;
    cbSubsProvLabel(i, w, 64);
    return wideToUtf8(w, out, cap);
}

int cbBridgeSubsProvPlan(int i, char *out, int cap) {
    wchar_t w[64];
    w[0] = 0;
    cbSubsProvPlan(i, w, 64);
    return wideToUtf8(w, out, cap);
}

typedef struct {
    char label[64];
    int pct;
    int rem;
    int used;
    int total;
    long long resetAt;
} BridgeSubsWin;

// Negative return encodes stale data with |ret| = window count, matching cbSubsProvWins.
int cbBridgeSubsProvWins(int i, BridgeSubsWin *out, int maxWins) {
    if (!out || maxWins <= 0) return 0;
    SubsWin tmp[32];
    int cap = maxWins < 32 ? maxWins : 32;
    int n = cbSubsProvWins(i, tmp, cap);
    int stale = n < 0;
    int count = stale ? -n : n;
    for (int k = 0; k < count; k++) {
        wideToUtf8(tmp[k].label, out[k].label, (int)sizeof(out[k].label));
        out[k].pct = tmp[k].pct;
        out[k].rem = tmp[k].rem;
        out[k].used = tmp[k].used;
        out[k].total = tmp[k].total;
        out[k].resetAt = tmp[k].resetAt;
    }
    return stale ? -count : count;
}

int cbBridgeSubsFmtNum(long long n, char *out, int cap) {
    wchar_t w[32];
    w[0] = 0;
    cbSubsFmtNum(n, w, 32);
    return wideToUtf8(w, out, cap);
}

// Cross-platform calendar breakdown: out = [year, month0, mday, wday, hour, min, sec].
void cbBridgeLocalTime(long long epochSec, int isUtc, int out[7]) {
    time_t t = (time_t)epochSec;
    struct tm tm;
    memset(&tm, 0, sizeof(tm));
#ifdef _WIN32
    if (isUtc) gmtime_s(&tm, &t);
    else localtime_s(&tm, &t);
#else
    if (isUtc) gmtime_r(&t, &tm);
    else localtime_r(&t, &tm);
#endif
    out[0] = tm.tm_year + 1900;
    out[1] = tm.tm_mon;
    out[2] = tm.tm_mday;
    out[3] = tm.tm_wday;
    out[4] = tm.tm_hour;
    out[5] = tm.tm_min;
    out[6] = tm.tm_sec;
}

long long cbBridgeNowSec(void) {
    return (long long)time(NULL);
}
