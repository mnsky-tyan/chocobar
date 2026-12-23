// slint/src/c_bridge.c - minimal UTF-8 bridge over the shared Chocobar C core.
//
// Keeps wchar_t conversions on the C side using the core's own
// WideCharToMultiByte / MultiByteToWideChar implementation (macos/src/adapter.m
// on POSIX), so Rust never deals with platform wchar_t width differences.

#include <stddef.h>
#include <stdio.h>
#include <string.h>

#include "chocobar_core.h"
#include "version.h"
#include "svg_geometry.h"

#ifdef __linux__
#include "linux_metrics.h"
#include "geomdbus.h"
#include "selfheal.h"

static const char *g_geomScript =
#include "geomwatch.js.inc"
;

const char *cbBridgeGeomScript(void) {
    return g_geomScript;
}

int cbBridgeKwinSelfHeal(void) {
    return cbKwinSelfHeal();
}

void cbBridgeMetricsPrime(void) {
    linuxMetricsPrime();
}

void cbBridgeMetricsPoll(LinuxMetrics *out) {
    if (out) linuxMetricsPoll(out);
}

int cbBridgePetRunning(const char *path) {
    return petProcessRunning(path);
}

int cbBridgePetStop(const char *path) {
    return petProcessStop(path);
}

int cbBridgePetUsable(const char *path) {
    return petPathUsable(path);
}
#endif

// Core accessors declared in native/src/p_agg.c and p_subs.c
extern void cbCoreInit(void);
extern void cbTokensInit(void);
extern int cbLoadConfig(const wchar_t *path);
extern long long cbScanTokens(void);
extern long long cbTokToday(void);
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
extern const wchar_t *cbCfgWarn(void);
extern const wchar_t *cbCfgGood(void);
extern const wchar_t *cbCfgYellow(void);
extern const wchar_t *cbCfgDivider(void);
extern const wchar_t *cbCfgIconColor(void);
extern const wchar_t *cbCfgPetLabel(void);
extern const wchar_t *cbCfgPetPath(void);
extern const wchar_t *cbCfgTermClass(void);
extern const wchar_t *cbCfgTermTitle(void);
extern int cbSubsEnabled(void);
extern void cbSubsStart(void);
extern void cbSubsSetRotateSec(int sec);
extern int cbSubsChipRem(void);
extern int cbSubsChipStale(void);
extern int cbSubsChipRotated(wchar_t *txt, int cb, wchar_t *tip, int tipCb);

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

const char *cbBridgeVersion(void) {
    return CB_VER_STR;
}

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
        default: break;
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
