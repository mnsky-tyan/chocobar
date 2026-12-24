use slint::Color;

/// Parse `#RRGGBB` (matching `hexRgb` in `linux/src/main.c`).
pub fn parse_hex_color(hex: &str, fallback: (u8, u8, u8)) -> (u8, u8, u8) {
    let s = hex.trim().trim_start_matches('#');
    if s.len() < 6 {
        return fallback;
    }
    match u32::from_str_radix(&s[..6], 16) {
        Ok(v) => (
            ((v >> 16) & 0xFF) as u8,
            ((v >> 8) & 0xFF) as u8,
            (v & 0xFF) as u8,
        ),
        Err(_) => fallback,
    }
}

pub fn rgb_color(rgb: (u8, u8, u8), alpha: u8) -> Color {
    Color::from_argb_u8(alpha, rgb.0, rgb.1, rgb.2)
}

/// Windows `blendCr(bg, pink, 96)` hover fill used on tray menu rows.
pub fn blend_rgb(a: (u8, u8, u8), b: (u8, u8, u8), weight_256: i32) -> (u8, u8, u8) {
    let ch = |x: u8, y: u8| -> u8 {
        let v = x as i32 + ((y as i32 - x as i32) * weight_256) / 256;
        v.clamp(0, 255) as u8
    };
    (ch(a.0, b.0), ch(a.1, b.1), ch(a.2, b.2))
}

/// Token count abbreviation matching `fmtTokens` in `native/src/p_ui.c` and `linux/src/main.c`.
pub fn fmt_tokens(n: i64) -> String {
    if n < 0 {
        "\u{2014}".to_string()
    } else if n >= 1_000_000_000 {
        format!("{:.2}B", n as f64 / 1e9)
    } else if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1e6)
    } else if n >= 1_000 {
        format!("{:.1}k", n as f64 / 1e3)
    } else {
        n.to_string()
    }
}

/// Clock formatter supporting `{MMM}`, `{dd}`, `{Wkk}`, `{HH}`, `{mm}`, `{ss}`.
pub fn fmt_clock(fmt: &str, now: i64) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    const WDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

    let [_y, mon0, mday, wday, hour, min, sec] = crate::core_ffi::calendar_parts(now, false);

    let tpl = if fmt.is_empty() {
        "{MMM} {dd} ({Wkk}) {HH}:{mm}"
    } else {
        fmt
    };

    let mut out = String::with_capacity(tpl.len() + 8);
    let mut rest = tpl;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        if let Some(close) = after.find('}') {
            let tok = &after[..close];
            let rep = match tok {
                "MMM" => Some(MONTHS[mon0.clamp(0, 11) as usize].to_string()),
                "dd" => Some(format!("{:02}", mday)),
                "Wkk" => Some(WDAYS[((wday + 6) % 7).clamp(0, 6) as usize].to_string()),
                "HH" => Some(format!("{:02}", hour)),
                "mm" => Some(format!("{:02}", min)),
                "ss" => Some(format!("{:02}", sec)),
                _ => None,
            };
            if let Some(s) = rep {
                out.push_str(&s);
                rest = &after[close + 1..];
                continue;
            }
            out.push('{');
            out.push_str(tok);
            out.push('}');
            rest = &after[close + 1..];
        } else {
            out.push_str(&rest[open..]);
            rest = "";
            break;
        }
    }
    out.push_str(rest);
    out
}

/// Resolve the configured CSS font stack into a family name for Slint.
/// Falls back to the bundled `Comic Neue` whenever `Segoe Print` is missing on POSIX.
pub fn resolve_font_family(cfg_stack: &str) -> String {
    let first = cfg_stack
        .split(',')
        .next()
        .unwrap_or("")
        .trim()
        .trim_matches(|c| c == '"' || c == '\'');
    if first.is_empty() {
        return "Comic Neue".to_string();
    }
    #[cfg(target_os = "linux")]
    {
        let lower = first.to_ascii_lowercase();
        if lower == "segoe print" || lower == "segoe script" || lower == "comic sans ms" {
            let found = std::process::Command::new("fc-match")
                .args(["-f", "%{family}", first])
                .output()
                .ok()
                .map(|o| {
                    String::from_utf8_lossy(&o.stdout)
                        .split(',')
                        .any(|f| f.trim().eq_ignore_ascii_case(first))
                })
                .unwrap_or(false);
            if !found {
                return "Comic Neue".to_string();
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        let lower = first.to_ascii_lowercase();
        if lower == "segoe print" || lower == "segoe script" || lower == "comic sans ms" {
            return "Comic Neue".to_string();
        }
    }
    first.to_string()
}

/// HSL (h in 0..360, s/l in 0..1) to sRGB bytes, matching `linux/src/dash.c`.
fn hsl_to_rgb(h: f64, s: f64, l: f64) -> (u8, u8, u8) {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let mut hp = (h % 360.0) / 60.0;
    if hp < 0.0 {
        hp += 6.0;
    }
    let x = c * (1.0 - ((hp % 2.0) - 1.0).abs());
    let (r, g, b) = if hp < 1.0 {
        (c, x, 0.0)
    } else if hp < 2.0 {
        (x, c, 0.0)
    } else if hp < 3.0 {
        (0.0, c, x)
    } else if hp < 4.0 {
        (0.0, x, c)
    } else if hp < 5.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    let m = l - c / 2.0;
    (
        ((r + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((g + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((b + m) * 255.0).round().clamp(0.0, 255.0) as u8,
    )
}

/// Stable FNV-1a + golden-angle pastel ink per app/model key.
/// Kept muted so dots sit softly alongside the pastel card (matching README).
pub fn key_color(key: &str) -> (u8, u8, u8) {
    let mut h: u64 = 1469598103934665603;
    for byte in key.bytes() {
        let c = byte.to_ascii_lowercase();
        h ^= c as u64;
        h = h.wrapping_mul(1099511628211);
    }
    let hue = ((h % 1_000_003) as f64 * 137.50776405) % 360.0;
    let sat = if ((h >> 40) & 1) != 0 { 0.30 } else { 0.22 };
    let lig = 0.58 + 0.05 * ((h >> 41) % 3) as f64;
    hsl_to_rgb(hue, sat, lig)
}

/// Derive a soft frosted menu tint matching the bar's perceived glass color.
/// Blending heavily toward off-white avoids turning a translucent bar tint
/// (e.g. `#FFC0CB` at alpha 70) into a solid bright-pink popup menu.
pub fn menu_bg_color(bar_tint: (u8, u8, u8), bar_alpha: i32) -> (u8, u8, u8) {
    blend_rgb((0xFC, 0xFB, 0xFB), bar_tint, bar_alpha.clamp(24, 96))
}

/// Per-app named palette from Windows `p_ui.c`, falling back to `key_color`.
pub fn app_dot_color(app: &str, pink_deep: (u8, u8, u8), yellow: (u8, u8, u8)) -> (u8, u8, u8) {
    match app {
        "zcode" => pink_deep,
        "zai" => yellow,
        "opencode" => (0x7F, 0xA8, 0xA0),
        "mimo" => (0xB7, 0x9C, 0xE0),
        "pi" => (0x8F, 0xA8, 0xD4),
        _ => key_color(app),
    }
}

/// Local `HH:MM:SS` timestamp for dashboard and subscription footers.
pub fn fmt_hms(epoch_sec: i64) -> String {
    let [_, _, _, _, hour, min, sec] = crate::core_ffi::calendar_parts(epoch_sec, false);
    format!("{:02}:{:02}:{:02}", hour, min, sec)
}

/// Format `wallNowLocalMs()` (already shifted to local wall-clock time by `p_utils.c`).
/// On POSIX it uses Unix epoch ms; on Windows it uses FILETIME 1601-based ms.
pub fn fmt_hms_local_ms(local_epoch_ms: i64) -> String {
    #[cfg(target_os = "windows")]
    let sec = (local_epoch_ms - 11_644_473_600_000) / 1000;
    #[cfg(not(target_os = "windows"))]
    let sec = local_epoch_ms / 1000;
    let [_, _, _, _, hour, min, s] = crate::core_ffi::calendar_parts(sec, true);
    format!("{:02}:{:02}:{:02}", hour, min, s)
}

/// Local `YYYY-MM-DD` date string, month index (0..11), weekday (0=Sun..6=Sat), and day of month (1..31).
pub fn local_date_for_days_back(now: i64, days_back: i32) -> (String, usize, i32, i32) {
    let ts = now - (days_back as i64) * 86400;
    let [year, mon0, mday, wday, _, _, _] = crate::core_ffi::calendar_parts(ts, false);
    let label = format!("{:04}-{:02}-{:02}", year, mon0 + 1, mday);
    (label, mon0.clamp(0, 11) as usize, wday, mday)
}

pub const MONTH_NAMES: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Relative reset countdown matching `native/src/p_ui.c` and `linux/src/subs.c`.
pub fn fmt_reset_countdown(reset_epoch_ms: i64) -> String {
    if reset_epoch_ms <= 0 {
        return "reset \u{2014}".to_string();
    }
    let now_ms = crate::core_ffi::now_sec() * 1000;
    let delta = reset_epoch_ms - now_ms;
    if delta <= 0 {
        return "reset now".to_string();
    }
    let h = delta / 3_600_000;
    let m = (delta % 3_600_000) / 60_000;
    let d = h / 24;
    if d >= 1 {
        format!("reset in {d}d {}h", h % 24)
    } else if h >= 1 {
        format!("reset in {h}h {m}m")
    } else {
        format!("reset in {m}m")
    }
}

/// SVG arc path commands in an 80x80 viewBox (center 40,40, radius 34) starting at 12 o'clock.
pub fn donut_arc_commands(pct_rem: i32) -> String {
    let p = pct_rem.clamp(0, 100) as f64;
    if p <= 0.1 {
        return String::new();
    }
    if p >= 99.9 {
        return "M 40 6 A 34 34 0 1 1 40 74 A 34 34 0 1 1 40 6".to_string();
    }
    let angle = (p / 100.0) * std::f64::consts::TAU;
    let ex = 40.0 + 34.0 * angle.sin();
    let ey = 40.0 - 34.0 * angle.cos();
    let large = if p > 50.0 { 1 } else { 0 };
    format!("M 40 6 A 34 34 0 {large} 1 {ex:.2} {ey:.2}")
}

// Menu IDs kept identical to native/src/p_ui.c and linux/src/menu.h.
pub const MENU_NONE: i32 = 0;
pub const MENU_DISMISSED_BY_PRESS: i32 = -2;
pub const MENU_TOKEN_DASH: i32 = 10;
pub const MENU_SUBS_DASH: i32 = 11;
pub const MENU_EDIT: i32 = 1;
pub const MENU_OPEN_DIR: i32 = 2;
pub const MENU_RELOAD: i32 = 3;
pub const MENU_QUIT: i32 = 4;
pub const MENU_AUTO_START: i32 = 5;
pub const MENU_UPDATES: i32 = 6;

pub struct MenuItemDef {
    pub id: i32,
    pub label: &'static str,
    pub separator: bool,
}

pub const MENU_ITEMS: &[MenuItemDef] = &[
    MenuItemDef {
        id: MENU_TOKEN_DASH,
        label: "Token dashboard",
        separator: false,
    },
    MenuItemDef {
        id: MENU_SUBS_DASH,
        label: "Subscription dashboard",
        separator: false,
    },
    MenuItemDef {
        id: 0,
        label: "",
        separator: true,
    },
    MenuItemDef {
        id: MENU_AUTO_START,
        label: "Start on login",
        separator: false,
    },
    MenuItemDef {
        id: 0,
        label: "",
        separator: true,
    },
    MenuItemDef {
        id: MENU_EDIT,
        label: "Edit config",
        separator: false,
    },
    MenuItemDef {
        id: MENU_OPEN_DIR,
        label: "Open config folder",
        separator: false,
    },
    MenuItemDef {
        id: 0,
        label: "",
        separator: true,
    },
    MenuItemDef {
        id: MENU_UPDATES,
        label: "Check for updates",
        separator: false,
    },
    MenuItemDef {
        id: MENU_RELOAD,
        label: "Reload chocobar",
        separator: false,
    },
    MenuItemDef {
        id: MENU_QUIT,
        label: "Quit chocobar",
        separator: false,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb_sat((r, g, b): (u8, u8, u8)) -> f64 {
        let (rf, gf, bf) = (r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0);
        let max = rf.max(gf).max(bf);
        let min = rf.min(gf).min(bf);
        if (max - min) < 1e-6 {
            0.0
        } else {
            let l = (max + min) / 2.0;
            (max - min) / (1.0 - (2.0 * l - 1.0).abs())
        }
    }

    #[test]
    fn fmt_tokens_tiers() {
        assert_eq!(fmt_tokens(-1), "\u{2014}");
        assert_eq!(fmt_tokens(42), "42");
        assert_eq!(fmt_tokens(1_250), "1.2k");
        assert_eq!(fmt_tokens(38_400_000), "38.4M");
        assert_eq!(fmt_tokens(17_970_000_000), "17.97B");
    }

    #[test]
    fn key_color_stays_muted_pastel() {
        for name in [
            "deepseek-v4.1-flash",
            "step-5-preview",
            "GLM-5.4",
            "Gemini 4 Hydrogen",
            "magpie",
            "antigravity",
        ] {
            let c = key_color(name);
            assert!(
                rgb_sat(c) <= 0.36,
                "dot color for {name} too sharp: {c:?} (sat={:.2})",
                rgb_sat(c)
            );
        }
    }

    #[test]
    fn menu_bg_softens_bright_bar_tint() {
        let pink = parse_hex_color("#FFC0CB", (0, 0, 0));
        let frosted = menu_bg_color(pink, 70);
        // Must be bright frosted blush, not raw solid #FFC0CB.
        assert!(frosted.1 > 225 && frosted.2 > 230, "got {frosted:?}");
    }

    #[test]
    fn donut_arc_bounds() {
        assert_eq!(donut_arc_commands(0), "");
        assert!(donut_arc_commands(50).contains(" 0 1 "));
        assert!(donut_arc_commands(75).contains(" 1 1 "));
        assert_eq!(
            donut_arc_commands(100),
            "M 40 6 A 34 34 0 1 1 40 74 A 34 34 0 1 1 40 6"
        );
    }

    #[test]
    fn parse_and_blend_helpers() {
        assert_eq!(parse_hex_color("#D493AA", (0, 0, 0)), (0xD4, 0x93, 0xAA));
        assert_eq!(parse_hex_color("bad", (1, 2, 3)), (1, 2, 3));
        assert_eq!(blend_rgb((0, 0, 0), (255, 255, 255), 128), (127, 127, 127));
    }
}
