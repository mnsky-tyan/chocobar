use std::ffi::{CStr, CString, c_char, c_int, c_longlong};
use std::fmt::Write;
use std::os::raw::{c_double, c_float};

pub const SVG_BOW: c_int = 0;
pub const SVG_DIAMOND: c_int = 1;
pub const SVG_GAUGE: c_int = 2;
pub const SVG_BOLT: c_int = 3;
pub const SVG_CLOCK: c_int = 4;
pub const SVG_GPU: c_int = 5;
pub const SVG_CPU: c_int = 6;
pub const SVG_TEMP: c_int = 7;
pub const SVG_RAM: c_int = 8;
pub const SVG_VOL: c_int = 9;
pub const SVG_MUTE: c_int = 10;
pub const SVG_BAT: c_int = 11;

const SVG_MAXSUB: usize = 12;
const SVG_MAXPTS: usize = 512;

#[repr(C)]
#[derive(Copy, Clone)]
struct SvgPt {
    x: c_float,
    y: c_float,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct SvgSub {
    p: [SvgPt; SVG_MAXPTS],
    n: c_int,
    closed: c_int,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct SvgPath {
    s: [SvgSub; SVG_MAXSUB],
    nsub: c_int,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct SvgFlat {
    path: SvgPath,
    w: c_float,
}

#[repr(C)]
#[derive(Copy, Clone)]
struct BridgeSubsWin {
    label: [c_char; 64],
    pct: c_int,
    rem: c_int,
    used: c_int,
    total: c_int,
    reset_at: c_longlong,
}

#[derive(Clone, Debug)]
pub struct SubsWindowData {
    pub label: String,
    pub pct: i32,
    pub rem: i32,
    pub used: i32,
    pub total: i32,
    pub reset_at: i64,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Default)]
pub struct OsMetrics {
    pub cpu: c_double,
    pub ram: c_double,
    pub temp_c: c_double,
    pub volume: c_int,
    pub batt_pct: c_int,
    pub batt_ac: c_int,
    pub batt_valid: c_int,
    pub gpu: c_double,
    pub pet_running: c_int,
    pub clock_now: i64,
}

#[cfg(target_os = "linux")]
#[repr(C)]
#[derive(Copy, Clone)]
pub struct GeomReport {
    pub valid: c_int,
    pub cls: [c_char; 64],
    pub title: [c_char; 256],
    pub width: c_int,
    pub x: c_int,
    pub y: c_int,
    pub screen_w: c_int,
}

#[cfg(target_os = "linux")]
impl Default for GeomReport {
    fn default() -> Self {
        Self {
            valid: 0,
            cls: [0; 64],
            title: [0; 256],
            width: 0,
            x: 0,
            y: 0,
            screen_w: 0,
        }
    }
}

#[cfg(target_os = "linux")]
impl GeomReport {
    pub fn cls_str(&self) -> String {
        unsafe { CStr::from_ptr(self.cls.as_ptr()) }
            .to_string_lossy()
            .into_owned()
    }
    pub fn title_str(&self) -> String {
        unsafe { CStr::from_ptr(self.title.as_ptr()) }
            .to_string_lossy()
            .into_owned()
    }
}

#[cfg(target_os = "linux")]
#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct GeomBus {
    pub fd: c_int,
}

// Config string keys matching slint/src/c_bridge.c
pub mod cfg_str {
    pub const TINT: i32 = 0;
    pub const FONT_FAMILY: i32 = 1;
    pub const CLOCK_FORMAT: i32 = 2;
    pub const FG: i32 = 3;
    pub const FG_DIM: i32 = 4;
    pub const PINK: i32 = 5;
    pub const PINK_DEEP: i32 = 6;
    pub const WARN: i32 = 7;
    pub const GOOD: i32 = 8;
    pub const YELLOW: i32 = 9;
    pub const DIVIDER: i32 = 10;
    pub const ICON_COLOR: i32 = 11;
    pub const PET_LABEL: i32 = 12;
    pub const PET_PATH: i32 = 13;
    pub const TERM_CLASS: i32 = 14;
    pub const TERM_TITLE: i32 = 15;
    pub const PINK_BG: i32 = 16;
    pub const HEAT_0: i32 = 17;
    pub const SHORTCUT_LABEL: i32 = 22;
    pub const SHORTCUT_CMD: i32 = 23;
}

#[derive(Clone, Debug)]
pub struct CustomChipCfg {
    pub enabled: bool,
    pub toggle: bool,
    pub interval_ms: i32,
    pub warn_above: f64,
    pub warn_below: f64,
    pub icon: String,
    pub label: String,
    pub color: String,
    pub title: String,
    pub command: String,
    pub format: String,
}

#[derive(Clone, Debug)]
pub struct UserIconCfg {
    pub name: String,
    pub d: String,
    pub w: f32,
}

unsafe extern "C" {
    fn cbCoreInit();
    fn cbTokensInit();
    fn cbScanTokens() -> c_longlong;
    fn cbTokToday() -> c_longlong;
    fn cbTokWeek() -> c_longlong;
    fn cbTokMonth() -> c_longlong;
    fn cbTokAll() -> c_longlong;
    fn cbTokDataVersion() -> u64;
    fn cbTokDayCount() -> c_int;
    fn cbTokDayTotal(i: c_int) -> c_longlong;
    fn cbTokAppCount() -> c_int;
    fn cbTokAppName(i: c_int) -> *const c_char;
    fn cbTokAppSum(i: c_int) -> c_longlong;
    fn cbTokAppIn(i: c_int) -> c_longlong;
    fn cbTokAppOut(i: c_int) -> c_longlong;
    fn cbTokAppCr(i: c_int) -> c_longlong;
    fn cbTokAppCw(i: c_int) -> c_longlong;
    fn cbTokAppReqs(i: c_int) -> c_int;
    fn cbTokModelCount() -> c_int;
    fn cbTokModelLabel(i: c_int) -> *const c_char;
    fn cbTokModelSum(i: c_int) -> c_longlong;
    fn cbTokModelIn(i: c_int) -> c_longlong;
    fn cbTokModelOut(i: c_int) -> c_longlong;
    fn cbTokModelCr(i: c_int) -> c_longlong;
    fn cbTokModelCw(i: c_int) -> c_longlong;
    fn cbTokModelReqs(i: c_int) -> c_int;
    fn cbTokModelRowCap() -> c_int;
    fn cbTokDayAppSum(days_back: c_int, i: c_int) -> c_longlong;
    fn cbTokDayAppIn(days_back: c_int, i: c_int) -> c_longlong;
    fn cbTokDayAppOut(days_back: c_int, i: c_int) -> c_longlong;
    fn cbTokDayAppCr(days_back: c_int, i: c_int) -> c_longlong;
    fn cbTokDayAppCw(days_back: c_int, i: c_int) -> c_longlong;
    fn cbTokDayAppReqs(days_back: c_int, i: c_int) -> c_int;
    fn cbTokDayModelSum(days_back: c_int, i: c_int) -> c_longlong;
    fn cbTokDayModelIn(days_back: c_int, i: c_int) -> c_longlong;
    fn cbTokDayModelOut(days_back: c_int, i: c_int) -> c_longlong;
    fn cbTokDayModelCr(days_back: c_int, i: c_int) -> c_longlong;
    fn cbTokDayModelCw(days_back: c_int, i: c_int) -> c_longlong;
    fn cbTokDayModelReqs(days_back: c_int, i: c_int) -> c_int;

    fn cbSvgFlattenAll();
    fn cbSvgFlatById(id: c_int, nparts: *mut c_int) -> *const SvgFlat;

    #[allow(dead_code)]
    fn cbBridgeVersion() -> *const c_char;
    fn cbBridgeLoadConfigUtf8(path: *const c_char) -> c_int;
    fn cbBridgeCfgStr(key: c_int, out: *mut c_char, cap: c_int) -> c_int;
    fn cbBridgeCfgCustomStr(i: c_int, field: c_int, out: *mut c_char, cap: c_int) -> c_int;
    fn cbBridgeCfgUserIcon(
        i: c_int,
        name: *mut c_char,
        name_cap: c_int,
        d: *mut c_char,
        d_cap: c_int,
        w: *mut c_double,
    ) -> c_int;
    fn cbBridgeUpdStart();
    fn cbBridgeUpdNote(out: *mut c_char, cap: c_int) -> c_int;
    fn cbBridgeTokAppLabel(i: c_int, out: *mut c_char, cap: c_int) -> c_int;
    fn cbBridgeSubsChip(
        txt: *mut c_char,
        txt_cap: c_int,
        tip: *mut c_char,
        tip_cap: c_int,
    ) -> c_int;
    fn cbBridgeSubsProvLabel(i: c_int, out: *mut c_char, cap: c_int) -> c_int;
    fn cbBridgeSubsProvPlan(i: c_int, out: *mut c_char, cap: c_int) -> c_int;
    fn cbBridgeSubsProvWins(i: c_int, out: *mut BridgeSubsWin, max_wins: c_int) -> c_int;
    fn cbBridgeSubsFmtNum(n: c_longlong, out: *mut c_char, cap: c_int) -> c_int;

    fn cbCfgTokensEnabled() -> c_int;
    fn cbCfgRescanSec() -> c_int;
    fn cbCfgHeight() -> c_int;
    fn cbCfgGap() -> c_int;
    fn cbCfgFontSize() -> c_int;
    fn cbCfgAlign() -> c_int;
    fn cbCfgBarRadius() -> c_int;
    fn cbCfgBgAlpha() -> c_int;
    fn cbCfgIconOpacity() -> c_int;
    fn cbCfgDashW() -> c_int;
    fn cbCfgDashH() -> c_int;
    fn cbCfgSubsW() -> c_int;
    fn cbCfgSubsH() -> c_int;
    fn cbCfgModCpu() -> c_int;
    fn cbCfgModRam() -> c_int;
    fn cbCfgModTemp() -> c_int;
    fn cbCfgModVol() -> c_int;
    fn cbCfgModBatt() -> c_int;
    fn cbCfgModClock() -> c_int;
    fn cbCfgModGpu() -> c_int;
    fn cbCfgPetEnabled() -> c_int;
    fn cbCfgCpuWarnAt() -> c_int;
    fn cbCfgRamWarnAt() -> c_int;
    fn cbCfgTempWarnAt() -> c_int;
    fn cbCfgSubsRotateSec() -> c_int;
    fn cbCfgFollow() -> c_int;
    fn cbCfgHasX() -> c_int;
    fn cbCfgX() -> c_int;
    fn cbCfgHasY() -> c_int;
    fn cbCfgY() -> c_int;
    fn cbCfgWidth() -> c_int;
    fn cbCfgShortcutEnabled() -> c_int;
    fn cbCfgShowTray() -> c_int;
    fn cbCfgCheckUpdates() -> c_int;
    fn cbCfgCustomCount() -> c_int;
    fn cbCfgCustomEnabled(i: c_int) -> c_int;
    fn cbCfgCustomToggle(i: c_int) -> c_int;
    fn cbCfgCustomIntervalMs(i: c_int) -> c_int;
    fn cbCfgCustomWarnAbove(i: c_int) -> c_double;
    fn cbCfgCustomWarnBelow(i: c_int) -> c_double;
    fn cbCfgUserIconCount() -> c_int;

    fn cbSubsEnabled() -> c_int;
    fn cbSubsStart();
    fn cbSubsSetRotateSec(sec: c_int);
    fn cbSubsChipRem() -> c_int;
    fn cbSubsChipStale() -> c_int;
    fn cbSubsProviderCount() -> c_int;
    fn cbSubsProvEnabled(i: c_int) -> c_int;
    fn cbSubsFetchedEpochMs() -> c_longlong;
    fn cbSubsRefetchNow();

    fn cbBridgeMetricsPrime();
    fn cbBridgeMetricsPoll(out: *mut OsMetrics);
    fn cbBridgeLocalTime(epoch_sec: c_longlong, is_utc: c_int, out: *mut c_int);
    fn cbBridgeNowSec() -> c_longlong;
    #[cfg(target_os = "linux")]
    fn cbBridgeKwinSelfHeal() -> c_int;
    fn cbBridgePetRunning(path: *const c_char) -> c_int;
    fn cbBridgePetStop(path: *const c_char) -> c_int;
    fn cbBridgePetUsable(path: *const c_char) -> c_int;

    #[cfg(target_os = "linux")]
    #[allow(dead_code)]
    pub fn geomBusOwnsName() -> c_int;
    #[cfg(target_os = "linux")]
    pub fn geomBusConnect(bus: *mut GeomBus) -> c_int;
    #[cfg(target_os = "linux")]
    pub fn geomBusPoll(bus: *mut GeomBus, out: *mut GeomReport) -> c_int;
    #[cfg(target_os = "linux")]
    pub fn geomBusSetFilter(cls: *const c_char, title: *const c_char);
    #[cfg(target_os = "linux")]
    pub fn geomBusClose(bus: *mut GeomBus);
    #[cfg(target_os = "linux")]
    pub fn geomBusLastError() -> *const c_char;
    #[cfg(target_os = "linux")]
    #[allow(dead_code)]
    pub fn geomBusScriptLoaded(plugin_name: *const c_char) -> c_int;
    #[cfg(target_os = "linux")]
    #[allow(dead_code)]
    pub fn geomBusReloadScript(script_path: *const c_char, plugin_name: *const c_char) -> c_int;
    #[cfg(target_os = "linux")]
    #[allow(dead_code)]
    fn cbBridgeGeomScript() -> *const c_char;
}

pub fn init_core() {
    unsafe {
        cbCoreInit();
        cbTokensInit();
        cbSvgFlattenAll();
    }
}

#[allow(dead_code)]
pub fn version() -> &'static str {
    unsafe {
        CStr::from_ptr(cbBridgeVersion())
            .to_str()
            .unwrap_or("0.0.0")
    }
}

pub fn load_config(path: &str) -> bool {
    let Ok(cpath) = CString::new(path) else {
        return false;
    };
    unsafe { cbBridgeLoadConfigUtf8(cpath.as_ptr()) != 0 }
}

pub fn cfg_string(key: i32) -> String {
    let mut buf = [0u8; 512];
    let n = unsafe { cbBridgeCfgStr(key, buf.as_mut_ptr() as *mut c_char, buf.len() as c_int) };
    if n <= 0 {
        return String::new();
    }
    String::from_utf8_lossy(&buf[..n as usize]).into_owned()
}

pub fn scan_tokens() -> i64 {
    unsafe { cbScanTokens() as i64 }
}
pub fn tok_today() -> i64 {
    unsafe { cbTokToday() as i64 }
}
pub fn tok_week() -> i64 {
    unsafe { cbTokWeek() as i64 }
}
pub fn tok_month() -> i64 {
    unsafe { cbTokMonth() as i64 }
}
pub fn tok_all() -> i64 {
    unsafe { cbTokAll() as i64 }
}
pub fn tok_data_version() -> u64 {
    unsafe { cbTokDataVersion() }
}
pub fn tok_day_count() -> i32 {
    unsafe { cbTokDayCount() }
}
pub fn tok_day_total(i: i32) -> i64 {
    unsafe { cbTokDayTotal(i) as i64 }
}
pub fn tok_app_count() -> i32 {
    unsafe { cbTokAppCount() }
}
pub fn tok_app_name(i: i32) -> String {
    unsafe {
        let p = cbTokAppName(i);
        if p.is_null() {
            String::new()
        } else {
            CStr::from_ptr(p).to_string_lossy().into_owned()
        }
    }
}
pub fn tok_app_label(i: i32) -> String {
    let mut buf = [0u8; 128];
    let n = unsafe { cbBridgeTokAppLabel(i, buf.as_mut_ptr() as *mut c_char, buf.len() as c_int) };
    if n <= 0 {
        tok_app_name(i)
    } else {
        String::from_utf8_lossy(&buf[..n as usize]).into_owned()
    }
}
pub fn tok_app_sum(i: i32) -> i64 {
    unsafe { cbTokAppSum(i) as i64 }
}
pub fn tok_app_in(i: i32) -> i64 {
    unsafe { cbTokAppIn(i) as i64 }
}
pub fn tok_app_out(i: i32) -> i64 {
    unsafe { cbTokAppOut(i) as i64 }
}
pub fn tok_app_cr(i: i32) -> i64 {
    unsafe { cbTokAppCr(i) as i64 }
}
pub fn tok_app_cw(i: i32) -> i64 {
    unsafe { cbTokAppCw(i) as i64 }
}
pub fn tok_app_reqs(i: i32) -> i32 {
    unsafe { cbTokAppReqs(i) }
}
pub fn tok_model_count() -> i32 {
    unsafe { cbTokModelCount() }
}
pub fn tok_model_label(i: i32) -> String {
    unsafe {
        let p = cbTokModelLabel(i);
        if p.is_null() {
            String::new()
        } else {
            CStr::from_ptr(p).to_string_lossy().into_owned()
        }
    }
}
pub fn tok_model_sum(i: i32) -> i64 {
    unsafe { cbTokModelSum(i) as i64 }
}
pub fn tok_model_in(i: i32) -> i64 {
    unsafe { cbTokModelIn(i) as i64 }
}
pub fn tok_model_out(i: i32) -> i64 {
    unsafe { cbTokModelOut(i) as i64 }
}
pub fn tok_model_cr(i: i32) -> i64 {
    unsafe { cbTokModelCr(i) as i64 }
}
pub fn tok_model_cw(i: i32) -> i64 {
    unsafe { cbTokModelCw(i) as i64 }
}
pub fn tok_model_reqs(i: i32) -> i32 {
    unsafe { cbTokModelReqs(i) }
}
pub fn tok_model_row_cap() -> i32 {
    unsafe { cbTokModelRowCap().max(1) }
}
pub fn tok_day_app(days_back: i32, i: i32) -> (i64, i64, i64, i64, i64, i32) {
    unsafe {
        (
            cbTokDayAppSum(days_back, i) as i64,
            cbTokDayAppIn(days_back, i) as i64,
            cbTokDayAppOut(days_back, i) as i64,
            cbTokDayAppCr(days_back, i) as i64,
            cbTokDayAppCw(days_back, i) as i64,
            cbTokDayAppReqs(days_back, i),
        )
    }
}
pub fn tok_day_model(days_back: i32, i: i32) -> (i64, i64, i64, i64, i64, i32) {
    unsafe {
        (
            cbTokDayModelSum(days_back, i) as i64,
            cbTokDayModelIn(days_back, i) as i64,
            cbTokDayModelOut(days_back, i) as i64,
            cbTokDayModelCr(days_back, i) as i64,
            cbTokDayModelCw(days_back, i) as i64,
            cbTokDayModelReqs(days_back, i),
        )
    }
}

pub fn cfg_tokens_enabled() -> bool {
    unsafe { cbCfgTokensEnabled() != 0 }
}
pub fn cfg_rescan_sec() -> i32 {
    unsafe { cbCfgRescanSec() }
}
pub fn cfg_height() -> i32 {
    unsafe { cbCfgHeight() }
}
pub fn cfg_gap() -> i32 {
    unsafe { cbCfgGap() }
}
pub fn cfg_font_size() -> i32 {
    unsafe { cbCfgFontSize() }
}
pub fn cfg_align() -> i32 {
    unsafe { cbCfgAlign() }
}
pub fn cfg_bar_radius() -> i32 {
    unsafe { cbCfgBarRadius() }
}
pub fn cfg_bg_alpha() -> i32 {
    unsafe { cbCfgBgAlpha() }
}
pub fn cfg_icon_opacity() -> i32 {
    unsafe { cbCfgIconOpacity() }
}
pub fn cfg_dash_w() -> i32 {
    let w = unsafe { cbCfgDashW() };
    if w > 0 { w } else { 900 }
}
pub fn cfg_dash_h() -> i32 {
    let h = unsafe { cbCfgDashH() };
    if h > 0 { h } else { 520 }
}
pub fn cfg_subs_w() -> i32 {
    let w = unsafe { cbCfgSubsW() };
    if w > 0 { w } else { 880 }
}
pub fn cfg_subs_h() -> i32 {
    let h = unsafe { cbCfgSubsH() };
    if h > 0 { h } else { 580 }
}
pub fn cfg_mod_cpu() -> bool {
    unsafe { cbCfgModCpu() != 0 }
}
pub fn cfg_mod_ram() -> bool {
    unsafe { cbCfgModRam() != 0 }
}
pub fn cfg_mod_temp() -> bool {
    unsafe { cbCfgModTemp() != 0 }
}
pub fn cfg_mod_vol() -> bool {
    unsafe { cbCfgModVol() != 0 }
}
pub fn cfg_mod_batt() -> bool {
    unsafe { cbCfgModBatt() != 0 }
}
pub fn cfg_mod_clock() -> bool {
    unsafe { cbCfgModClock() != 0 }
}
pub fn cfg_mod_gpu() -> bool {
    unsafe { cbCfgModGpu() != 0 }
}
pub fn cfg_pet_enabled() -> bool {
    unsafe { cbCfgPetEnabled() != 0 }
}
pub fn cfg_cpu_warn_at() -> i32 {
    unsafe { cbCfgCpuWarnAt() }
}
pub fn cfg_ram_warn_at() -> i32 {
    unsafe { cbCfgRamWarnAt() }
}
pub fn cfg_temp_warn_at() -> i32 {
    unsafe { cbCfgTempWarnAt() }
}
pub fn cfg_subs_rotate_sec() -> i32 {
    unsafe { cbCfgSubsRotateSec() }
}
pub fn cfg_follow() -> bool {
    unsafe { cbCfgFollow() != 0 }
}
pub fn cfg_has_x() -> bool {
    unsafe { cbCfgHasX() != 0 }
}
pub fn cfg_x() -> i32 {
    unsafe { cbCfgX() }
}
pub fn cfg_has_y() -> bool {
    unsafe { cbCfgHasY() != 0 }
}
pub fn cfg_y() -> i32 {
    unsafe { cbCfgY() }
}
pub fn cfg_width() -> i32 {
    unsafe { cbCfgWidth() }
}
pub fn cfg_shortcut_enabled() -> bool {
    unsafe { cbCfgShortcutEnabled() != 0 }
}
pub fn cfg_show_tray() -> bool {
    unsafe { cbCfgShowTray() != 0 }
}
pub fn cfg_check_updates() -> bool {
    unsafe { cbCfgCheckUpdates() != 0 }
}
pub fn upd_start() {
    unsafe { cbBridgeUpdStart() }
}
pub fn upd_note() -> Option<String> {
    let mut buf = [0u8; 512];
    let n = unsafe { cbBridgeUpdNote(buf.as_mut_ptr() as *mut c_char, buf.len() as c_int) };
    if n <= 0 {
        None
    } else {
        Some(String::from_utf8_lossy(&buf[..n as usize]).into_owned())
    }
}
pub fn custom_chips() -> Vec<CustomChipCfg> {
    let cnt = unsafe { cbCfgCustomCount() }.max(0);
    let mut out = Vec::with_capacity(cnt as usize);
    let mut buf = [0u8; 1024];
    for i in 0..cnt {
        let mut s = |field: c_int| -> String {
            let n = unsafe {
                cbBridgeCfgCustomStr(
                    i,
                    field,
                    buf.as_mut_ptr() as *mut c_char,
                    buf.len() as c_int,
                )
            };
            if n <= 0 {
                String::new()
            } else {
                String::from_utf8_lossy(&buf[..n as usize]).into_owned()
            }
        };
        out.push(CustomChipCfg {
            enabled: unsafe { cbCfgCustomEnabled(i) != 0 },
            toggle: unsafe { cbCfgCustomToggle(i) != 0 },
            interval_ms: unsafe { cbCfgCustomIntervalMs(i) },
            warn_above: unsafe { cbCfgCustomWarnAbove(i) },
            warn_below: unsafe { cbCfgCustomWarnBelow(i) },
            icon: s(0),
            label: s(1),
            color: s(2),
            title: s(3),
            command: s(4),
            format: s(5),
        });
    }
    out
}
pub fn user_icons() -> Vec<UserIconCfg> {
    let cnt = unsafe { cbCfgUserIconCount() }.max(0);
    let mut out = Vec::with_capacity(cnt as usize);
    let mut name_buf = [0u8; 128];
    let mut d_buf = [0u8; 2048];
    for i in 0..cnt {
        let mut w: c_double = 2.2;
        let n = unsafe {
            cbBridgeCfgUserIcon(
                i,
                name_buf.as_mut_ptr() as *mut c_char,
                name_buf.len() as c_int,
                d_buf.as_mut_ptr() as *mut c_char,
                d_buf.len() as c_int,
                &mut w,
            )
        };
        if n <= 0 {
            continue;
        }
        let name = String::from_utf8_lossy(&name_buf[..n as usize]).into_owned();
        let d_end = d_buf.iter().position(|&b| b == 0).unwrap_or(d_buf.len());
        let d = String::from_utf8_lossy(&d_buf[..d_end]).into_owned();
        if !d.is_empty() {
            out.push(UserIconCfg {
                name,
                d,
                w: (w as f32 / 2.2).max(0.5),
            });
        }
    }
    out
}

pub fn subs_enabled() -> bool {
    unsafe { cbSubsEnabled() != 0 }
}
pub fn subs_start() {
    unsafe { cbSubsStart() }
}
pub fn subs_set_rotate_sec(sec: i32) {
    unsafe { cbSubsSetRotateSec(sec) }
}
pub fn subs_chip_rem() -> i32 {
    unsafe { cbSubsChipRem() }
}
pub fn subs_chip_stale() -> bool {
    unsafe { cbSubsChipStale() != 0 }
}
pub fn subs_chip_rotated() -> (i32, String, String) {
    let mut txt = [0u8; 64];
    let mut tip = [0u8; 256];
    let rem = unsafe {
        cbBridgeSubsChip(
            txt.as_mut_ptr() as *mut c_char,
            txt.len() as c_int,
            tip.as_mut_ptr() as *mut c_char,
            tip.len() as c_int,
        )
    };
    let txt_s = unsafe { CStr::from_ptr(txt.as_ptr() as *const c_char) }
        .to_string_lossy()
        .into_owned();
    let tip_s = unsafe { CStr::from_ptr(tip.as_ptr() as *const c_char) }
        .to_string_lossy()
        .into_owned();
    (rem, txt_s, tip_s)
}
pub fn subs_provider_count() -> i32 {
    unsafe { cbSubsProviderCount() }
}
pub fn subs_prov_enabled(i: i32) -> bool {
    unsafe { cbSubsProvEnabled(i) != 0 }
}
pub fn subs_prov_label(i: i32) -> String {
    let mut buf = [0u8; 128];
    let n =
        unsafe { cbBridgeSubsProvLabel(i, buf.as_mut_ptr() as *mut c_char, buf.len() as c_int) };
    if n <= 0 {
        String::new()
    } else {
        String::from_utf8_lossy(&buf[..n as usize]).into_owned()
    }
}
pub fn subs_prov_plan(i: i32) -> String {
    let mut buf = [0u8; 128];
    let n = unsafe { cbBridgeSubsProvPlan(i, buf.as_mut_ptr() as *mut c_char, buf.len() as c_int) };
    if n <= 0 {
        String::new()
    } else {
        String::from_utf8_lossy(&buf[..n as usize]).into_owned()
    }
}
pub fn subs_prov_wins(i: i32) -> (bool, Vec<SubsWindowData>) {
    let mut raw = vec![
        BridgeSubsWin {
            label: [0; 64],
            pct: 0,
            rem: -1,
            used: -1,
            total: 0,
            reset_at: 0,
        };
        16
    ];
    let n = unsafe { cbBridgeSubsProvWins(i, raw.as_mut_ptr(), raw.len() as c_int) };
    let stale = n < 0;
    let count = (if stale { -n } else { n }).clamp(0, raw.len() as c_int) as usize;
    let wins = raw[..count]
        .iter()
        .map(|w| SubsWindowData {
            label: unsafe { CStr::from_ptr(w.label.as_ptr()) }
                .to_string_lossy()
                .into_owned(),
            pct: w.pct,
            rem: w.rem,
            used: w.used,
            total: w.total,
            reset_at: w.reset_at,
        })
        .collect();
    (stale, wins)
}
pub fn subs_fetched_epoch_ms() -> i64 {
    unsafe { cbSubsFetchedEpochMs() as i64 }
}
pub fn subs_refetch_now() {
    unsafe { cbSubsRefetchNow() }
}
pub fn subs_fmt_num(n: i64) -> String {
    let mut buf = [0u8; 64];
    let len = unsafe {
        cbBridgeSubsFmtNum(
            n as c_longlong,
            buf.as_mut_ptr() as *mut c_char,
            buf.len() as c_int,
        )
    };
    if len <= 0 {
        String::new()
    } else {
        String::from_utf8_lossy(&buf[..len as usize]).into_owned()
    }
}

/// Build an SVG path command string directly from p_svg.c's flattened polylines
/// so every icon shares one single geometry source with Windows/Linux/macOS.
pub fn svg_icon_commands(id: c_int) -> (String, f32) {
    let mut nparts: c_int = 0;
    let ptr = unsafe { cbSvgFlatById(id, &mut nparts) };
    if ptr.is_null() || nparts <= 0 {
        return (String::new(), 1.0);
    }
    let parts = unsafe { std::slice::from_raw_parts(ptr, nparts as usize) };
    let mut cmd = String::with_capacity(512);
    let mut wmul = 1.0f32;
    for (pi, part) in parts.iter().enumerate() {
        if pi == 0 && part.w > 0.0 {
            wmul = part.w;
        }
        let nsub = (part.path.nsub.max(0) as usize).min(SVG_MAXSUB);
        for sub in part.path.s.iter().take(nsub) {
            let npts = (sub.n.max(0) as usize).min(SVG_MAXPTS);
            if npts == 0 {
                continue;
            }
            let _ = write!(cmd, "M {:.2} {:.2} ", sub.p[0].x, sub.p[0].y);
            for pt in &sub.p[1..npts] {
                let _ = write!(cmd, "L {:.2} {:.2} ", pt.x, pt.y);
            }
            if sub.closed != 0 {
                cmd.push_str("Z ");
            }
        }
    }
    (cmd, wmul)
}

pub fn now_sec() -> i64 {
    unsafe { cbBridgeNowSec() as i64 }
}

pub fn calendar_parts(epoch_sec: i64, is_utc: bool) -> [i32; 7] {
    let mut out = [0 as c_int; 7];
    unsafe {
        cbBridgeLocalTime(
            epoch_sec as c_longlong,
            if is_utc { 1 } else { 0 },
            out.as_mut_ptr(),
        );
    }
    out
}

pub fn metrics_prime() {
    unsafe { cbBridgeMetricsPrime() }
}

pub fn metrics_poll() -> OsMetrics {
    let mut m = OsMetrics::default();
    unsafe { cbBridgeMetricsPoll(&mut m) };
    m
}

#[cfg(target_os = "linux")]
pub fn kwin_self_heal() {
    unsafe {
        cbBridgeKwinSelfHeal();
    }
}

pub fn pet_usable(path: &str) -> bool {
    let Ok(cpath) = CString::new(path) else {
        return false;
    };
    unsafe { cbBridgePetUsable(cpath.as_ptr()) != 0 }
}

pub fn pet_running(path: &str) -> bool {
    let Ok(cpath) = CString::new(path) else {
        return false;
    };
    unsafe { cbBridgePetRunning(cpath.as_ptr()) != 0 }
}

pub fn pet_stop(path: &str) {
    if let Ok(cpath) = CString::new(path) {
        unsafe {
            cbBridgePetStop(cpath.as_ptr());
        }
    }
}

#[cfg(target_os = "linux")]
#[allow(dead_code)]
pub fn geom_script_source() -> &'static str {
    unsafe { CStr::from_ptr(cbBridgeGeomScript()).to_str().unwrap_or("") }
}

#[cfg(target_os = "linux")]
pub fn geom_set_filter(cls: &str, title: &str) {
    let c = CString::new(cls).unwrap_or_default();
    let t = CString::new(title).unwrap_or_default();
    unsafe { geomBusSetFilter(c.as_ptr(), t.as_ptr()) };
}

#[cfg(target_os = "linux")]
pub fn geom_last_error() -> String {
    unsafe { CStr::from_ptr(geomBusLastError()) }
        .to_string_lossy()
        .into_owned()
}
