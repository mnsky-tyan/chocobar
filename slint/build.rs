use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// Portable core parts (Linux / macOS). Order must stay a subsequence of native/build.sh PARTS.
const CORE_PARTS_PORTABLE: &[&str] = &[
    "native/src/chocobar.c",
    "native/src/p_utils.c",
    "native/src/p_svg.c",
    "native/src/p_subs.c",
    "native/src/p_tokens.c",
    "native/src/p_agg.c",
];

/// Windows core parts: adds p_metrics.c for real Win32 CPU/GPU/RAM/temp/vol/battery/pet.
const CORE_PARTS_WINDOWS: &[&str] = &[
    "native/src/chocobar.c",
    "native/src/p_utils.c",
    "native/src/p_svg.c",
    "native/src/p_metrics.c",
    "native/src/p_subs.c",
    "native/src/p_tokens.c",
    "native/src/p_agg.c",
];

fn verify_parts_subsequence(repo_root: &Path, parts: &[&str]) {
    let native_build = fs::read_to_string(repo_root.join("native/build.sh"))
        .expect("read native/build.sh for PARTS drift guard");
    let mut in_parts = false;
    let mut native_parts = Vec::new();
    for line in native_build.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("PARTS=(") {
            in_parts = true;
            continue;
        }
        if in_parts {
            if trimmed == ")" {
                break;
            }
            if trimmed.starts_with("src/") && trimmed.ends_with(".c") {
                native_parts.push(format!("native/{trimmed}"));
            }
        }
    }

    let mut prev: isize = -1;
    for part in parts {
        let idx = native_parts
            .iter()
            .position(|p| p == part)
            .unwrap_or_else(|| panic!("FATAL: {part} is not in native/build.sh PARTS"));
        assert!(
            idx as isize > prev,
            "FATAL: {part} is out of order relative to native/build.sh PARTS"
        );
        prev = idx as isize;
    }
}

fn read_lf(path: &Path, label: &str) -> String {
    fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("read {label}: {e}"))
        .replace("\r\n", "\n")
}

fn assemble_core_tu(repo_root: &Path, out_path: &Path, target_os: &str) {
    let parts = if target_os == "windows" {
        CORE_PARTS_WINDOWS
    } else {
        CORE_PARTS_PORTABLE
    };
    verify_parts_subsequence(repo_root, parts);

    let base = read_lf(
        &repo_root.join("native/src/chocobar.c"),
        "native/src/chocobar.c",
    );
    let utils = read_lf(
        &repo_root.join("native/src/p_utils.c"),
        "native/src/p_utils.c",
    );
    let marker = "// --------------------------------------------------------------- config ----";
    assert!(
        base.contains(marker),
        "config marker not found in native/src/chocobar.c"
    );

    let mut full = base.replacen(marker, &format!("{utils}\n{marker}"), 1);
    for part in parts.iter().skip(2) {
        let text = read_lf(&repo_root.join(part), part);
        full.push('\n');
        full.push_str(&text);
    }

    if target_os == "windows" {
        // Keep real Win32 headers and WinHTTP (never pull in libcurl on Windows).
        // Guard only the three CHOCOBAR_PORTABLE curl blocks inside p_subs.c.
        full = full.replacen(
            "#ifndef CHOCOBAR_PORTABLE\nstatic void writeLogA(const char *s); // p_ui\n#endif",
            "static void writeLogA(const char *s) { (void)s; }",
            1,
        );
        full = full.replace(
            "#ifdef CHOCOBAR_PORTABLE\n#include <curl/curl.h>",
            "#if defined(CHOCOBAR_PORTABLE) && !defined(_WIN32)\n#include <curl/curl.h>",
        );
        full = full.replace(
            "#ifdef CHOCOBAR_PORTABLE\n// Grow-on-demand response buffer for the curl write callback:",
            "#if defined(CHOCOBAR_PORTABLE) && !defined(_WIN32)\n// Grow-on-demand response buffer for the curl write callback:",
        );
        full = full.replace(
            "    *outStatus = 0; *outLen = 0;\n#ifdef CHOCOBAR_PORTABLE\n    // libcurl: one request per easy handle.",
            "    *outStatus = 0; *outLen = 0;\n#if defined(CHOCOBAR_PORTABLE) && !defined(_WIN32)\n    // libcurl: one request per easy handle.",
        );
        // Expose static p_metrics.c pollers through the same cbBridge* names Linux uses.
        full.push_str(
            r#"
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
} WinBridgeMetrics;

void cbBridgeMetricsPrime(void) {
    pollCpu();
    gpuInit();
    volumeInit();
}

void cbBridgeMetricsPoll(WinBridgeMetrics *out) {
    if (!out) return;
    pollCpu();
    pollRam();
    pollBattery();
    pollVolume();
    pollGpu();
    pollHwinfoSm();
    pollHwinfoSm2();
    out->cpu = g_cpuHave ? g_m.cpu : -1.0;
    out->ram = g_m.ram;
    out->temp_c = g_m.tempOk ? g_m.tempC : -1.0;
    out->volume = g_m.volume;
    out->batt_pct = g_m.battPct;
    out->batt_ac = g_m.battAc;
    out->batt_valid = g_m.battValid;
    out->gpu = g_m.gpu;
    out->pet_running = (g_cfg.petEnabled && g_cfg.petExePath && *g_cfg.petExePath)
        ? petRunning(g_cfg.petExePath)
        : 0;
    out->clock_now = (long long)time(NULL);
}

int cbBridgePetUsable(const char *path) {
    return (path && *path) ? 1 : 0;
}

int cbBridgePetRunning(const char *path) {
    if (!path || !*path) return 0;
    wchar_t w[MAX_PATH];
    int n = MultiByteToWideChar(CP_UTF8, 0, path, -1, w, MAX_PATH);
    return (n > 0) ? petRunning(w) : 0;
}

int cbBridgePetStop(const char *path) {
    if (!path || !*path) return 0;
    wchar_t w[MAX_PATH];
    int n = MultiByteToWideChar(CP_UTF8, 0, path, -1, w, MAX_PATH);
    if (n <= 0) return 0;
    wchar_t base[MAX_PATH];
    lstrcpynW(base, pathBaseName(w), MAX_PATH);
    HANDLE snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    if (snap == INVALID_HANDLE_VALUE) return 0;
    PROCESSENTRY32W pe;
    pe.dwSize = sizeof(pe);
    int stopped = 0;
    if (Process32FirstW(snap, &pe)) {
        do {
            if (lstrcmpiW(pe.szExeFile, base) == 0) {
                HANDLE hp = OpenProcess(PROCESS_TERMINATE, FALSE, pe.th32ProcessID);
                if (hp) {
                    if (TerminateProcess(hp, 0)) stopped = 1;
                    CloseHandle(hp);
                }
            }
        } while (Process32NextW(snap, &pe));
    }
    CloseHandle(snap);
    return stopped;
}
"#,
        );
    } else {
        for hdr in [
            "<initguid.h>",
            "<windows.h>",
            "<windowsx.h>",
            "<dwmapi.h>",
            "<pdh.h>",
            "<shellapi.h>",
            "<mmdeviceapi.h>",
            "<endpointvolume.h>",
            "<tlhelp32.h>",
            "<winhttp.h>",
            "<winsock2.h>",
            "<iphlpapi.h>",
            "<ws2tcpip.h>",
        ] {
            full = full.replace(&format!("#include {hdr}"), "#include \"chocobar_core.h\"");
        }
        full = full.replacen(
            "#include <stdio.h>",
            "#include \"chocobar_core.h\"\n#include <stdio.h>\n#include <stdlib.h>\n#include <string.h>",
            1,
        );
    }

    full.push_str(
        r#"
// Cross-platform extended config + update-check accessors appended inside core_tu.c
// so native/ stays untouched on feat/slint-poc.
int cbCfgShortcutEnabled(void) { return g_cfg.shortcutEnabled; }
const wchar_t *cbCfgShortcutLabel(void) { return g_cfg.shortcutLabel ? g_cfg.shortcutLabel : L""; }
const wchar_t *cbCfgShortcutCommand(void) { return g_cfg.shortcutCommand ? g_cfg.shortcutCommand : L""; }
int cbCfgShowTray(void) { return g_cfg.showTray; }
int cbCfgCheckUpdates(void) { return g_cfg.checkUpdates; }
int cbCfgCustomCount(void) { return g_cfg.customCount > MAX_CUSTOM ? MAX_CUSTOM : g_cfg.customCount; }
int cbCfgCustomEnabled(int i) { return (i >= 0 && i < g_cfg.customCount) ? g_cfg.custom[i].enabled : 0; }
int cbCfgCustomToggle(int i) { return (i >= 0 && i < g_cfg.customCount) ? g_cfg.custom[i].toggle : 0; }
int cbCfgCustomIntervalMs(int i) { return (i >= 0 && i < g_cfg.customCount) ? g_cfg.custom[i].intervalMs : 0; }
double cbCfgCustomWarnAbove(int i) { return (i >= 0 && i < g_cfg.customCount) ? g_cfg.custom[i].warnAbove : -1.0; }
double cbCfgCustomWarnBelow(int i) { return (i >= 0 && i < g_cfg.customCount) ? g_cfg.custom[i].warnBelow : -1.0; }
const wchar_t *cbCfgCustomStrW(int i, int field) {
    if (i < 0 || i >= g_cfg.customCount) return L"";
    const CustomChip *cc = &g_cfg.custom[i];
    switch (field) {
        case 0: return cc->icon ? cc->icon : L"";
        case 1: return cc->label ? cc->label : L"";
        case 2: return cc->color ? cc->color : L"";
        case 3: return cc->title ? cc->title : L"";
        case 4: return cc->command ? cc->command : L"";
        case 5: return cc->format ? cc->format : L"";
        default: return L"";
    }
}
int cbCfgUserIconCount(void) { return g_cfg.iconCount > MAX_USER_ICONS ? MAX_USER_ICONS : g_cfg.iconCount; }
const wchar_t *cbCfgUserIconNameW(int i) { return (i >= 0 && i < g_cfg.iconCount && g_cfg.icons[i].name) ? g_cfg.icons[i].name : L""; }
const wchar_t *cbCfgUserIconDW(int i) { return (i >= 0 && i < g_cfg.iconCount && g_cfg.icons[i].d) ? g_cfg.icons[i].d : L""; }
double cbCfgUserIconW(int i) { return (i >= 0 && i < g_cfg.iconCount) ? g_cfg.icons[i].w : 2.2; }
void cbBridgeUpdStart(void) { updCheckStart(); }
int cbBridgeUpdNoteW(wchar_t *out, int cb) { return updNote(out, cb); }
int cbBridgeTokAppLabelW(int i, wchar_t *out, int cb) {
    if (!out || cb <= 0) return 0;
    out[0] = 0;
    if (i < 0 || i >= g_appCount) return 0;
    appLabelW(i, out, cb);
    return 1;
}
"#,
    );

    fs::write(out_path, full).expect("write assembled core_tu.c");
}

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let repo_root = manifest_dir.parent().expect("slint/ sits inside repo root");
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());

    println!("cargo:rerun-if-changed=ui/app.slint");
    println!("cargo:rerun-if-changed=ui/bar.slint");
    println!("cargo:rerun-if-changed=ui/menu.slint");
    println!("cargo:rerun-if-changed=ui/dash.slint");
    println!("cargo:rerun-if-changed=ui/subs.slint");
    println!("cargo:rerun-if-changed=ui/tooltip.slint");
    println!("cargo:rerun-if-changed=src/platform/macos_host.m");
    println!("cargo:rerun-if-changed=src/platform/macos_metrics.m");
    println!("cargo:rerun-if-changed=assets/ComicNeue-Regular.otf");
    println!("cargo:rerun-if-changed=assets/ComicNeue-Bold.otf");
    println!("cargo:rerun-if-changed=src/c_bridge.c");
    println!("cargo:rerun-if-changed=../native/build.sh");
    for part in CORE_PARTS_WINDOWS {
        println!("cargo:rerun-if-changed=../{part}");
    }
    println!("cargo:rerun-if-changed=../native/src/chocobar_core.h");
    println!("cargo:rerun-if-changed=../native/src/svg_geometry.h");
    println!("cargo:rerun-if-changed=../native/src/subs_types.h");
    println!("cargo:rerun-if-changed=../native/src/version.h");
    println!("cargo:rerun-if-changed=../macos/src/adapter.m");
    println!("cargo:rerun-if-changed=../linux/src/p_metrics_linux.c");
    println!("cargo:rerun-if-changed=../linux/src/geomdbus.c");
    println!("cargo:rerun-if-changed=../linux/src/selfheal.c");
    println!("cargo:rerun-if-changed=../linux/src/geomwatch.js.inc");

    let slint_cfg = slint_build::CompilerConfiguration::new().with_style("fluent-light".into());
    slint_build::compile_with_config("ui/app.slint", slint_cfg).expect("compile ui/app.slint");

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let is_msvc = target_env == "msvc";
    let core_tu = out_dir.join("core_tu.c");
    assemble_core_tu(repo_root, &core_tu, &target_os);

    let mut core_cc = cc::Build::new();
    core_cc
        .file(&core_tu)
        .define("CHOCOBAR_PORTABLE", Some("1"))
        .include(repo_root.join("native/src"))
        .include(repo_root.join("native/vendor"))
        .include(repo_root.join("linux/src"));
    if is_msvc {
        core_cc
            .flag("/std:c11")
            .define("_CRT_SECURE_NO_WARNINGS", Some("1"));
    } else {
        core_cc
            .flag_if_supported("-Wall")
            .flag_if_supported("-Wextra")
            .flag_if_supported("-Wno-unused-parameter")
            .flag_if_supported("-Wno-unused-function")
            .flag_if_supported("-Wno-unused-variable");
    }
    if target_os == "windows" {
        core_cc
            .define("UNICODE", Some("1"))
            .define("_UNICODE", Some("1"));
    }
    core_cc.compile("chocobar_core");

    let mut bridge_cc = cc::Build::new();
    bridge_cc
        .file(manifest_dir.join("src/c_bridge.c"))
        .define("CHOCOBAR_PORTABLE", Some("1"))
        .include(repo_root.join("native/src"))
        .include(repo_root.join("native/vendor"))
        .include(repo_root.join("linux/src"));
    if is_msvc {
        bridge_cc
            .flag("/std:c11")
            .define("_CRT_SECURE_NO_WARNINGS", Some("1"));
    } else {
        bridge_cc
            .flag_if_supported("-Wall")
            .flag_if_supported("-Wextra")
            .flag_if_supported("-Wno-unused-parameter");
    }

    if target_os == "linux" {
        let mut adapter_cc = cc::Build::new();
        adapter_cc
            .file(repo_root.join("macos/src/adapter.m"))
            .flag("-x")
            .flag("c")
            .define("CHOCOBAR_PORTABLE", Some("1"))
            .include(repo_root.join("native/src"))
            .include(repo_root.join("native/vendor"))
            .include(repo_root.join("linux/src"))
            .flag_if_supported("-Wall")
            .flag_if_supported("-Wno-unused-parameter")
            .compile("chocobar_adapter");

        bridge_cc
            .file(repo_root.join("linux/src/p_metrics_linux.c"))
            .file(repo_root.join("linux/src/geomdbus.c"))
            .file(repo_root.join("linux/src/selfheal.c"))
            .include("/usr/include/dbus-1.0")
            .include("/usr/lib/x86_64-linux-gnu/dbus-1.0/include");

        println!("cargo:rustc-link-lib=X11");
        println!("cargo:rustc-link-lib=Xrender");
        println!("cargo:rustc-link-lib=Xfixes");
        println!("cargo:rustc-link-lib=Xcursor");
        println!("cargo:rustc-link-lib=dbus-1");
        println!("cargo:rustc-link-lib=curl");
        println!("cargo:rustc-link-lib=m");
        println!("cargo:rustc-link-lib=pthread");
    } else if target_os == "macos" {
        let mut adapter_cc = cc::Build::new();
        adapter_cc
            .file(repo_root.join("macos/src/adapter.m"))
            .define("CHOCOBAR_PORTABLE", Some("1"))
            .include(repo_root.join("native/src"))
            .include(repo_root.join("native/vendor"))
            .flag("-mmacosx-version-min=13.0")
            .flag_if_supported("-Wall")
            .flag_if_supported("-Wno-unused-parameter")
            .compile("chocobar_adapter");

        let mut mac_cc = cc::Build::new();
        mac_cc
            .file(manifest_dir.join("src/platform/macos_metrics.m"))
            .file(manifest_dir.join("src/platform/macos_host.m"))
            .flag("-fobjc-arc")
            .flag("-mmacosx-version-min=13.0")
            .include(repo_root.join("native/src"))
            .include(repo_root.join("native/vendor"))
            .flag_if_supported("-Wall")
            .flag_if_supported("-Wno-unused-parameter")
            .compile("chocobar_mac_host");

        for fw in [
            "Cocoa",
            "CoreGraphics",
            "QuartzCore",
            "Foundation",
            "IOKit",
            "CoreAudio",
            "AudioToolbox",
        ] {
            println!("cargo:rustc-link-lib=framework={fw}");
        }
        println!("cargo:rustc-link-lib=curl");
        println!("cargo:rustc-link-lib=iconv");
        println!("cargo:rustc-link-lib=m");
        println!("cargo:rustc-link-lib=pthread");
    } else if target_os == "windows" {
        bridge_cc
            .define("UNICODE", Some("1"))
            .define("_UNICODE", Some("1"));
        for lib in [
            "dwmapi", "pdh", "ole32", "gdi32", "winhttp", "msimg32", "user32", "shell32",
            "advapi32", "ws2_32", "iphlpapi",
        ] {
            println!("cargo:rustc-link-lib={lib}");
        }
    }

    bridge_cc.compile("chocobar_bridge");
}
