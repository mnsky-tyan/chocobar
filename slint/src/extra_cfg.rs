//! Zero-dependency JSON/JSONC reader for optional Chocobar Slint customization keys.
//!
//! Keeps `native/src/chocobar.c` completely untouched so legacy Win32/Linux/macOS C
//! builds and `scripts/portable_regression.js` remain byte-for-byte unaffected while
//! Slint exposes richer bar, menu, dashboard, module, and custom-button controls.

use std::collections::HashMap;
use std::fs;

#[derive(Clone, Debug, Default)]
pub struct ExtraCustomChip {
    pub side: String,         // "left" (default) | "right"
    pub icon_color: String,   // optional #RRGGBB override for icon stroke/glyph
    pub bg_color: String,     // optional #RRGGBB rounded pill fill
    pub active_color: String, // optional #RRGGBB text+icon color when toggle is ON
    pub active_label: String, // optional label text when toggle is ON
    pub off_label: String,    // optional label text when toggle is OFF
    pub click_cmd: String,    // optional click command (especially for intervalMs > 0 chips)
}

#[derive(Clone, Debug, Default)]
pub struct ExtraModuleCfg {
    pub label: String,      // optional prefix text before value
    pub color: String,      // optional #RRGGBB text color
    pub icon_color: String, // optional #RRGGBB icon color
    pub click_cmd: String,  // optional command on left-click
    pub unit: String,       // cputemp: "C" (default) | "F"
}

#[derive(Clone, Debug)]
pub struct ExtraCfg {
    pub backdrop: String,         // "acrylic" (default) | "solid"
    pub bar_spacing: f32,         // gap between chips, CSS px (default 14)
    pub bar_padding_x: f32,       // left/right inner strip padding, CSS px (default 16)
    pub bar_border_color: String, // optional #RRGGBB override (empty = theme.divider)
    pub bar_border_opacity: u8,   // 0..=100 (default 55)

    pub menu_alpha: u8, // 80..=255 (default 210: slightly see-through frosted blush)
    pub menu_tint: String, // optional #RRGGBB override (empty = softened bar tint)
    pub menu_radius: f32, // 0..=20 CSS px (default 8)
    pub menu_font_size: f32, // 7..=16 CSS px (default 9)

    pub dash_font_family: String, // optional font override for dashboards
    pub dash_model_rows: Option<usize>, // optional BY MODEL cap (1..=50)

    pub custom: Vec<ExtraCustomChip>,
    pub modules: HashMap<String, ExtraModuleCfg>,
}

impl Default for ExtraCfg {
    fn default() -> Self {
        Self {
            backdrop: "acrylic".to_string(),
            bar_spacing: 14.0,
            bar_padding_x: 16.0,
            bar_border_color: String::new(),
            bar_border_opacity: 55,
            menu_alpha: 210,
            menu_tint: String::new(),
            menu_radius: 8.0,
            menu_font_size: 9.0,
            dash_font_family: String::new(),
            dash_model_rows: None,
            custom: Vec::new(),
            modules: HashMap::new(),
        }
    }
}

impl ExtraCfg {
    pub fn load(path: &str) -> Self {
        match fs::read_to_string(path) {
            Ok(text) => Self::parse(&text),
            Err(_) => Self::default(),
        }
    }

    pub fn parse(src: &str) -> Self {
        let stripped = strip_jsonc(src);
        let mut parser = Parser::new(&stripped);
        let Ok(val) = parser.parse_value() else {
            return Self::default();
        };
        let Some(root) = val.as_obj() else {
            return Self::default();
        };

        let mut cfg = Self::default();

        if let Some(bar) = get_obj(root, "bar") {
            if let Some(s) = get_str(bar, "backdrop") {
                cfg.backdrop = s.trim().to_ascii_lowercase();
            }
            if let Some(n) = get_num(bar, "spacing") {
                cfg.bar_spacing = (n as f32).clamp(2.0, 64.0);
            }
            if let Some(n) = get_num(bar, "paddingX") {
                cfg.bar_padding_x = (n as f32).clamp(0.0, 80.0);
            }
            if let Some(s) = get_str(bar, "borderColor") {
                cfg.bar_border_color = s.trim().to_string();
            }
            if let Some(n) = get_num(bar, "borderOpacity") {
                cfg.bar_border_opacity = n.round().clamp(0.0, 100.0) as u8;
            }
        }

        if let Some(menu) = get_obj(root, "menu") {
            if let Some(n) = get_num(menu, "alpha") {
                cfg.menu_alpha = n.round().clamp(80.0, 255.0) as u8;
            }
            if let Some(s) = get_str(menu, "tint") {
                cfg.menu_tint = s.trim().to_string();
            }
            if let Some(n) = get_num(menu, "radius") {
                cfg.menu_radius = (n as f32).clamp(0.0, 20.0);
            }
            if let Some(n) = get_num(menu, "fontSize") {
                cfg.menu_font_size = (n as f32).clamp(7.0, 16.0);
            }
        }

        if let Some(dash) = get_obj(root, "dashboard") {
            if let Some(s) = get_str(dash, "fontFamily") {
                cfg.dash_font_family = s.trim().to_string();
            }
            if let Some(n) = get_num(dash, "modelRows") {
                cfg.dash_model_rows = Some(n.round().clamp(1.0, 50.0) as usize);
            }
        }

        if let Some(mods) = get_obj(root, "modules") {
            for name in [
                "shortcut", "pet", "gpu", "cpu", "cputemp", "ram", "volume", "battery", "clock",
            ] {
                if let Some(obj) = get_obj(mods, name) {
                    let entry = ExtraModuleCfg {
                        label: get_str(obj, "label").unwrap_or("").to_string(),
                        color: get_str(obj, "color").unwrap_or("").trim().to_string(),
                        icon_color: get_str(obj, "iconColor").unwrap_or("").trim().to_string(),
                        click_cmd: get_str(obj, "clickCommand")
                            .unwrap_or("")
                            .trim()
                            .to_string(),
                        unit: get_str(obj, "unit").unwrap_or("").trim().to_string(),
                    };
                    cfg.modules.insert(name.to_string(), entry);
                }
            }
            if let Some(arr) = get_arr(mods, "custom") {
                for item in arr.iter().take(16) {
                    let Some(obj) = item.as_obj() else {
                        continue;
                    };
                    cfg.custom.push(ExtraCustomChip {
                        side: get_str(obj, "side")
                            .unwrap_or("left")
                            .trim()
                            .to_ascii_lowercase(),
                        icon_color: get_str(obj, "iconColor").unwrap_or("").trim().to_string(),
                        bg_color: get_str(obj, "bgColor").unwrap_or("").trim().to_string(),
                        active_color: get_str(obj, "activeColor").unwrap_or("").trim().to_string(),
                        active_label: get_str(obj, "activeLabel").unwrap_or("").to_string(),
                        off_label: get_str(obj, "offLabel").unwrap_or("").to_string(),
                        click_cmd: get_str(obj, "clickCommand")
                            .unwrap_or("")
                            .trim()
                            .to_string(),
                    });
                }
            }
        }

        if let Some(toks) = get_obj(root, "tokens") {
            let entry = ExtraModuleCfg {
                label: get_str(toks, "label").unwrap_or("").to_string(),
                color: get_str(toks, "color").unwrap_or("").trim().to_string(),
                icon_color: get_str(toks, "iconColor").unwrap_or("").trim().to_string(),
                click_cmd: String::new(),
                unit: String::new(),
            };
            cfg.modules.insert("tokens".to_string(), entry);
        }

        if let Some(subs) = get_obj(root, "subs") {
            let entry = ExtraModuleCfg {
                label: get_str(subs, "label").unwrap_or("").to_string(),
                color: get_str(subs, "color").unwrap_or("").trim().to_string(),
                icon_color: get_str(subs, "iconColor").unwrap_or("").trim().to_string(),
                click_cmd: String::new(),
                unit: String::new(),
            };
            cfg.modules.insert("subs".to_string(), entry);
        }

        cfg
    }

    pub fn custom_at(&self, idx: usize) -> Option<&ExtraCustomChip> {
        self.custom.get(idx)
    }

    pub fn module(&self, name: &str) -> Option<&ExtraModuleCfg> {
        self.modules.get(name)
    }
}

/// Remove `//` line comments and `/* ... */` block comments outside JSON strings.
fn strip_jsonc(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    let mut in_str = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            out.push(b as char);
            if b == b'\\' && i + 1 < bytes.len() {
                i += 1;
                out.push(bytes[i] as char);
            } else if b == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_str = true;
            out.push('"');
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        // Handle multi-byte UTF-8 safely by copying whole chars when not ASCII.
        if b < 0x80 {
            out.push(b as char);
            i += 1;
        } else {
            let rest = &input[i..];
            if let Some(ch) = rest.chars().next() {
                out.push(ch);
                i += ch.len_utf8();
            } else {
                break;
            }
        }
    }
    out
}

#[derive(Debug)]
enum JsonVal {
    Null,
    Bool,
    Num(f64),
    Str(String),
    Arr(Vec<JsonVal>),
    Obj(Vec<(String, JsonVal)>),
}

impl JsonVal {
    fn as_obj(&self) -> Option<&[(String, JsonVal)]> {
        match self {
            JsonVal::Obj(v) => Some(v),
            _ => None,
        }
    }
}

fn get_val<'a>(obj: &'a [(String, JsonVal)], key: &str) -> Option<&'a JsonVal> {
    obj.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v)
}
fn get_obj<'a>(obj: &'a [(String, JsonVal)], key: &str) -> Option<&'a [(String, JsonVal)]> {
    get_val(obj, key)?.as_obj()
}
fn get_arr<'a>(obj: &'a [(String, JsonVal)], key: &str) -> Option<&'a [JsonVal]> {
    match get_val(obj, key)? {
        JsonVal::Arr(v) => Some(v),
        _ => None,
    }
}
fn get_str<'a>(obj: &'a [(String, JsonVal)], key: &str) -> Option<&'a str> {
    match get_val(obj, key)? {
        JsonVal::Str(s) => Some(s.as_str()),
        _ => None,
    }
}
fn get_num(obj: &[(String, JsonVal)], key: &str) -> Option<f64> {
    match get_val(obj, key)? {
        JsonVal::Num(n) => Some(*n),
        _ => None,
    }
}

struct Parser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self) -> Result<JsonVal, ()> {
        self.skip_ws();
        match self.peek().ok_or(())? {
            b'{' => self.parse_obj(),
            b'[' => self.parse_arr(),
            b'"' => self.parse_str().map(JsonVal::Str),
            b't' => self.expect_lit("true").map(|_| JsonVal::Bool),
            b'f' => self.expect_lit("false").map(|_| JsonVal::Bool),
            b'n' => self.expect_lit("null").map(|_| JsonVal::Null),
            b'-' | b'0'..=b'9' => self.parse_num().map(JsonVal::Num),
            _ => Err(()),
        }
    }

    fn expect_lit(&mut self, lit: &str) -> Result<(), ()> {
        if self.src[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(())
        } else {
            Err(())
        }
    }

    fn parse_obj(&mut self) -> Result<JsonVal, ()> {
        self.pos += 1; // '{'
        let mut pairs = Vec::new();
        loop {
            self.skip_ws();
            if self.peek() == Some(b'}') {
                self.pos += 1;
                return Ok(JsonVal::Obj(pairs));
            }
            let key = self.parse_str()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(());
            }
            self.pos += 1;
            let val = self.parse_value()?;
            pairs.push((key, val));
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonVal::Obj(pairs));
                }
                _ => return Err(()),
            }
        }
    }

    fn parse_arr(&mut self) -> Result<JsonVal, ()> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        loop {
            self.skip_ws();
            if self.peek() == Some(b']') {
                self.pos += 1;
                return Ok(JsonVal::Arr(items));
            }
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonVal::Arr(items));
                }
                _ => return Err(()),
            }
        }
    }

    fn parse_str(&mut self) -> Result<String, ()> {
        self.skip_ws();
        if self.peek() != Some(b'"') {
            return Err(());
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Ok(out);
            }
            if b == b'\\' {
                self.pos += 1;
                let esc = self.peek().ok_or(())?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let end = (self.pos + 4).min(self.bytes.len());
                        let hex = &self.src[self.pos..end];
                        let cp = u32::from_str_radix(hex, 16).map_err(|_| ())?;
                        self.pos = end;
                        if let Some(ch) = char::from_u32(cp) {
                            out.push(ch);
                        }
                    }
                    _ => out.push(esc as char),
                }
            } else if b < 0x80 {
                out.push(b as char);
                self.pos += 1;
            } else {
                let ch = self.src[self.pos..].chars().next().ok_or(())?;
                out.push(ch);
                self.pos += ch.len_utf8();
            }
        }
        Err(())
    }

    fn parse_num(&mut self) -> Result<f64, ()> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        self.src[start..self.pos].parse::<f64>().map_err(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_jsonc_and_preserves_urls() {
        let raw = r##"{
            // bar comment
            "bar": { "backdrop": "solid", "spacing": 10, "paddingX": 20, "borderOpacity": 80, "borderColor": "#112233", },
            /* block comment */
            "menu": { "alpha": 195, "tint": "#EFE8E2", "radius": 10, "fontSize": 10 },
            "dashboard": { "fontFamily": "Delius", "modelRows": 8 },
            "modules": {
                "cputemp": { "unit": "F", "label": "T ", "clickCommand": "htop" },
                "custom": [
                    {
                        "side": "right",
                        "icon": "moon",
                        "iconColor": "#AABBCC",
                        "bgColor": "#F0E0E5",
                        "activeColor": "#006400",
                        "activeLabel": "Night",
                        "offLabel": "Day",
                        "clickCommand": "https://example.com"
                    }
                ]
            }
        }"##;
        let cfg = ExtraCfg::parse(raw);
        assert_eq!(cfg.backdrop, "solid");
        assert_eq!(cfg.bar_spacing, 10.0);
        assert_eq!(cfg.bar_padding_x, 20.0);
        assert_eq!(cfg.bar_border_opacity, 80);
        assert_eq!(cfg.bar_border_color, "#112233");
        assert_eq!(cfg.menu_alpha, 195);
        assert_eq!(cfg.menu_tint, "#EFE8E2");
        assert_eq!(cfg.menu_radius, 10.0);
        assert_eq!(cfg.menu_font_size, 10.0);
        assert_eq!(cfg.dash_font_family, "Delius");
        assert_eq!(cfg.dash_model_rows, Some(8));
        assert_eq!(cfg.module("cputemp").unwrap().unit, "F");
        assert_eq!(cfg.module("cputemp").unwrap().click_cmd, "htop");
        let c = cfg.custom_at(0).unwrap();
        assert_eq!(c.side, "right");
        assert_eq!(c.icon_color, "#AABBCC");
        assert_eq!(c.bg_color, "#F0E0E5");
        assert_eq!(c.active_color, "#006400");
        assert_eq!(c.active_label, "Night");
        assert_eq!(c.off_label, "Day");
        assert_eq!(c.click_cmd, "https://example.com");
    }

    #[test]
    fn handles_malformed_json_gracefully() {
        let cfg = ExtraCfg::parse("{not valid json");
        assert_eq!(cfg.backdrop, "acrylic");
        assert_eq!(cfg.menu_alpha, 210);
        assert!(cfg.custom.is_empty());
    }

    #[test]
    fn clamps_numeric_bounds() {
        let cfg = ExtraCfg::parse(
            r#"{ "bar": { "spacing": 999, "borderOpacity": -10 }, "menu": { "alpha": 10, "radius": 99 }, "dashboard": { "modelRows": 0 } }"#,
        );
        assert_eq!(cfg.bar_spacing, 64.0);
        assert_eq!(cfg.bar_border_opacity, 0);
        assert_eq!(cfg.menu_alpha, 80);
        assert_eq!(cfg.menu_radius, 20.0);
        assert_eq!(cfg.dash_model_rows, Some(1));
    }

    #[test]
    fn strips_comments_with_utf8_text() {
        let cfg = ExtraCfg::parse("{\n  \"bar\": { \"backdrop\": \"solid\" } // 你好\n}");
        assert_eq!(cfg.backdrop, "solid");
    }
}
