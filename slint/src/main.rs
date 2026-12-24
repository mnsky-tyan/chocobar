#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

use std::cell::Cell;
use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use slint::platform::software_renderer::MinimalSoftwareWindow;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

mod boards;
mod core_ffi;
mod custom;
mod format;
mod instance;
mod platform;

slint::include_modules!();

use core_ffi::{
    SVG_BAT, SVG_BOLT, SVG_BOW, SVG_CLOCK, SVG_CPU, SVG_DIAMOND, SVG_GAUGE, SVG_GPU, SVG_MUTE,
    SVG_RAM, SVG_TEMP, SVG_VOL, UserIconCfg, cfg_str,
};
const CUSTOM_ID_BASE: i32 = 100;
use format::{
    MENU_AUTO_START, MENU_DISMISSED_BY_PRESS, MENU_EDIT, MENU_ITEMS, MENU_NONE, MENU_OPEN_DIR,
    MENU_QUIT, MENU_RELOAD, MENU_SUBS_DASH, MENU_TOKEN_DASH, MENU_UPDATES, blend_rgb, fmt_clock,
    fmt_tokens, parse_hex_color, resolve_font_family, rgb_color,
};
use platform::{BarEvent, BoardEvent, BoardHandle, Host, RoutedEvent};

static QUIT: AtomicBool = AtomicBool::new(false);
const BOARD_RADIUS_CSS: f64 = 10.0;

#[cfg(unix)]
extern "C" fn on_signal(_sig: libc::c_int) {
    QUIT.store(true, Ordering::Relaxed);
}

#[derive(Copy, Clone, PartialEq, Eq, Default)]
struct FileId {
    sec: i64,
    nsec: i64,
    size: u64,
}

#[cfg(target_os = "linux")]
fn file_id(path: &str) -> Option<FileId> {
    use std::os::unix::fs::MetadataExt;
    let md = fs::metadata(path).ok()?;
    Some(FileId {
        sec: md.mtime(),
        nsec: md.mtime_nsec(),
        size: md.len(),
    })
}

#[cfg(not(target_os = "linux"))]
fn file_id(path: &str) -> Option<FileId> {
    let md = fs::metadata(path).ok()?;
    let dur = md
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?;
    Some(FileId {
        sec: dur.as_secs() as i64,
        nsec: dur.subsec_nanos() as i64,
        size: md.len(),
    })
}

fn default_config_path() -> String {
    if let Ok(p) = env::var("WIZBAR_CONFIG")
        && !p.is_empty()
    {
        return p;
    }
    #[cfg(target_os = "windows")]
    let home = env::var("USERPROFILE").unwrap_or_else(|_| ".".to_string());
    #[cfg(not(target_os = "windows"))]
    let home = env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    format!("{home}/.wizbar/config.json")
}

fn config_dir_of(cfg_path: &str) -> String {
    Path::new(cfg_path)
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| ".".to_string())
}

#[cfg(target_os = "linux")]
mod geom_linux {
    use super::*;

    fn default_terminal_class(cls: &str) -> bool {
        const TERMS: &[&str] = &[
            "kitty",
            "konsole",
            "alacritty",
            "foot",
            "wezterm",
            "org.wezfurlong.wezterm",
            "ghostty",
            "com.mitchellh.ghostty",
            "xterm",
            "urxvt",
            "rxvt",
            "st",
            "terminator",
            "tilix",
            "gnome-terminal-server",
            "org.gnome.Terminal",
            "xfce4-terminal",
            "lxterminal",
            "qterminal",
            "cool-retro-term",
            "contour",
            "blackbox",
            "warp-terminal",
        ];
        TERMS.iter().any(|t| cls.eq_ignore_ascii_case(t))
    }

    fn class_spec_matches(cls: &str, spec: &str) -> bool {
        if cls.is_empty() {
            return false;
        }
        if spec.trim().is_empty() {
            return default_terminal_class(cls);
        }
        spec.split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .any(|s| cls.eq_ignore_ascii_case(s))
    }

    fn report_matches(rep: &core_ffi::GeomReport) -> bool {
        if rep.valid == 0 {
            return false;
        }
        let cls = rep.cls_str();
        let title = rep.title_str();
        let spec_cls = core_ffi::cfg_string(cfg_str::TERM_CLASS);
        let spec_title = core_ffi::cfg_string(cfg_str::TERM_TITLE);
        if !class_spec_matches(&cls, &spec_cls) {
            return false;
        }
        if !spec_title.is_empty()
            && !title
                .to_ascii_lowercase()
                .contains(&spec_title.to_ascii_lowercase())
        {
            return false;
        }
        true
    }

    pub struct GeomTracker {
        bus: core_ffi::GeomBus,
        retry_at: Instant,
        pub last_report: core_ffi::GeomReport,
        report_at: Option<Instant>,
        warned_no_geom: bool,
    }

    impl GeomTracker {
        pub fn new() -> Self {
            Self {
                bus: core_ffi::GeomBus { fd: -1 },
                retry_at: Instant::now(),
                last_report: core_ffi::GeomReport::default(),
                report_at: None,
                warned_no_geom: false,
            }
        }

        pub fn is_following() -> bool {
            core_ffi::cfg_follow() && core_ffi::cfg_align() == 1
        }

        pub fn pump(&mut self, now: Instant) {
            if self.bus.fd != 1 {
                if now < self.retry_at {
                    return;
                }
                self.retry_at = now + Duration::from_secs(5);
                let ok = unsafe { core_ffi::geomBusConnect(&mut self.bus) };
                if ok == 0 {
                    if Self::is_following() && self.last_report.valid == 0 && !self.warned_no_geom {
                        eprintln!(
                            "chocobar-slint: no terminal geometry ({})",
                            core_ffi::geom_last_error()
                        );
                        self.warned_no_geom = true;
                    }
                    return;
                }
                self.bus.fd = 1;
                let cls = core_ffi::cfg_string(cfg_str::TERM_CLASS);
                let title = core_ffi::cfg_string(cfg_str::TERM_TITLE);
                core_ffi::geom_set_filter(&cls, &title);
            }

            let mut rep = core_ffi::GeomReport::default();
            let n = unsafe { core_ffi::geomBusPoll(&mut self.bus, &mut rep) };
            if n < 0 {
                self.bus.fd = -1;
                return;
            }
            if n > 0 && report_matches(&rep) {
                self.last_report = rep;
                self.report_at = Some(now);
            }
        }

        pub fn fresh_report(&self, now: Instant) -> Option<&core_ffi::GeomReport> {
            let at = self.report_at?;
            if self.last_report.valid != 0 && now.duration_since(at) < Duration::from_secs(30) {
                Some(&self.last_report)
            } else {
                None
            }
        }

        pub fn invalidate_if_filter_mismatch(&mut self) {
            if self.last_report.valid != 0 && !report_matches(&self.last_report) {
                self.last_report.valid = 0;
                self.report_at = None;
            }
        }
    }

    impl Drop for GeomTracker {
        fn drop(&mut self) {
            if self.bus.fd >= 0 {
                unsafe { core_ffi::geomBusClose(&mut self.bus) };
            }
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod geom_stub {
    use super::*;
    pub struct GeomTracker;
    impl GeomTracker {
        pub fn new() -> Self {
            Self
        }
        pub fn pump(&mut self, _now: Instant) {}
        pub fn invalidate_if_filter_mismatch(&mut self) {}
    }
}

#[cfg(target_os = "linux")]
use geom_linux::GeomTracker;
#[cfg(not(target_os = "linux"))]
use geom_stub::GeomTracker;

enum ActiveBoard {
    Token {
        handle: BoardHandle,
        win: TokenDashWindow,
        sw: Rc<MinimalSoftwareWindow>,
        selected_day: Rc<Cell<i32>>,
        dirty_data: Rc<Cell<bool>>,
        pending_close: Rc<Cell<bool>>,
        pending_refresh: Rc<Cell<bool>>,
        shown_ver: u64,
    },
    Subs {
        handle: BoardHandle,
        win: SubsBoardWindow,
        sw: Rc<MinimalSoftwareWindow>,
        pending_close: Rc<Cell<bool>>,
        pending_refresh: Rc<Cell<bool>>,
        shown_epoch: i64,
        busy_until: Option<Instant>,
        busy_from_epoch: i64,
    },
}

impl ActiveBoard {
    fn handle(&self) -> &BoardHandle {
        match self {
            ActiveBoard::Token { handle, .. } | ActiveBoard::Subs { handle, .. } => handle,
        }
    }
    fn handle_mut(&mut self) -> &mut BoardHandle {
        match self {
            ActiveBoard::Token { handle, .. } | ActiveBoard::Subs { handle, .. } => handle,
        }
    }
    fn sw(&self) -> &MinimalSoftwareWindow {
        match self {
            ActiveBoard::Token { sw, .. } | ActiveBoard::Subs { sw, .. } => sw,
        }
    }
    fn kind(&self) -> i32 {
        match self {
            ActiveBoard::Token { .. } => 1,
            ActiveBoard::Subs { .. } => 2,
        }
    }
}

fn bar_height_logical(scale: f64) -> f64 {
    let mut h = core_ffi::cfg_height() as f64;
    if ((h * scale + 0.5) as i32) < 8 {
        h = 24.0 / scale;
    }
    h
}

#[cfg(target_os = "linux")]
fn apply_bar_geometry(host: &mut Host, bar: &BarWindow, geom: &GeomTracker, now: Instant) {
    let scale = host.scale;
    let min_w_css = bar.get_content_min_width().max(80.0) as f64;
    let mut w = (min_w_css * scale + 0.5) as i32;
    let align = core_ffi::cfg_align();

    let aligned = if !core_ffi::cfg_follow() {
        if align == 2 && core_ffi::cfg_width() <= 0 && !core_ffi::cfg_has_x() {
            Some((host.screen_width(), 0))
        } else {
            None
        }
    } else if align == 2 {
        Some((host.screen_width(), 0))
    } else if align == 1
        && let Some(rep) = geom.fresh_report(now)
    {
        Some((
            (rep.width as f64 * scale + 0.5) as i32,
            (rep.x as f64 * scale + 0.5) as i32,
        ))
    } else {
        None
    };

    if !core_ffi::cfg_follow() && core_ffi::cfg_width() > 0 {
        w = ((core_ffi::cfg_width() as f64) * scale + 0.5) as i32;
    } else if let Some((aw, _)) = aligned
        && aw > w
    {
        w = aw;
    }
    let h = (bar_height_logical(scale) * scale + 0.5) as i32;
    host.resize(w, h, core_ffi::cfg_bar_radius() as f64);

    let want_y = if GeomTracker::is_following()
        && let Some(rep) = geom.fresh_report(now)
    {
        let y_log = rep.y - (bar_height_logical(scale) + 0.5) as i32 - core_ffi::cfg_gap();
        if y_log < 0 {
            -1
        } else {
            (y_log as f64 * scale + 0.5) as i32
        }
    } else if !core_ffi::cfg_follow() && core_ffi::cfg_has_y() {
        (core_ffi::cfg_y() as f64 * scale + 0.5) as i32
    } else {
        (core_ffi::cfg_gap() as f64 * scale + 0.5) as i32
    };

    if want_y < 0 {
        host.unmap();
    } else {
        let want_x = if let Some((_, ax)) = aligned {
            ax
        } else if !core_ffi::cfg_follow() && core_ffi::cfg_has_x() {
            (core_ffi::cfg_x() as f64 * scale + 0.5) as i32
        } else {
            (host.screen_width() - host.w) / 2
        };
        host.move_to(want_x, want_y);
        if host.hidden {
            host.map_and_after_map();
        }
    }
}

#[cfg(target_os = "windows")]
fn apply_bar_geometry(host: &mut Host, bar: &BarWindow, _geom: &GeomTracker, _now: Instant) {
    let scale = host.scale;
    let min_w_css = bar.get_content_min_width().max(80.0) as f64;
    let mut w = (min_w_css * scale + 0.5) as i32;
    let h = (bar_height_logical(scale) * scale + 0.5) as i32;
    let gap = (core_ffi::cfg_gap() as f64 * scale + 0.5) as i32;

    if core_ffi::cfg_follow() {
        let cls = core_ffi::cfg_string(cfg_str::TERM_CLASS);
        let title = core_ffi::cfg_string(cfg_str::TERM_TITLE);
        if let Some((tx, ty, tw)) = host.find_target_terminal(&cls, &title) {
            if tw > w {
                w = tw;
            }
            let want_y = ty - h - gap;
            if want_y < host.work_area_top() {
                host.unmap();
                return;
            }
            host.resize(w, h, core_ffi::cfg_bar_radius() as f64);
            host.move_to(tx, want_y);
            if host.hidden {
                host.map_and_after_map();
            }
            return;
        }
    }

    if !core_ffi::cfg_follow() && core_ffi::cfg_width() > 0 {
        w = ((core_ffi::cfg_width() as f64) * scale + 0.5) as i32;
    } else if core_ffi::cfg_align() == 2 {
        w = host.screen_width();
    }
    host.resize(w, h, core_ffi::cfg_bar_radius() as f64);
    let want_x = if !core_ffi::cfg_follow() && core_ffi::cfg_has_x() {
        (core_ffi::cfg_x() as f64 * scale + 0.5) as i32
    } else {
        (host.screen_width() - host.w) / 2
    };
    let want_y = if !core_ffi::cfg_follow() && core_ffi::cfg_has_y() {
        (core_ffi::cfg_y() as f64 * scale + 0.5) as i32
    } else {
        gap
    };
    host.move_to(want_x, want_y);
    if host.hidden {
        host.map_and_after_map();
    }
}

#[cfg(target_os = "macos")]
fn apply_bar_geometry(host: &mut Host, bar: &BarWindow, _geom: &GeomTracker, _now: Instant) {
    let scale = host.scale;
    let min_w_css = bar.get_content_min_width().max(80.0) as f64;
    let mut w = (min_w_css * scale + 0.5) as i32;
    let h = (bar_height_logical(scale) * scale + 0.5) as i32;
    let gap = (core_ffi::cfg_gap() as f64 * scale + 0.5) as i32;

    if core_ffi::cfg_follow() {
        let cls = core_ffi::cfg_string(cfg_str::TERM_CLASS);
        let title = core_ffi::cfg_string(cfg_str::TERM_TITLE);
        if let Some((tx, ty, tw)) = host.find_target_terminal(&cls, &title) {
            if tw > w {
                w = tw;
            }
            let want_y = (ty - h - gap).max(host.visible_top_px());
            host.resize(w, h, core_ffi::cfg_bar_radius() as f64);
            host.move_to(tx, want_y);
            if host.hidden {
                host.map_and_after_map();
            }
            return;
        }
        host.unmap();
        return;
    }

    if core_ffi::cfg_width() > 0 {
        w = ((core_ffi::cfg_width() as f64) * scale + 0.5) as i32;
    } else if core_ffi::cfg_align() == 2 {
        w = host.screen_width();
    }
    host.resize(w, h, core_ffi::cfg_bar_radius() as f64);
    let want_x = if core_ffi::cfg_has_x() {
        (core_ffi::cfg_x() as f64 * scale + 0.5) as i32
    } else {
        (host.screen_width() - host.w) / 2
    };
    let want_y = if core_ffi::cfg_has_y() {
        (core_ffi::cfg_y() as f64 * scale + 0.5) as i32
    } else {
        host.visible_top_px() + gap
    };
    host.move_to(want_x, want_y);
    if host.hidden {
        host.map_and_after_map();
    }
}

fn build_theme() -> ThemeData {
    let tint = parse_hex_color(&core_ffi::cfg_string(cfg_str::TINT), (0xFB, 0xF2, 0xE2));
    let raw_alpha = core_ffi::cfg_bg_alpha();
    let alpha = if raw_alpha > 0 && raw_alpha <= 255 {
        raw_alpha as u8
    } else {
        110
    };
    let fg = parse_hex_color(&core_ffi::cfg_string(cfg_str::FG), (0x08, 0x08, 0x08));
    let fg_dim = parse_hex_color(&core_ffi::cfg_string(cfg_str::FG_DIM), (0x5A, 0x52, 0x45));
    let pink = parse_hex_color(&core_ffi::cfg_string(cfg_str::PINK), (0xE8, 0xC7, 0xD0));
    let pink_deep = parse_hex_color(
        &core_ffi::cfg_string(cfg_str::PINK_DEEP),
        (0xD4, 0x93, 0xAA),
    );
    let warn = parse_hex_color(&core_ffi::cfg_string(cfg_str::WARN), (0xA0, 0x00, 0x00));
    let good = parse_hex_color(&core_ffi::cfg_string(cfg_str::GOOD), (0x00, 0x64, 0x00));
    let yellow = parse_hex_color(&core_ffi::cfg_string(cfg_str::YELLOW), (0xD8, 0xC7, 0x7A));
    let divider = parse_hex_color(&core_ffi::cfg_string(cfg_str::DIVIDER), (0xD9, 0xCC, 0xB2));
    let icon_hex = core_ffi::cfg_string(cfg_str::ICON_COLOR);
    let icon_rgb = if icon_hex.trim().is_empty() {
        pink_deep
    } else {
        parse_hex_color(&icon_hex, pink_deep)
    };
    let raw_ico_op = core_ffi::cfg_icon_opacity();
    let icon_opacity = if raw_ico_op > 0 && raw_ico_op <= 100 {
        raw_ico_op as f32 / 100.0
    } else {
        0.9
    };
    let radius = core_ffi::cfg_bar_radius().clamp(0, 26) as f32;
    let font_size = {
        let fs = core_ffi::cfg_font_size();
        if fs > 0 { fs as f32 } else { 12.0 }
    };
    let font_family = resolve_font_family(&core_ffi::cfg_string(cfg_str::FONT_FAMILY));

    ThemeData {
        bg: rgb_color(tint, alpha),
        border: rgb_color(divider, (0.55 * 255.0) as u8),
        fg: rgb_color(fg, 255),
        fg_dim: rgb_color(fg_dim, 255),
        pink: rgb_color(pink, 255),
        pink_deep: rgb_color(pink_deep, 255),
        warn: rgb_color(warn, 255),
        good: rgb_color(good, 255),
        yellow: rgb_color(yellow, 255),
        divider: rgb_color(divider, 255),
        icon_color: rgb_color(icon_rgb, 255),
        icon_opacity,
        radius,
        font_family: SharedString::from(font_family),
        font_size,
    }
}

#[allow(clippy::too_many_arguments)]
fn make_chip(
    id: i32,
    icon_cmds: &str,
    icon_glyph: &str,
    wmul: f32,
    icon_color: slint::Color,
    text: String,
    text_color: slint::Color,
    clickable: bool,
    batt: Option<(i32, bool, bool)>,
    tooltip: &str,
) -> ChipData {
    let (is_battery, batt_pct, batt_ac, batt_warn) = match batt {
        Some((p, ac, w)) => (true, p, ac, w),
        None => (false, 0, false, false),
    };
    ChipData {
        id,
        icon_commands: SharedString::from(icon_cmds),
        icon_glyph: SharedString::from(icon_glyph),
        icon_stroke_mul: wmul,
        icon_color,
        has_icon: !icon_cmds.is_empty(),
        is_battery,
        batt_pct,
        batt_ac,
        batt_warn,
        text: SharedString::from(text),
        text_color,
        clickable,
        tooltip: SharedString::from(tooltip),
    }
}

#[allow(clippy::too_many_arguments)]
fn make_builtin_chip(
    id: i32,
    svg_id: i32,
    icons: &HashMap<i32, (String, f32)>,
    icon_color: slint::Color,
    text: String,
    text_color: slint::Color,
    clickable: bool,
    batt: Option<(i32, bool, bool)>,
    tooltip: &str,
) -> ChipData {
    let (cmds, wmul) = icons
        .get(&svg_id)
        .map(|(s, w)| (s.as_str(), *w))
        .unwrap_or(("", 1.0));
    make_chip(
        id, cmds, "", wmul, icon_color, text, text_color, clickable, batt, tooltip,
    )
}

fn resolve_custom_icon(
    spec: &str,
    icons: &HashMap<i32, (String, f32)>,
    user_icons: &[UserIconCfg],
) -> (String, f32, String) {
    let named: &[(&str, i32)] = &[
        ("bolt", SVG_BOLT),
        ("bow", SVG_BOW),
        ("diamond", SVG_DIAMOND),
        ("gauge", SVG_GAUGE),
        ("clock", SVG_CLOCK),
        ("gpu", SVG_GPU),
        ("cpu", SVG_CPU),
        ("temp", SVG_TEMP),
        ("ram", SVG_RAM),
        ("vol", SVG_VOL),
        ("mute", SVG_MUTE),
        ("bat", SVG_BAT),
    ];
    for &(name, id) in named {
        if spec.eq_ignore_ascii_case(name)
            && let Some((cmds, w)) = icons.get(&id)
        {
            return (cmds.clone(), *w, String::new());
        }
    }
    for ui in user_icons {
        if ui.name.eq_ignore_ascii_case(spec) {
            return (ui.d.clone(), ui.w, String::new());
        }
    }
    if let Some(hex) = spec.strip_prefix("U+").or_else(|| spec.strip_prefix("u+"))
        && let Ok(cp) = u32::from_str_radix(hex.trim(), 16)
        && let Some(ch) = char::from_u32(cp)
    {
        return (String::new(), 1.0, ch.to_string());
    }
    if let Some(ch) = spec.chars().next() {
        return (String::new(), 1.0, ch.to_string());
    }
    (String::new(), 1.0, String::new())
}

#[allow(clippy::too_many_arguments)]
fn populate_chips(
    bar: &BarWindow,
    icons: &HashMap<i32, (String, f32)>,
    user_icons: &[UserIconCfg],
    custom_state: &custom::CustomState,
    theme: &ThemeData,
    m: &core_ffi::OsMetrics,
    tok_ready: bool,
    tok_today: i64,
) {
    let mut left = Vec::new();
    let mut right = Vec::new();

    if core_ffi::cfg_shortcut_enabled() {
        let label = core_ffi::cfg_string(cfg_str::SHORTCUT_LABEL);
        let cmd = core_ffi::cfg_string(cfg_str::SHORTCUT_CMD);
        let tip = if cmd.trim().is_empty() {
            "Shortcut (set modules.shortcut.command in the config)".to_string()
        } else {
            format!("Run: {cmd}")
        };
        left.push(make_builtin_chip(
            SVG_BOLT,
            SVG_BOLT,
            icons,
            theme.icon_color,
            label,
            theme.fg,
            !cmd.trim().is_empty(),
            None,
            &tip,
        ));
    }

    if core_ffi::cfg_pet_enabled() {
        let label = core_ffi::cfg_string(cfg_str::PET_LABEL);
        let running = m.pet_running != 0;
        let state = if running { "on" } else { "off" };
        let txt = if label.is_empty() {
            state.to_string()
        } else {
            format!("{label} {state}")
        };
        left.push(make_builtin_chip(
            SVG_BOW,
            SVG_BOW,
            icons,
            theme.icon_color,
            txt,
            if running { theme.good } else { theme.fg_dim },
            true,
            None,
            "",
        ));
    }

    if core_ffi::cfg_tokens_enabled() {
        let txt = fmt_tokens(if tok_ready { tok_today } else { -1 });
        left.push(make_builtin_chip(
            SVG_DIAMOND,
            SVG_DIAMOND,
            icons,
            theme.yellow,
            txt,
            theme.fg_dim,
            true,
            None,
            "Token usage today",
        ));
    }

    if core_ffi::subs_enabled() {
        let stale = core_ffi::subs_chip_stale();
        let rem = core_ffi::subs_chip_rem();
        let mut tip_text = "Subscription plan remaining".to_string();
        let (txt, col) = if rem == -1 {
            ("\u{2014}".to_string(), theme.fg_dim)
        } else if stale {
            ("stale".to_string(), theme.fg_dim)
        } else {
            let (r2, t, tip) = core_ffi::subs_chip_rotated();
            if !tip.is_empty() {
                tip_text = tip;
            }
            let c = if r2 > 70 {
                theme.good
            } else if r2 > 30 {
                theme.fg_dim
            } else {
                theme.warn
            };
            (t, c)
        };
        left.push(make_builtin_chip(
            SVG_GAUGE,
            SVG_GAUGE,
            icons,
            theme.icon_color,
            txt,
            col,
            true,
            None,
            &tip_text,
        ));
    }

    for (ci, cc) in custom_state.configs().iter().enumerate() {
        if !cc.enabled {
            continue;
        }
        let (txt, warn) = custom_state.display_and_warn(ci, cc);
        let (cmds, wmul, glyph) = resolve_custom_icon(&cc.icon, icons, user_icons);
        let tcol = if warn {
            theme.warn
        } else if !cc.color.trim().is_empty() {
            rgb_color(parse_hex_color(&cc.color, (0x08, 0x08, 0x08)), 255)
        } else {
            theme.fg
        };
        let tip = if !cc.title.trim().is_empty() {
            cc.title.as_str()
        } else if !cc.label.trim().is_empty() {
            cc.label.as_str()
        } else {
            "Custom chip"
        };
        left.push(make_chip(
            CUSTOM_ID_BASE + ci as i32,
            &cmds,
            &glyph,
            wmul,
            theme.icon_color,
            txt,
            tcol,
            !cc.command.trim().is_empty(),
            None,
            tip,
        ));
    }

    if core_ffi::cfg_mod_gpu() && m.gpu >= 0.0 {
        right.push(make_builtin_chip(
            SVG_GPU,
            SVG_GPU,
            icons,
            theme.icon_color,
            format!("{}%", (m.gpu + 0.5) as i32),
            theme.fg,
            false,
            None,
            "GPU usage",
        ));
    }

    if core_ffi::cfg_mod_cpu() {
        let (txt, col) = if m.cpu >= 0.0 {
            let warn_at = core_ffi::cfg_cpu_warn_at();
            let hot = warn_at > 0 && m.cpu >= warn_at as f64;
            (
                format!("{}%", (m.cpu + 0.5) as i32),
                if hot { theme.warn } else { theme.fg },
            )
        } else {
            ("\u{2014}".to_string(), theme.fg_dim)
        };
        right.push(make_builtin_chip(
            SVG_CPU,
            SVG_CPU,
            icons,
            theme.icon_color,
            txt,
            col,
            false,
            None,
            "CPU usage",
        ));
    }

    if core_ffi::cfg_mod_temp() {
        let (txt, col) = if m.temp_c >= 0.0 {
            let warn_at = core_ffi::cfg_temp_warn_at();
            let hot = warn_at > 0 && m.temp_c >= warn_at as f64;
            let s = if ((m.temp_c * 10.0) as i32) % 10 == 0 {
                format!("{}\u{00B0}C", m.temp_c as i32)
            } else {
                format!("{:.1}\u{00B0}C", m.temp_c)
            };
            (s, if hot { theme.warn } else { theme.fg })
        } else {
            ("\u{2014}".to_string(), theme.fg_dim)
        };
        right.push(make_builtin_chip(
            SVG_TEMP,
            SVG_TEMP,
            icons,
            theme.icon_color,
            txt,
            col,
            false,
            None,
            "CPU temperature",
        ));
    }

    if core_ffi::cfg_mod_ram() {
        let (txt, col) = if m.ram >= 0.0 {
            let warn_at = core_ffi::cfg_ram_warn_at();
            let hot = warn_at > 0 && m.ram >= warn_at as f64;
            (
                format!("{}%", (m.ram + 0.5) as i32),
                if hot { theme.warn } else { theme.fg },
            )
        } else {
            ("\u{2014}".to_string(), theme.fg_dim)
        };
        right.push(make_builtin_chip(
            SVG_RAM,
            SVG_RAM,
            icons,
            theme.icon_color,
            txt,
            col,
            false,
            None,
            "Memory usage",
        ));
    }

    if core_ffi::cfg_mod_vol() {
        let (svg, txt, col) = if m.volume >= 0 {
            let muted = m.volume == 0;
            (
                if muted { SVG_MUTE } else { SVG_VOL },
                format!("{}%", m.volume),
                if muted { theme.fg_dim } else { theme.fg },
            )
        } else {
            (SVG_VOL, "\u{2014}".to_string(), theme.fg_dim)
        };
        right.push(make_builtin_chip(
            svg,
            svg,
            icons,
            theme.icon_color,
            txt,
            col,
            false,
            None,
            "Volume",
        ));
    }

    if core_ffi::cfg_mod_batt() {
        let (txt, col, batt) = if m.batt_valid != 0 {
            let low = m.batt_pct <= 20;
            let ac = m.batt_ac != 0;
            let c = if ac {
                theme.good
            } else if low {
                theme.warn
            } else {
                theme.fg
            };
            (format!("{}%", m.batt_pct), c, Some((m.batt_pct, ac, low)))
        } else {
            ("AC".to_string(), theme.fg_dim, None)
        };
        right.push(make_builtin_chip(
            SVG_BAT,
            SVG_BAT,
            icons,
            theme.icon_color,
            txt,
            col,
            false,
            batt,
            "Battery",
        ));
    }

    if core_ffi::cfg_mod_clock() {
        let fmt = core_ffi::cfg_string(cfg_str::CLOCK_FORMAT);
        let txt = fmt_clock(&fmt, m.clock_now);
        right.push(make_builtin_chip(
            SVG_CLOCK,
            SVG_CLOCK,
            icons,
            theme.icon_color,
            txt,
            theme.fg,
            false,
            None,
            "Local time",
        ));
    }

    bar.set_left_chips(ModelRc::new(VecModel::from(left)));
    bar.set_right_chips(ModelRc::new(VecModel::from(right)));
}

#[cfg(target_os = "linux")]
fn autostart_enabled() -> Option<bool> {
    let out = Command::new("systemctl")
        .args(["--user", "is-enabled", "chocobar"])
        .output()
        .ok()?;
    let word = String::from_utf8_lossy(&out.stdout);
    match word.split_whitespace().next().unwrap_or("") {
        "enabled" | "enabled-runtime" => Some(true),
        "disabled" => Some(false),
        _ => None,
    }
}

#[cfg(target_os = "windows")]
fn autostart_enabled() -> Option<bool> {
    platform::windows_win32::autostart_enabled()
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
fn autostart_enabled() -> Option<bool> {
    None
}

#[cfg(target_os = "linux")]
fn autostart_toggle() {
    if let Some(enabled) = autostart_enabled() {
        let _ = Command::new("systemctl")
            .args([
                "--user",
                if enabled { "disable" } else { "enable" },
                "chocobar",
            ])
            .status();
    }
}

#[cfg(target_os = "windows")]
fn autostart_toggle() {
    let on = !autostart_enabled().unwrap_or(false);
    platform::windows_win32::autostart_set(on);
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
fn autostart_toggle() {}

fn spawn_detached(prog: &str, arg: Option<&str>) {
    let mut cmd = Command::new(prog);
    if let Some(a) = arg {
        cmd.arg(a);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let _ = cmd.spawn();
}

fn open_path(target: &str) {
    #[cfg(target_os = "windows")]
    {
        let _ = Command::new("cmd")
            .args(["/C", "start", "", target])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
    #[cfg(not(target_os = "windows"))]
    {
        spawn_detached("xdg-open", Some(target));
    }
}

fn open_menu(host: &Host, at_x: i32, at_y: i32, theme: &ThemeData) -> i32 {
    let tint = parse_hex_color(&core_ffi::cfg_string(cfg_str::TINT), (0xE8, 0xD8, 0xC3));
    let bar_alpha = core_ffi::cfg_bg_alpha();
    let fg = parse_hex_color(&core_ffi::cfg_string(cfg_str::FG), (0x08, 0x08, 0x08));
    let div = parse_hex_color(&core_ffi::cfg_string(cfg_str::DIVIDER), (0xD9, 0xCC, 0xB2));
    let acc = parse_hex_color(
        &core_ffi::cfg_string(cfg_str::PINK_DEEP),
        (0xD4, 0x93, 0xAA),
    );
    let pink = parse_hex_color(&core_ffi::cfg_string(cfg_str::PINK), (0xF0, 0xDE, 0xE4));
    let menu_rgb = format::menu_bg_color(tint, bar_alpha);
    let hover_rgb = blend_rgb(menu_rgb, pink, 90);
    let border_rgb = blend_rgb(div, (255, 255, 255), 50);
    let start_checked = autostart_enabled().unwrap_or(false);

    let sw = platform::prepare_next_window();
    let Ok(menu_win) = MenuWindow::new() else {
        return MENU_NONE;
    };
    let _ = menu_win.show();
    menu_win.set_bg(rgb_color(menu_rgb, 232));
    menu_win.set_border(rgb_color(border_rgb, 210));
    menu_win.set_fg(rgb_color(fg, 255));
    menu_win.set_divider(rgb_color(div, 140));
    menu_win.set_accent(rgb_color(acc, 255));
    menu_win.set_hover_bg(rgb_color(hover_rgb, 225));
    menu_win.set_font_family(theme.font_family.clone());
    menu_win.set_font_size(9.0);
    menu_win.set_radius(8.0);

    let rows: Vec<MenuRowData> = MENU_ITEMS
        .iter()
        .map(|it| MenuRowData {
            id: it.id,
            label: SharedString::from(it.label),
            is_separator: it.separator,
            checked: it.id == MENU_AUTO_START && start_checked,
        })
        .collect();
    menu_win.set_rows(ModelRc::new(VecModel::from(rows)));

    host.run_popup_menu(at_x, at_y, 158.0, 8.0, &menu_win, &sw)
}

fn open_token_board(host: &Host, last_scan_epoch: i64) -> ActiveBoard {
    let sw = platform::prepare_next_window();
    let win = TokenDashWindow::new().expect("create TokenDashWindow");
    win.show().expect("show TokenDashWindow");

    let selected_day = Rc::new(Cell::new(-1i32));
    let dirty_data = Rc::new(Cell::new(false));
    let pending_close = Rc::new(Cell::new(false));
    let pending_refresh = Rc::new(Cell::new(false));

    {
        let c = pending_close.clone();
        win.on_close_clicked(move || c.set(true));
    }
    {
        let r = pending_refresh.clone();
        win.on_refresh_clicked(move || r.set(true));
    }
    {
        let sd = selected_day.clone();
        let dd = dirty_data.clone();
        win.on_day_clicked(move |db| {
            let cur = sd.get();
            sd.set(if cur == db { -1 } else { db });
            dd.set(true);
        });
    }
    {
        let sd = selected_day.clone();
        let dd = dirty_data.clone();
        win.on_clear_selection(move || {
            if sd.get() >= 0 {
                sd.set(-1);
                dd.set(true);
            }
        });
    }
    {
        let wweak = win.as_weak();
        win.on_cell_hovered(move |idx| {
            if let Some(w) = wweak.upgrade() {
                w.set_hovered_cell_idx(idx);
                if idx >= 0 {
                    let cells = w.get_heat_cells();
                    if let Some(cell) = cells.row_data(idx as usize)
                        && cell.valid
                    {
                        w.set_tooltip_text(SharedString::from(format!(
                            "{} · {}",
                            cell.date_label, cell.total_label
                        )));
                        // Main layout: padT(12) + titlebar(33) + gap(11) + stats(62) + gap(11) + gridY(44).
                        let tx = 18.0 + 38.0 + cell.col as f32 * 19.0 - 63.0;
                        let ty =
                            12.0 + 33.0 + 11.0 + 62.0 + 11.0 + 44.0 + cell.row as f32 * 19.0 - 26.0;
                        w.set_tooltip_x(tx);
                        w.set_tooltip_y(ty);
                    } else {
                        w.set_tooltip_text(SharedString::new());
                    }
                } else {
                    w.set_tooltip_text(SharedString::new());
                }
            }
        });
    }

    let shown_ver = core_ffi::tok_data_version();
    boards::populate_token_dash(&win, -1, last_scan_epoch, false);

    let mut handle = host.open_board(
        "Token Usage",
        "chocobar-dash",
        core_ffi::cfg_dash_w(),
        core_ffi::cfg_dash_h(),
    );
    host.board_present_slint(&mut handle, &sw);
    let fit_h = win.get_content_height().max(260.0) as f64;
    let prev_h = handle.h;
    host.board_fit_and_center(&mut handle, fit_h, BOARD_RADIUS_CSS, true);
    if handle.h != prev_h {
        host.board_present_slint(&mut handle, &sw);
    }
    host.board_map(&handle);

    ActiveBoard::Token {
        handle,
        win,
        sw,
        selected_day,
        dirty_data,
        pending_close,
        pending_refresh,
        shown_ver,
    }
}

fn open_subs_board(host: &Host) -> ActiveBoard {
    let sw = platform::prepare_next_window();
    let win = SubsBoardWindow::new().expect("create SubsBoardWindow");
    win.show().expect("show SubsBoardWindow");

    let pending_close = Rc::new(Cell::new(false));
    let pending_refresh = Rc::new(Cell::new(false));
    {
        let c = pending_close.clone();
        win.on_close_clicked(move || c.set(true));
    }
    {
        let r = pending_refresh.clone();
        win.on_refresh_clicked(move || r.set(true));
    }

    let shown_epoch = core_ffi::subs_fetched_epoch_ms();
    boards::populate_subs_board(&win, false);

    let mut handle = host.open_board(
        "Subscriptions",
        "chocobar-subs",
        core_ffi::cfg_subs_w(),
        core_ffi::cfg_subs_h(),
    );
    host.board_present_slint(&mut handle, &sw);
    let fit_h = win.get_content_height().max(220.0) as f64;
    let prev_h = handle.h;
    host.board_fit_and_center(&mut handle, fit_h, BOARD_RADIUS_CSS, true);
    if handle.h != prev_h {
        host.board_present_slint(&mut handle, &sw);
    }
    host.board_map(&handle);

    ActiveBoard::Subs {
        handle,
        win,
        sw,
        pending_close,
        pending_refresh,
        shown_epoch,
        busy_until: None,
        busy_from_epoch: shown_epoch,
    }
}

fn toggle_board(active: &mut Option<ActiveBoard>, kind: i32, host: &Host, last_scan_epoch: i64) {
    if let Some(cur) = active.take() {
        let same = cur.kind() == kind;
        host.close_board(match cur {
            ActiveBoard::Token { handle, .. } | ActiveBoard::Subs { handle, .. } => handle,
        });
        if same {
            return;
        }
    }
    *active = Some(if kind == 2 {
        open_subs_board(host)
    } else {
        open_token_board(host, last_scan_epoch)
    });
}

fn reload_config(cfg_path: &str, geom: &mut GeomTracker) -> Option<FileId> {
    let before = file_id(cfg_path);
    core_ffi::load_config(cfg_path);
    core_ffi::subs_set_rotate_sec(core_ffi::cfg_subs_rotate_sec());
    #[cfg(target_os = "linux")]
    {
        let cls = core_ffi::cfg_string(cfg_str::TERM_CLASS);
        let title = core_ffi::cfg_string(cfg_str::TERM_TITLE);
        core_ffi::geom_set_filter(&cls, &title);
    }
    geom.invalidate_if_filter_mismatch();
    let after = file_id(cfg_path);
    if before == after { after } else { before }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let mut cfg_path = default_config_path();
    let mut startup_board: i32 = 0;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--version" => {
                use std::io::Write;
                #[cfg(target_os = "windows")]
                platform::windows_win32::attach_parent_console();
                let ver =
                    option_env!("CHOCOBAR_SLINT_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"));
                let _ = writeln!(std::io::stdout(), "{ver}");
                return;
            }
            "--help" | "-h" => {
                use std::io::Write;
                #[cfg(target_os = "windows")]
                platform::windows_win32::attach_parent_console();
                let mut out = std::io::stdout();
                let _ = writeln!(
                    out,
                    "chocobar-slint [--config PATH] [--open-dash|--open-subs]"
                );
                let _ = writeln!(
                    out,
                    "  Rust + Slint unified UI over the shared Chocobar C core"
                );
                let _ = writeln!(out, "  --version    print version and exit");
                let _ = writeln!(out, "  --open-dash  open Token Usage board on startup");
                let _ = writeln!(out, "  --open-subs  open Subscriptions board on startup");
                return;
            }
            "--open-dash" => startup_board = 1,
            "--open-subs" => startup_board = 2,
            "--config" if i + 1 < args.len() => {
                cfg_path = args[i + 1].clone();
                i += 1;
            }
            s if s.starts_with("--config=") => {
                cfg_path = s["--config=".len()..].to_string();
            }
            _ => {}
        }
        i += 1;
    }

    #[cfg(unix)]
    unsafe {
        libc::signal(libc::SIGINT, on_signal as *const () as libc::sighandler_t);
        libc::signal(libc::SIGTERM, on_signal as *const () as libc::sighandler_t);
    }

    let _instance_guard = match instance::acquire() {
        Some(g) => g,
        None => {
            eprintln!("chocobar-slint: another instance is already running");
            return;
        }
    };

    core_ffi::init_core();
    let mut geom = GeomTracker::new();
    let mut cfg_id = reload_config(&cfg_path, &mut geom);
    core_ffi::subs_start();
    if core_ffi::cfg_check_updates() {
        core_ffi::upd_start();
    }
    #[cfg(target_os = "windows")]
    platform::windows_win32::autostart_heal();

    #[cfg(target_os = "linux")]
    if env::var_os("CHOCOBAR_NO_SELFHEAL").is_none() {
        core_ffi::kwin_self_heal();
    }

    if let Err(e) = platform::install_platform() {
        eprintln!("chocobar-slint: failed to install Slint platform: {e}");
        std::process::exit(1);
    }

    let icons: HashMap<i32, (String, f32)> = [
        SVG_BOW,
        SVG_DIAMOND,
        SVG_GAUGE,
        SVG_BOLT,
        SVG_CLOCK,
        SVG_GPU,
        SVG_CPU,
        SVG_TEMP,
        SVG_RAM,
        SVG_VOL,
        SVG_MUTE,
        SVG_BAT,
    ]
    .into_iter()
    .map(|id| (id, core_ffi::svg_icon_commands(id)))
    .collect();
    let mut user_icons = core_ffi::user_icons();
    let custom_state = custom::CustomState::new();

    let bar_sw = platform::prepare_next_window();
    let bar = BarWindow::new().expect("create Slint BarWindow");
    bar.show().expect("show Slint BarWindow");

    let tip_sw = platform::prepare_next_window();
    let tip_win = TooltipWindow::new().expect("create Slint TooltipWindow");
    let _ = tip_win.show();
    let mut shown_tip_id: i32 = -1;
    let mut shown_tip_text = String::new();

    let hovered_id = Rc::new(Cell::new(-1i32));
    {
        let bar_weak = bar.as_weak();
        let hcell = hovered_id.clone();
        bar.on_chip_hovered(move |id, on| {
            let next = if on {
                id
            } else if hcell.get() == id {
                -1
            } else {
                hcell.get()
            };
            hcell.set(next);
            if let Some(b) = bar_weak.upgrade() {
                b.set_hovered_chip_id(next);
            }
        });
    }
    let pending_click = Rc::new(Cell::new(-1i32));
    {
        let pcell = pending_click.clone();
        bar.on_chip_clicked(move |id| pcell.set(id));
    }

    core_ffi::metrics_prime();
    let mut metrics = core_ffi::metrics_poll();
    let mut tok_ready = false;
    let mut tok_today = -1i64;
    let mut last_scan: Option<Instant> = None;
    let mut last_scan_epoch: i64 = 0;

    let scan_if_due = |now: Instant,
                       force: bool,
                       last_scan: &mut Option<Instant>,
                       last_scan_epoch: &mut i64,
                       tok_ready: &mut bool,
                       tok_today: &mut i64| {
        let sec = core_ffi::cfg_rescan_sec().max(1) as u64;
        if !force
            && *tok_ready
            && let Some(prev) = *last_scan
            && now.duration_since(prev) < Duration::from_secs(sec)
        {
            return;
        }
        core_ffi::scan_tokens();
        *last_scan = Some(now);
        *last_scan_epoch = core_ffi::now_sec();
        *tok_ready = true;
        *tok_today = core_ffi::tok_today();
    };

    scan_if_due(
        Instant::now(),
        true,
        &mut last_scan,
        &mut last_scan_epoch,
        &mut tok_ready,
        &mut tok_today,
    );
    let mut theme = build_theme();
    bar.set_theme(theme.clone());
    populate_chips(
        &bar,
        &icons,
        &user_icons,
        &custom_state,
        &theme,
        &metrics,
        tok_ready,
        tok_today,
    );

    let mut host = match Host::open(400, 30) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("chocobar-slint: {e}");
            std::process::exit(1);
        }
    };
    host.sync_tray(core_ffi::cfg_show_tray(), "Chocobar");

    #[cfg(target_os = "linux")]
    if GeomTracker::is_following() {
        for _ in 0..70 {
            geom.pump(Instant::now());
            if geom.last_report.valid != 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    bar_sw.dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged {
        scale_factor: host.scale as f32,
    });
    apply_bar_geometry(&mut host, &bar, &geom, Instant::now());
    if !host.hidden {
        host.map_and_after_map();
    }
    host.apply_shape(core_ffi::cfg_bar_radius() as f64);
    host.present_slint(&bar_sw);

    let mut active_board: Option<ActiveBoard> = None;
    if startup_board == 1 || startup_board == 2 {
        toggle_board(&mut active_board, startup_board, &host, last_scan_epoch);
    }

    #[cfg(target_os = "linux")]
    let wm_delete_atom =
        unsafe { x11::xlib::XInternAtom(host.dpy, c"WM_DELETE_WINDOW".as_ptr(), 0) };
    let mut events = Vec::new();
    let mut swallow_release = false;
    let mut last_tick = Instant::now();
    let mut last_cfg_check = Instant::now();

    while !QUIT.load(Ordering::Relaxed) {
        let now = Instant::now();
        let wait_ms = Duration::from_secs(1)
            .saturating_sub(now.duration_since(last_tick))
            .as_millis()
            .min(1000) as i32;

        #[cfg(target_os = "linux")]
        let board_key = active_board
            .as_ref()
            .map(|b| (b.handle().win, wm_delete_atom));
        #[cfg(not(target_os = "linux"))]
        let board_key = active_board.as_ref().map(|b| b.handle().win);

        host.wait_or_drain_routed(wait_ms, board_key, &mut events);

        let mut need_bar_paint = false;
        let mut need_board_paint = false;
        let mut close_board_now = false;
        let mut pending_board_toggle: i32 = 0;

        for ev in events.drain(..) {
            match ev {
                RoutedEvent::Board(bev) => {
                    let Some(board) = active_board.as_mut() else {
                        continue;
                    };
                    match bev {
                        BoardEvent::Expose => need_board_paint = true,
                        BoardEvent::CloseRequested => close_board_now = true,
                        BoardEvent::KeyPress { keysym } => {
                            if keysym == 0xff1b || keysym == 0x71 {
                                close_board_now = true;
                            }
                        }
                        BoardEvent::Moved { x, y } => {
                            let bh = board.handle_mut();
                            bh.x = x;
                            bh.y = y;
                        }
                        BoardEvent::Configure { w, h } => {
                            let bh = board.handle_mut();
                            if w != bh.w || h != bh.h {
                                host.board_sync_size(bh, w, h, BOARD_RADIUS_CSS);
                                need_board_paint = true;
                            }
                        }
                        BoardEvent::Motion {
                            x,
                            y,
                            x_root,
                            y_root,
                        } => {
                            if board.handle().dragging {
                                host.board_drag_move(board.handle_mut(), x_root, y_root);
                            } else {
                                platform::dispatch_pointer_move(board.sw(), host.scale, x, y);
                                need_board_paint = true;
                            }
                        }
                        BoardEvent::Leave => {
                            if !board.handle().dragging {
                                platform::dispatch_pointer_exit(board.sw());
                                need_board_paint = true;
                            }
                        }
                        BoardEvent::ButtonPress {
                            button,
                            x,
                            y,
                            x_root,
                            y_root,
                        } => {
                            if button == 1 {
                                let tb_px = (44.0 * host.scale) as i32;
                                let right_btns_x = board.handle().w - (112.0 * host.scale) as i32;
                                if y < tb_px && x < right_btns_x {
                                    host.board_begin_drag(board.handle_mut(), x_root, y_root);
                                } else {
                                    platform::dispatch_pointer_press(board.sw(), host.scale, x, y);
                                    need_board_paint = true;
                                }
                            }
                        }
                        BoardEvent::ButtonRelease { button, x, y } => {
                            if button == 1 {
                                if board.handle().dragging {
                                    host.board_end_drag(board.handle_mut());
                                } else {
                                    platform::dispatch_pointer_release(
                                        board.sw(),
                                        host.scale,
                                        x,
                                        y,
                                    );
                                    need_board_paint = true;
                                }
                            }
                        }
                    }
                }
                RoutedEvent::Bar(bev) => match bev {
                    BarEvent::Expose => need_bar_paint = true,
                    BarEvent::Configure { w, h } => {
                        if w != host.w || h != host.h {
                            host.sync_size(w, h, core_ffi::cfg_bar_radius() as f64);
                            need_bar_paint = true;
                        }
                    }
                    BarEvent::Motion {
                        x,
                        y,
                        x_root,
                        y_root,
                    } => {
                        let prev_h = hovered_id.get();
                        platform::dispatch_pointer_move(&bar_sw, host.scale, x, y);
                        let cur_h = hovered_id.get();
                        let mut found_click = false;
                        let mut found_tip = String::new();
                        if cur_h >= 0 {
                            let left = bar.get_left_chips();
                            for k in 0..left.row_count() {
                                if let Some(c) = left.row_data(k)
                                    && c.id == cur_h
                                {
                                    found_click = c.clickable;
                                    found_tip = c.tooltip.to_string();
                                    break;
                                }
                            }
                            if found_tip.is_empty() && !found_click {
                                let right = bar.get_right_chips();
                                for k in 0..right.row_count() {
                                    if let Some(c) = right.row_data(k)
                                        && c.id == cur_h
                                    {
                                        found_click = c.clickable;
                                        found_tip = c.tooltip.to_string();
                                        break;
                                    }
                                }
                            }
                        }
                        host.set_cursor_hand(found_click);
                        if !found_tip.is_empty() {
                            if cur_h != shown_tip_id || found_tip != shown_tip_text {
                                host.show_tooltip(&found_tip, x_root, y_root, &tip_win, &tip_sw);
                                shown_tip_id = cur_h;
                                shown_tip_text = found_tip;
                            }
                        } else if shown_tip_id != -1 {
                            host.hide_tooltip();
                            shown_tip_id = -1;
                            shown_tip_text.clear();
                        }
                        if cur_h != prev_h {
                            need_bar_paint = true;
                        }
                    }
                    BarEvent::Leave => {
                        let prev_h = hovered_id.get();
                        platform::dispatch_pointer_exit(&bar_sw);
                        hovered_id.set(-1);
                        bar.set_hovered_chip_id(-1);
                        host.set_cursor_hand(false);
                        if shown_tip_id != -1 {
                            host.hide_tooltip();
                            shown_tip_id = -1;
                            shown_tip_text.clear();
                        }
                        if prev_h != -1 {
                            need_bar_paint = true;
                        }
                    }
                    BarEvent::ButtonPress { button, x, y } => {
                        swallow_release = false;
                        if button == 3 && shown_tip_id != -1 {
                            host.hide_tooltip();
                            shown_tip_id = -1;
                            shown_tip_text.clear();
                        }
                        if button == 1 {
                            platform::dispatch_pointer_left(&bar_sw, host.scale, x, y);
                            let hit = pending_click.replace(-1);
                            if hit == SVG_BOLT {
                                let cmd = core_ffi::cfg_string(cfg_str::SHORTCUT_CMD);
                                custom::exec_shell_detached(&cmd);
                            } else if hit == SVG_BOW {
                                let path = core_ffi::cfg_string(cfg_str::PET_PATH);
                                if core_ffi::pet_usable(&path) {
                                    if core_ffi::pet_running(&path) {
                                        core_ffi::pet_stop(&path);
                                    } else {
                                        spawn_detached(&path, None);
                                    }
                                }
                            } else if hit == SVG_DIAMOND {
                                pending_board_toggle = 1;
                            } else if hit == SVG_GAUGE {
                                pending_board_toggle = 2;
                            } else if hit >= CUSTOM_ID_BASE {
                                custom_state.click((hit - CUSTOM_ID_BASE) as usize);
                                populate_chips(
                                    &bar,
                                    &icons,
                                    &user_icons,
                                    &custom_state,
                                    &theme,
                                    &metrics,
                                    tok_ready,
                                    tok_today,
                                );
                            }
                            need_bar_paint = true;
                        }
                    }
                    BarEvent::TrayClick {
                        button,
                        x_root,
                        y_root,
                    } => {
                        if button == 1 {
                            pending_board_toggle = 1;
                        } else if button == 3 {
                            host.hide_tooltip();
                            shown_tip_id = -1;
                            shown_tip_text.clear();
                            let choice = open_menu(&host, x_root, y_root, &theme);
                            match choice {
                                MENU_TOKEN_DASH => pending_board_toggle = 1,
                                MENU_SUBS_DASH => pending_board_toggle = 2,
                                MENU_AUTO_START => autostart_toggle(),
                                MENU_EDIT => open_path(&cfg_path),
                                MENU_OPEN_DIR => open_path(&config_dir_of(&cfg_path)),
                                MENU_UPDATES => {
                                    open_path(
                                        "https://github.com/mnsky-tyan/chocobar/releases/latest",
                                    );
                                }
                                MENU_RELOAD => {
                                    cfg_id = reload_config(&cfg_path, &mut geom);
                                    user_icons = core_ffi::user_icons();
                                    custom_state.reload();
                                    theme = build_theme();
                                    bar.set_theme(theme.clone());
                                    populate_chips(
                                        &bar,
                                        &icons,
                                        &user_icons,
                                        &custom_state,
                                        &theme,
                                        &metrics,
                                        tok_ready,
                                        tok_today,
                                    );
                                    apply_bar_geometry(&mut host, &bar, &geom, Instant::now());
                                    need_board_paint = true;
                                }
                                MENU_QUIT => QUIT.store(true, Ordering::Relaxed),
                                _ => {}
                            }
                            need_bar_paint = true;
                        }
                    }
                    BarEvent::ButtonRelease {
                        button,
                        x_root,
                        y_root,
                    } => {
                        if button == 3 {
                            if swallow_release {
                                swallow_release = false;
                                continue;
                            }
                            host.hide_tooltip();
                            shown_tip_id = -1;
                            shown_tip_text.clear();
                            let choice = open_menu(&host, x_root, y_root, &theme);
                            match choice {
                                MENU_DISMISSED_BY_PRESS => swallow_release = true,
                                MENU_TOKEN_DASH => pending_board_toggle = 1,
                                MENU_SUBS_DASH => pending_board_toggle = 2,
                                MENU_AUTO_START => autostart_toggle(),
                                MENU_EDIT => {
                                    #[cfg(not(target_os = "windows"))]
                                    {
                                        if let Ok(ed) = env::var("EDITOR")
                                            && !ed.is_empty()
                                        {
                                            spawn_detached(&ed, Some(&cfg_path));
                                        } else {
                                            open_path(&cfg_path);
                                        }
                                    }
                                    #[cfg(target_os = "windows")]
                                    open_path(&cfg_path);
                                }
                                MENU_OPEN_DIR => open_path(&config_dir_of(&cfg_path)),
                                MENU_UPDATES => {
                                    open_path(
                                        "https://github.com/mnsky-tyan/chocobar/releases/latest",
                                    );
                                }
                                MENU_RELOAD => {
                                    cfg_id = reload_config(&cfg_path, &mut geom);
                                    user_icons = core_ffi::user_icons();
                                    custom_state.reload();
                                    theme = build_theme();
                                    bar.set_theme(theme.clone());
                                    populate_chips(
                                        &bar,
                                        &icons,
                                        &user_icons,
                                        &custom_state,
                                        &theme,
                                        &metrics,
                                        tok_ready,
                                        tok_today,
                                    );
                                    apply_bar_geometry(&mut host, &bar, &geom, Instant::now());
                                    need_board_paint = true;
                                }
                                MENU_QUIT => QUIT.store(true, Ordering::Relaxed),
                                _ => {}
                            }
                            need_bar_paint = true;
                        }
                    }
                },
            }
        }

        if let Some(board) = active_board.as_mut() {
            match board {
                ActiveBoard::Token {
                    handle,
                    win,
                    sw,
                    selected_day,
                    dirty_data,
                    pending_close,
                    pending_refresh,
                    shown_ver,
                } => {
                    if pending_close.replace(false) {
                        close_board_now = true;
                    }
                    if pending_refresh.replace(false) {
                        win.set_busy(true);
                        scan_if_due(
                            Instant::now(),
                            true,
                            &mut last_scan,
                            &mut last_scan_epoch,
                            &mut tok_ready,
                            &mut tok_today,
                        );
                        dirty_data.set(true);
                        need_bar_paint = true;
                    }
                    let cur_ver = core_ffi::tok_data_version();
                    if dirty_data.replace(false) || cur_ver != *shown_ver {
                        *shown_ver = cur_ver;
                        boards::populate_token_dash(
                            win,
                            selected_day.get(),
                            last_scan_epoch,
                            false,
                        );
                        // Force one layout/render pass before reading content-height so growing back
                        // from a sparse scoped day to all days never reads the stale slim height.
                        host.board_present_slint(handle, sw);
                        let fit_h = win.get_content_height().max(260.0) as f64;
                        let prev_h = handle.h;
                        host.board_fit_and_center(handle, fit_h, BOARD_RADIUS_CSS, false);
                        need_board_paint = handle.h != prev_h;
                    }
                }
                ActiveBoard::Subs {
                    handle,
                    win,
                    sw,
                    pending_close,
                    pending_refresh,
                    shown_epoch,
                    busy_until,
                    busy_from_epoch,
                } => {
                    if pending_close.replace(false) {
                        close_board_now = true;
                    }
                    if pending_refresh.replace(false) {
                        *busy_from_epoch = core_ffi::subs_fetched_epoch_ms();
                        *busy_until = Some(Instant::now() + Duration::from_secs(12));
                        core_ffi::subs_refetch_now();
                        win.set_busy(true);
                        need_board_paint = true;
                    }
                    let cur_ep = core_ffi::subs_fetched_epoch_ms();
                    let still_busy = if let Some(deadline) = *busy_until {
                        if cur_ep != *busy_from_epoch || Instant::now() >= deadline {
                            *busy_until = None;
                            false
                        } else {
                            true
                        }
                    } else {
                        false
                    };
                    if cur_ep != *shown_epoch || (!still_busy && win.get_busy()) {
                        *shown_epoch = cur_ep;
                        boards::populate_subs_board(win, still_busy);
                        host.board_present_slint(handle, sw);
                        let fit_h = win.get_content_height().max(220.0) as f64;
                        let prev_h = handle.h;
                        host.board_fit_and_center(handle, fit_h, BOARD_RADIUS_CSS, false);
                        need_board_paint = handle.h != prev_h;
                    }
                }
            }
        }

        if close_board_now && let Some(cur) = active_board.take() {
            host.close_board(match cur {
                ActiveBoard::Token { handle, .. } | ActiveBoard::Subs { handle, .. } => handle,
            });
            need_board_paint = false;
        }
        if pending_board_toggle != 0 {
            toggle_board(
                &mut active_board,
                pending_board_toggle,
                &host,
                last_scan_epoch,
            );
            need_board_paint = false;
        }

        let now = Instant::now();
        geom.pump(now);

        if now.duration_since(last_tick) >= Duration::from_secs(1) {
            last_tick = now;
            if now.duration_since(last_cfg_check) >= Duration::from_secs(2) {
                last_cfg_check = now;
                let cur = file_id(&cfg_path);
                if cur.is_some() && cur != cfg_id {
                    cfg_id = reload_config(&cfg_path, &mut geom);
                    user_icons = core_ffi::user_icons();
                    custom_state.reload();
                    theme = build_theme();
                    bar.set_theme(theme.clone());
                }
            }
            metrics = core_ffi::metrics_poll();
            scan_if_due(
                now,
                false,
                &mut last_scan,
                &mut last_scan_epoch,
                &mut tok_ready,
                &mut tok_today,
            );
            populate_chips(
                &bar,
                &icons,
                &user_icons,
                &custom_state,
                &theme,
                &metrics,
                tok_ready,
                tok_today,
            );
            let tray_tip = match core_ffi::upd_note() {
                Some(note) => format!("Chocobar - {note}"),
                None => "Chocobar".to_string(),
            };
            host.sync_tray(core_ffi::cfg_show_tray(), &tray_tip);
            apply_bar_geometry(&mut host, &bar, &geom, now);
            need_bar_paint = true;
        }

        if need_bar_paint && !host.hidden {
            host.present_slint(&bar_sw);
        }
        if need_board_paint && let Some(board) = active_board.as_mut() {
            match board {
                ActiveBoard::Token { handle, sw, .. } | ActiveBoard::Subs { handle, sw, .. } => {
                    host.board_present_slint(handle, sw);
                }
            }
        }
    }

    if let Some(cur) = active_board.take() {
        host.close_board(match cur {
            ActiveBoard::Token { handle, .. } | ActiveBoard::Subs { handle, .. } => handle,
        });
    }
}
