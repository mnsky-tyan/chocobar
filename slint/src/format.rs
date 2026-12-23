use slint::Color;

/// Parse `#RRGGBB` (matching `hexRgb` in `linux/src/main.c`).
pub fn parse_hex_color(hex: &str, fallback: (u8, u8, u8)) -> (u8, u8, u8) {
    let s = hex.trim().trim_start_matches('#');
    if s.len() < 6 {
        return fallback;
    }
    match u32::from_str_radix(&s[..6], 16) {
        Ok(v) => (((v >> 16) & 0xFF) as u8, ((v >> 8) & 0xFF) as u8, (v & 0xFF) as u8),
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
pub fn fmt_clock(fmt: &str, now: libc::time_t) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    const WDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe {
        libc::localtime_r(&now, &mut tm);
    }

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
                "MMM" => {
                    let idx = (tm.tm_mon.clamp(0, 11)) as usize;
                    Some(MONTHS[idx].to_string())
                }
                "dd" => Some(format!("{:02}", tm.tm_mday)),
                "Wkk" => {
                    let idx = ((tm.tm_wday + 6) % 7).clamp(0, 6) as usize;
                    Some(WDAYS[idx].to_string())
                }
                "HH" => Some(format!("{:02}", tm.tm_hour)),
                "mm" => Some(format!("{:02}", tm.tm_min)),
                "ss" => Some(format!("{:02}", tm.tm_sec)),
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
    #[cfg(not(target_os = "windows"))]
    {
        let lower = first.to_ascii_lowercase();
        if lower == "segoe print" || lower == "segoe script" || lower == "comic sans ms" {
            return "Comic Neue".to_string();
        }
    }
    first.to_string()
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
    MenuItemDef { id: MENU_TOKEN_DASH, label: "Token dashboard", separator: false },
    MenuItemDef { id: MENU_SUBS_DASH, label: "Subscription dashboard", separator: false },
    MenuItemDef { id: 0, label: "", separator: true },
    MenuItemDef { id: MENU_AUTO_START, label: "Start on login", separator: false },
    MenuItemDef { id: 0, label: "", separator: true },
    MenuItemDef { id: MENU_EDIT, label: "Edit config", separator: false },
    MenuItemDef { id: MENU_OPEN_DIR, label: "Open config folder", separator: false },
    MenuItemDef { id: 0, label: "", separator: true },
    MenuItemDef { id: MENU_UPDATES, label: "Check for updates", separator: false },
    MenuItemDef { id: MENU_RELOAD, label: "Reload chocobar", separator: false },
    MenuItemDef { id: MENU_QUIT, label: "Quit chocobar", separator: false },
];
