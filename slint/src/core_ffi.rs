use std::ffi::{CStr, CString, c_char, c_int, c_longlong};
use std::fmt::Write;
use std::os::raw::{c_double, c_float};

pub const SVG_BOW: c_int = 0;
pub const SVG_DIAMOND: c_int = 1;
pub const SVG_GAUGE: c_int = 2;
#[allow(dead_code)]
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

#[cfg(target_os = "linux")]
#[repr(C)]
#[derive(Copy, Clone, Debug, Default)]
pub struct LinuxMetrics {
    pub cpu: c_double,
    pub ram: c_double,
    pub temp_c: c_double,
    pub volume: c_int,
    pub batt_pct: c_int,
    pub batt_ac: c_int,
    pub batt_valid: c_int,
    pub gpu: c_double,
    pub pet_running: c_int,
    pub clock_now: libc::time_t,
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
}

unsafe extern "C" {
    fn cbCoreInit();
    fn cbTokensInit();
    fn cbScanTokens() -> c_longlong;
    fn cbTokToday() -> c_longlong;
    fn cbSvgFlattenAll();
    fn cbSvgFlatById(id: c_int, nparts: *mut c_int) -> *const SvgFlat;

    fn cbBridgeVersion() -> *const c_char;
    fn cbBridgeLoadConfigUtf8(path: *const c_char) -> c_int;
    fn cbBridgeCfgStr(key: c_int, out: *mut c_char, cap: c_int) -> c_int;
    fn cbBridgeSubsChip(txt: *mut c_char, txt_cap: c_int, tip: *mut c_char, tip_cap: c_int) -> c_int;

    fn cbCfgTokensEnabled() -> c_int;
    fn cbCfgRescanSec() -> c_int;
    fn cbCfgHeight() -> c_int;
    fn cbCfgGap() -> c_int;
    fn cbCfgFontSize() -> c_int;
    fn cbCfgAlign() -> c_int;
    fn cbCfgBarRadius() -> c_int;
    fn cbCfgBgAlpha() -> c_int;
    fn cbCfgIconOpacity() -> c_int;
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

    fn cbSubsEnabled() -> c_int;
    fn cbSubsStart();
    fn cbSubsSetRotateSec(sec: c_int);
    fn cbSubsChipRem() -> c_int;
    fn cbSubsChipStale() -> c_int;

    #[cfg(target_os = "linux")]
    fn cbBridgeMetricsPrime();
    #[cfg(target_os = "linux")]
    fn cbBridgeMetricsPoll(out: *mut LinuxMetrics);
    #[cfg(target_os = "linux")]
    fn cbBridgeKwinSelfHeal() -> c_int;
    #[cfg(target_os = "linux")]
    fn cbBridgePetRunning(path: *const c_char) -> c_int;
    #[cfg(target_os = "linux")]
    fn cbBridgePetStop(path: *const c_char) -> c_int;
    #[cfg(target_os = "linux")]
    fn cbBridgePetUsable(path: *const c_char) -> c_int;

    #[cfg(target_os = "linux")]
    pub fn geomBusConnect(bus: *mut GeomBus) -> c_int;
    #[cfg(target_os = "linux")]
    #[allow(dead_code)]
    pub fn geomBusOwnsName() -> c_int;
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
        for si in 0..nsub {
            let sub = &part.path.s[si];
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

#[cfg(target_os = "linux")]
pub fn metrics_prime() {
    unsafe { cbBridgeMetricsPrime() }
}

#[cfg(target_os = "linux")]
pub fn metrics_poll() -> LinuxMetrics {
    let mut m = LinuxMetrics::default();
    unsafe { cbBridgeMetricsPoll(&mut m) };
    m
}

#[cfg(target_os = "linux")]
pub fn kwin_self_heal() {
    unsafe {
        cbBridgeKwinSelfHeal();
    }
}

#[cfg(target_os = "linux")]
pub fn pet_usable(path: &str) -> bool {
    let Ok(cpath) = CString::new(path) else {
        return false;
    };
    unsafe { cbBridgePetUsable(cpath.as_ptr()) != 0 }
}

#[cfg(target_os = "linux")]
pub fn pet_running(path: &str) -> bool {
    let Ok(cpath) = CString::new(path) else {
        return false;
    };
    unsafe { cbBridgePetRunning(cpath.as_ptr()) != 0 }
}

#[cfg(target_os = "linux")]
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
    unsafe {
        CStr::from_ptr(cbBridgeGeomScript())
            .to_str()
            .unwrap_or("")
    }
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
