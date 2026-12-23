use std::cell::Cell;
use std::collections::HashMap;
use std::env;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

mod core_ffi;
mod format;
mod platform;

slint::include_modules!();

use core_ffi::{
    SVG_BAT, SVG_BOW, SVG_CLOCK, SVG_CPU, SVG_DIAMOND, SVG_GAUGE, SVG_GPU, SVG_MUTE, SVG_RAM,
    SVG_TEMP, SVG_VOL, cfg_str,
};
use format::{
    MENU_AUTO_START, MENU_DISMISSED_BY_PRESS, MENU_EDIT, MENU_ITEMS, MENU_NONE, MENU_OPEN_DIR,
    MENU_QUIT, MENU_RELOAD, MENU_SUBS_DASH, MENU_TOKEN_DASH, MENU_UPDATES, blend_rgb, fmt_clock,
    fmt_tokens, parse_hex_color, resolve_font_family, rgb_color,
};

static QUIT: AtomicBool = AtomicBool::new(false);

extern "C" fn on_signal(_sig: libc::c_int) {
    QUIT.store(true, Ordering::Relaxed);
}

#[derive(Copy, Clone, PartialEq, Eq, Default)]
struct FileId {
    sec: i64,
    nsec: i64,
    size: u64,
}

fn file_id(path: &str) -> Option<FileId> {
    let md = fs::metadata(path).ok()?;
    Some(FileId {
        sec: md.mtime(),
        nsec: md.mtime_nsec(),
        size: md.len(),
    })
}

fn default_config_path() -> String {
    if let Ok(p) = env::var("WIZBAR_CONFIG")
        && !p.is_empty()
    {
        return p;
    }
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

fn geom_report_matches(rep: &core_ffi::GeomReport) -> bool {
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
    if !spec_title.is_empty() && !title.to_ascii_lowercase().contains(&spec_title.to_ascii_lowercase())
    {
        return false;
    }
    true
}

struct GeomTracker {
    bus: core_ffi::GeomBus,
    retry_at: Instant,
    last_report: core_ffi::GeomReport,
    report_at: Option<Instant>,
    warned_no_geom: bool,
}

impl GeomTracker {
    fn new() -> Self {
        Self {
            bus: core_ffi::GeomBus { fd: -1 },
            retry_at: Instant::now(),
            last_report: core_ffi::GeomReport::default(),
            report_at: None,
            warned_no_geom: false,
        }
    }

    fn is_following() -> bool {
        core_ffi::cfg_follow() && core_ffi::cfg_align() == 1
    }

    fn pump(&mut self, now: Instant) {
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
        if n > 0 && geom_report_matches(&rep) {
            self.last_report = rep;
            self.report_at = Some(now);
        }
    }

    fn fresh_report(&self, now: Instant) -> Option<&core_ffi::GeomReport> {
        let at = self.report_at?;
        if self.last_report.valid != 0 && now.duration_since(at) < Duration::from_secs(30) {
            Some(&self.last_report)
        } else {
            None
        }
    }

    fn invalidate_if_filter_mismatch(&mut self) {
        if self.last_report.valid != 0 && !geom_report_matches(&self.last_report) {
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

fn bar_height_logical(scale: f64) -> f64 {
    let mut h = core_ffi::cfg_height() as f64;
    if ((h * scale + 0.5) as i32) < 8 {
        h = 24.0 / scale;
    }
    h
}

fn apply_align(screen_w: i32, scale: f64, geom: &GeomTracker, now: Instant) -> Option<(i32, i32)> {
    let align = core_ffi::cfg_align();
    if !core_ffi::cfg_follow() {
        if align == 2 && core_ffi::cfg_width() <= 0 && !core_ffi::cfg_has_x() {
            return Some((screen_w, 0));
        }
        return None;
    }
    if align == 2 {
        return Some((screen_w, 0));
    }
    if align == 1
        && let Some(rep) = geom.fresh_report(now)
    {
        return Some((
            (rep.width as f64 * scale + 0.5) as i32,
            (rep.x as f64 * scale + 0.5) as i32,
        ));
    }
    None
}

fn bar_y_for(scale: f64, geom: &GeomTracker, now: Instant) -> i32 {
    if GeomTracker::is_following()
        && let Some(rep) = geom.fresh_report(now)
    {
        let y_log = rep.y - (bar_height_logical(scale) + 0.5) as i32 - core_ffi::cfg_gap();
        if y_log < 0 {
            return -1;
        }
        return (y_log as f64 * scale + 0.5) as i32;
    }
    if !core_ffi::cfg_follow() && core_ffi::cfg_has_y() {
        return (core_ffi::cfg_y() as f64 * scale + 0.5) as i32;
    }
    (core_ffi::cfg_gap() as f64 * scale + 0.5) as i32
}

fn bar_x_for(screen_w: i32, bar_w: i32, scale: f64, geom: &GeomTracker, now: Instant) -> i32 {
    if let Some((_, ax)) = apply_align(screen_w, scale, geom, now) {
        return ax;
    }
    if !core_ffi::cfg_follow() && core_ffi::cfg_has_x() {
        return (core_ffi::cfg_x() as f64 * scale + 0.5) as i32;
    }
    (screen_w - bar_w) / 2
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
    let pink_deep = parse_hex_color(&core_ffi::cfg_string(cfg_str::PINK_DEEP), (0xD4, 0x93, 0xAA));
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

fn make_chip(
    id: i32,
    svg_id: i32,
    icons: &HashMap<i32, (String, f32)>,
    icon_color: slint::Color,
    text: String,
    text_color: slint::Color,
    clickable: bool,
    batt: Option<(i32, bool, bool)>,
) -> ChipData {
    let (cmds, wmul) = icons
        .get(&svg_id)
        .map(|(s, w)| (s.as_str(), *w))
        .unwrap_or(("", 1.0));
    let (is_battery, batt_pct, batt_ac, batt_warn) = match batt {
        Some((p, ac, w)) => (true, p, ac, w),
        None => (false, 0, false, false),
    };
    ChipData {
        id,
        icon_commands: SharedString::from(cmds),
        icon_stroke_mul: wmul,
        icon_color,
        has_icon: !cmds.is_empty(),
        is_battery,
        batt_pct,
        batt_ac,
        batt_warn,
        text: SharedString::from(text),
        text_color,
        clickable,
    }
}

fn populate_chips(
    bar: &BarWindow,
    icons: &HashMap<i32, (String, f32)>,
    theme: &ThemeData,
    m: &core_ffi::LinuxMetrics,
    tok_ready: bool,
    tok_today: i64,
) {
    let mut left = Vec::new();
    let mut right = Vec::new();

    if core_ffi::cfg_pet_enabled() {
        let label = core_ffi::cfg_string(cfg_str::PET_LABEL);
        let running = m.pet_running != 0;
        let state = if running { "on" } else { "off" };
        let txt = if label.is_empty() {
            state.to_string()
        } else {
            format!("{label} {state}")
        };
        left.push(make_chip(
            SVG_BOW,
            SVG_BOW,
            icons,
            theme.icon_color,
            txt,
            if running { theme.good } else { theme.fg_dim },
            true,
            None,
        ));
    }

    if core_ffi::cfg_tokens_enabled() {
        let txt = fmt_tokens(if tok_ready { tok_today } else { -1 });
        left.push(make_chip(
            SVG_DIAMOND,
            SVG_DIAMOND,
            icons,
            theme.yellow,
            txt,
            theme.fg_dim,
            true,
            None,
        ));
    }

    if core_ffi::subs_enabled() {
        let stale = core_ffi::subs_chip_stale();
        let rem = core_ffi::subs_chip_rem();
        let (txt, col) = if rem == -1 {
            ("\u{2014}".to_string(), theme.fg_dim)
        } else if stale {
            ("stale".to_string(), theme.fg_dim)
        } else {
            let (r2, t, _tip) = core_ffi::subs_chip_rotated();
            let c = if r2 > 70 {
                theme.good
            } else if r2 > 30 {
                theme.fg_dim
            } else {
                theme.warn
            };
            (t, c)
        };
        left.push(make_chip(
            SVG_GAUGE,
            SVG_GAUGE,
            icons,
            theme.icon_color,
            txt,
            col,
            true,
            None,
        ));
    }

    if core_ffi::cfg_mod_gpu() && m.gpu >= 0.0 {
        right.push(make_chip(
            SVG_GPU,
            SVG_GPU,
            icons,
            theme.icon_color,
            format!("{}%", (m.gpu + 0.5) as i32),
            theme.fg,
            false,
            None,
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
        right.push(make_chip(SVG_CPU, SVG_CPU, icons, theme.icon_color, txt, col, false, None));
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
        right.push(make_chip(SVG_TEMP, SVG_TEMP, icons, theme.icon_color, txt, col, false, None));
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
        right.push(make_chip(SVG_RAM, SVG_RAM, icons, theme.icon_color, txt, col, false, None));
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
        right.push(make_chip(svg, svg, icons, theme.icon_color, txt, col, false, None));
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
        right.push(make_chip(SVG_BAT, SVG_BAT, icons, theme.icon_color, txt, col, false, batt));
    }

    if core_ffi::cfg_mod_clock() {
        let fmt = core_ffi::cfg_string(cfg_str::CLOCK_FORMAT);
        let txt = fmt_clock(&fmt, m.clock_now);
        right.push(make_chip(
            SVG_CLOCK,
            SVG_CLOCK,
            icons,
            theme.icon_color,
            txt,
            theme.fg,
            false,
            None,
        ));
    }

    bar.set_left_chips(ModelRc::new(VecModel::from(left)));
    bar.set_right_chips(ModelRc::new(VecModel::from(right)));
}

fn autostart_enabled() -> Option<bool> {
    let out = Command::new("systemctl")
        .args(["--user", "is-enabled", "chocobar"])
        .output()
        .ok()?;
    let word = String::from_utf8_lossy(&out.stdout);
    let word = word.split_whitespace().next().unwrap_or("");
    match word {
        "enabled" | "enabled-runtime" => Some(true),
        "disabled" => Some(false),
        _ => None,
    }
}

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

fn open_menu(
    host: &platform::linux_x11::X11Host,
    at_x: i32,
    at_y: i32,
    theme: &ThemeData,
) -> i32 {
    let tint = parse_hex_color(&core_ffi::cfg_string(cfg_str::TINT), (0xE8, 0xD8, 0xC3));
    let fg = parse_hex_color(&core_ffi::cfg_string(cfg_str::FG), (0x08, 0x08, 0x08));
    let div = parse_hex_color(&core_ffi::cfg_string(cfg_str::DIVIDER), (0xD9, 0xCC, 0xB2));
    let acc = parse_hex_color(&core_ffi::cfg_string(cfg_str::PINK_DEEP), (0xD4, 0x93, 0xAA));
    let pink = parse_hex_color(&core_ffi::cfg_string(cfg_str::PINK), (0xF0, 0xDE, 0xE4));
    let hover_rgb = blend_rgb(tint, pink, 96);
    let start_checked = autostart_enabled().unwrap_or(false);

    let sw = platform::linux_x11::prepare_next_window();
    let Ok(menu_win) = MenuWindow::new() else {
        return MENU_NONE;
    };
    let _ = menu_win.show();
    menu_win.set_bg(rgb_color(tint, (0.97 * 255.0) as u8));
    menu_win.set_border(rgb_color(div, (0.75 * 255.0) as u8));
    menu_win.set_fg(rgb_color(fg, 255));
    menu_win.set_divider(rgb_color(div, (0.55 * 255.0) as u8));
    menu_win.set_accent(rgb_color(acc, 255));
    menu_win.set_hover_bg(rgb_color(hover_rgb, 255));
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

    // Comfortable width floor covering "Subscription dashboard" + right tick gutter.
    let menu_w_css = 158.0;
    host.run_popup_menu(at_x, at_y, menu_w_css, 8.0, &menu_win, &sw)
}

fn reload_config(cfg_path: &str, geom: &mut GeomTracker) -> Option<FileId> {
    let before = file_id(cfg_path);
    core_ffi::load_config(cfg_path);
    core_ffi::subs_set_rotate_sec(core_ffi::cfg_subs_rotate_sec());
    let cls = core_ffi::cfg_string(cfg_str::TERM_CLASS);
    let title = core_ffi::cfg_string(cfg_str::TERM_TITLE);
    core_ffi::geom_set_filter(&cls, &title);
    geom.invalidate_if_filter_mismatch();
    let after = file_id(cfg_path);
    if before == after { after } else { before }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let mut cfg_path = default_config_path();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--version" => {
                println!("{}-slint-poc", core_ffi::version());
                return;
            }
            "--help" | "-h" => {
                println!("chocobar-slint [--config PATH]");
                println!("  Rust + Slint PoC bar over the shared Chocobar C core");
                println!("  --version   print version and exit");
                return;
            }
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

    unsafe {
        libc::signal(libc::SIGINT, on_signal as *const () as libc::sighandler_t);
        libc::signal(libc::SIGTERM, on_signal as *const () as libc::sighandler_t);
    }

    core_ffi::init_core();
    let mut geom = GeomTracker::new();
    let mut cfg_id = reload_config(&cfg_path, &mut geom);
    core_ffi::subs_start();

    // Only run KWin self-heal on a real desktop session (never disturb private test runs).
    if env::var_os("CHOCOBAR_NO_SELFHEAL").is_none() {
        core_ffi::kwin_self_heal();
    }

    if let Err(e) = platform::linux_x11::install_platform() {
        eprintln!("chocobar-slint: failed to install Slint platform: {e}");
        std::process::exit(1);
    }

    let icons: HashMap<i32, (String, f32)> = [
        SVG_BOW,
        SVG_DIAMOND,
        SVG_GAUGE,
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

    let bar_sw = platform::linux_x11::prepare_next_window();
    let bar = BarWindow::new().expect("create Slint BarWindow");
    bar.show().expect("show Slint BarWindow");

    let hovered_id = Rc::new(Cell::new(-1i32));
    {
        let bar_weak = bar.as_weak();
        let hcell = hovered_id.clone();
        bar.on_chip_hovered(move |id, on| {
            let next = if on { id } else if hcell.get() == id { -1 } else { hcell.get() };
            hcell.set(next);
            if let Some(b) = bar_weak.upgrade() {
                b.set_hovered_chip_id(next);
            }
        });
    }
    let pending_click = Rc::new(Cell::new(-1i32));
    {
        let pcell = pending_click.clone();
        bar.on_chip_clicked(move |id| {
            pcell.set(id);
        });
    }

    core_ffi::metrics_prime();
    let mut metrics = core_ffi::metrics_poll();
    let mut tok_ready = false;
    let mut tok_today = -1i64;
    let mut last_scan: Option<Instant> = None;

    let scan_if_due = |now: Instant, last_scan: &mut Option<Instant>, tok_ready: &mut bool, tok_today: &mut i64| {
        let sec = core_ffi::cfg_rescan_sec().max(1) as u64;
        if *tok_ready
            && let Some(prev) = *last_scan
            && now.duration_since(prev) < Duration::from_secs(sec)
        {
            return;
        }
        core_ffi::scan_tokens();
        *last_scan = Some(now);
        *tok_ready = true;
        *tok_today = core_ffi::tok_today();
    };

    let now = Instant::now();
    scan_if_due(now, &mut last_scan, &mut tok_ready, &mut tok_today);
    let mut theme = build_theme();
    bar.set_theme(theme.clone());
    populate_chips(&bar, &icons, &theme, &metrics, tok_ready, tok_today);

    let init_h = 30;
    let mut host = match platform::linux_x11::X11Host::open(400, init_h) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("chocobar-slint: {e}");
            std::process::exit(1);
        }
    };

    let scale = host.scale;
    if GeomTracker::is_following() {
        for _ in 0..70 {
            geom.pump(Instant::now());
            if geom.last_report.valid != 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    let update_geometry = |host: &mut platform::linux_x11::X11Host,
                           bar: &BarWindow,
                           geom: &GeomTracker,
                           now: Instant| {
        let scale = host.scale;
        let min_w_css = bar.get_content_min_width().max(80.0) as f64;
        let mut w = (min_w_css * scale + 0.5) as i32;
        if !core_ffi::cfg_follow() && core_ffi::cfg_width() > 0 {
            w = ((core_ffi::cfg_width() as f64) * scale + 0.5) as i32;
        } else if let Some((aw, _)) = apply_align(host.screen_width(), scale, geom, now)
            && aw > w
        {
            w = aw;
        }
        let h = (bar_height_logical(scale) * scale + 0.5) as i32;
        let rad = core_ffi::cfg_bar_radius() as f64;
        host.resize(w, h, rad);

        let want_y = bar_y_for(scale, geom, now);
        if want_y < 0 {
            host.unmap();
        } else {
            let want_x = bar_x_for(host.screen_width(), host.w, scale, geom, now);
            host.move_to(want_x, want_y);
            if host.hidden {
                host.map_and_after_map();
            }
        }
    };

    bar_sw.dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged {
        scale_factor: scale as f32,
    });
    update_geometry(&mut host, &bar, &geom, Instant::now());
    if !host.hidden {
        host.map_and_after_map();
    }
    host.apply_shape(core_ffi::cfg_bar_radius() as f64);
    host.present_slint(&bar_sw);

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

        host.wait_or_drain(wait_ms, &mut events);
        let mut need_paint = false;

        for ev in events.drain(..) {
            match ev {
                platform::linux_x11::BarEvent::Expose => need_paint = true,
                platform::linux_x11::BarEvent::Configure { w, h } => {
                    // Sync buffer/shape to WM-reported size without calling XResizeWindow back,
                    // preventing ping-pong loops on stale queued ConfigureNotify events.
                    if w != host.w || h != host.h {
                        host.sync_size(w, h, core_ffi::cfg_bar_radius() as f64);
                        need_paint = true;
                    }
                }
                platform::linux_x11::BarEvent::Motion { x, y } => {
                    let prev_h = hovered_id.get();
                    platform::linux_x11::dispatch_pointer_move(&bar_sw, host.scale, x, y);
                    let cur_h = hovered_id.get();
                    host.set_cursor_hand(cur_h >= 0);
                    if cur_h != prev_h {
                        need_paint = true;
                    }
                }
                platform::linux_x11::BarEvent::Leave => {
                    let prev_h = hovered_id.get();
                    platform::linux_x11::dispatch_pointer_exit(&bar_sw);
                    hovered_id.set(-1);
                    bar.set_hovered_chip_id(-1);
                    host.set_cursor_hand(false);
                    if prev_h != -1 {
                        need_paint = true;
                    }
                }
                platform::linux_x11::BarEvent::ButtonPress { button, x, y } => {
                    swallow_release = false;
                    if button == 1 {
                        platform::linux_x11::dispatch_pointer_left(&bar_sw, host.scale, x, y);
                        let hit = pending_click.replace(-1);
                        if hit == SVG_BOW {
                            let path = core_ffi::cfg_string(cfg_str::PET_PATH);
                            if core_ffi::pet_usable(&path) {
                                if core_ffi::pet_running(&path) {
                                    core_ffi::pet_stop(&path);
                                } else {
                                    spawn_detached(&path, None);
                                }
                            }
                        } else if hit == SVG_DIAMOND {
                            eprintln!("chocobar-slint: token dashboard not ported in PoC yet");
                        } else if hit == SVG_GAUGE {
                            eprintln!("chocobar-slint: subscription board not ported in PoC yet");
                        }
                        need_paint = true;
                    }
                    // Right-click (button 3) intentionally does nothing on press; menu opens on release.
                }
                platform::linux_x11::BarEvent::ButtonRelease {
                    button,
                    x_root,
                    y_root,
                    ..
                } => {
                    if button == 3 {
                        if swallow_release {
                            swallow_release = false;
                            continue;
                        }
                        let choice = open_menu(&host, x_root, y_root, &theme);
                        match choice {
                            MENU_DISMISSED_BY_PRESS => {
                                swallow_release = true;
                            }
                            MENU_TOKEN_DASH => {
                                eprintln!("chocobar-slint: token dashboard not ported in PoC yet");
                            }
                            MENU_SUBS_DASH => {
                                eprintln!("chocobar-slint: subscription board not ported in PoC yet");
                            }
                            MENU_AUTO_START => {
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
                            MENU_EDIT => {
                                let ed = env::var("EDITOR").unwrap_or_else(|_| "xdg-open".into());
                                spawn_detached(&ed, Some(&cfg_path));
                            }
                            MENU_OPEN_DIR => {
                                let dir = config_dir_of(&cfg_path);
                                spawn_detached("xdg-open", Some(&dir));
                            }
                            MENU_UPDATES => {
                                spawn_detached(
                                    "xdg-open",
                                    Some("https://github.com/mnsky-tyan/chocobar/releases/latest"),
                                );
                            }
                            MENU_RELOAD => {
                                cfg_id = reload_config(&cfg_path, &mut geom);
                                theme = build_theme();
                                bar.set_theme(theme.clone());
                                populate_chips(&bar, &icons, &theme, &metrics, tok_ready, tok_today);
                                update_geometry(&mut host, &bar, &geom, Instant::now());
                            }
                            MENU_QUIT => QUIT.store(true, Ordering::Relaxed),
                            _ => {}
                        }
                        need_paint = true;
                    }
                }
            }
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
                    theme = build_theme();
                    bar.set_theme(theme.clone());
                }
            }
            metrics = core_ffi::metrics_poll();
            scan_if_due(now, &mut last_scan, &mut tok_ready, &mut tok_today);
            populate_chips(&bar, &icons, &theme, &metrics, tok_ready, tok_today);
            update_geometry(&mut host, &bar, &geom, now);
            need_paint = true;
        }

        if need_paint && !host.hidden {
            host.present_slint(&bar_sw);
        }
    }
}
