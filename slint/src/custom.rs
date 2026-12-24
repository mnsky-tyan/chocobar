//! Cross-platform `modules.custom[]` command-output poller, `$v` formatter,
//! warn-band checker, and toggle state tracker (mirrors `native/src/p_ui.c`).

use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::core_ffi::{self, CustomChipCfg};

#[derive(Clone, Default)]
struct CustomSlot {
    text: String,
    raw: String,
    toggle_on: bool,
    next_poll_ms: u64,
}

#[derive(Clone)]
pub struct CustomState {
    slots: Arc<Mutex<Vec<CustomSlot>>>,
    configs: Arc<Mutex<Vec<CustomChipCfg>>>,
}

fn apply_format(fmt: &str, val: &str) -> String {
    if fmt.is_empty() {
        return val.to_string();
    }
    if let Some(idx) = fmt.find("$v") {
        let mut out = String::with_capacity(fmt.len() + val.len());
        out.push_str(&fmt[..idx]);
        out.push_str(val);
        out.push_str(&fmt[idx + 2..]);
        out
    } else {
        fmt.to_string()
    }
}

fn run_command_capture(cmd: &str) -> Option<String> {
    if cmd.trim().is_empty() {
        return None;
    }
    #[cfg(target_os = "windows")]
    let mut c = {
        use std::os::windows::process::CommandExt;
        let mut c = Command::new("cmd");
        c.args(["/C", cmd]);
        // CREATE_NO_WINDOW so polling never flashes a console window.
        c.creation_flags(0x0800_0000);
        c
    };
    #[cfg(not(target_os = "windows"))]
    let mut c = {
        let mut c = Command::new("sh");
        c.args(["-c", cmd]);
        c
    };
    let out = c.stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout);
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.chars().take(95).collect())
}

pub fn exec_shell_detached(cmd: &str) {
    let cmd = cmd.trim();
    if cmd.is_empty() {
        return;
    }
    #[cfg(target_os = "windows")]
    let mut c = {
        use std::os::windows::process::CommandExt;
        let mut c = Command::new("cmd");
        c.args(["/C", cmd]);
        c.creation_flags(0x0800_0000);
        c
    };
    #[cfg(not(target_os = "windows"))]
    let mut c = {
        let mut c = Command::new("sh");
        c.args(["-c", cmd]);
        c
    };
    let _ = c
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

impl CustomState {
    pub fn new() -> Self {
        let configs = core_ffi::custom_chips();
        let slots = vec![CustomSlot::default(); configs.len()];
        let st = Self {
            slots: Arc::new(Mutex::new(slots)),
            configs: Arc::new(Mutex::new(configs)),
        };
        st.start_poller_if_needed();
        st
    }

    pub fn reload(&self) {
        let fresh = core_ffi::custom_chips();
        {
            let mut cfgs = self.configs.lock().unwrap();
            let mut slots = self.slots.lock().unwrap();
            let mut next_slots = vec![CustomSlot::default(); fresh.len()];
            for (i, s) in next_slots.iter_mut().enumerate() {
                if let Some(old) = slots.get(i) {
                    s.toggle_on = old.toggle_on;
                    s.text = old.text.clone();
                    s.raw = old.raw.clone();
                }
            }
            *cfgs = fresh;
            *slots = next_slots;
        }
        self.start_poller_if_needed();
    }

    fn start_poller_if_needed(&self) {
        static STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        let any = self
            .configs
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.enabled && c.interval_ms > 0 && !c.command.is_empty());
        if !any || STARTED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        let slots_arc = self.slots.clone();
        let cfgs_arc = self.configs.clone();
        let _ = thread::Builder::new()
            .name("chocobar-custom".into())
            .spawn(move || {
                let epoch = Instant::now();
                loop {
                    let now_ms = epoch.elapsed().as_millis() as u64;
                    let snapshot = cfgs_arc.lock().unwrap().clone();
                    for (i, cfg) in snapshot.iter().enumerate() {
                        if !cfg.enabled || cfg.interval_ms <= 0 || cfg.command.is_empty() {
                            continue;
                        }
                        let due = {
                            let slots = slots_arc.lock().unwrap();
                            slots
                                .get(i)
                                .map(|s| now_ms >= s.next_poll_ms)
                                .unwrap_or(false)
                        };
                        if !due {
                            continue;
                        }
                        {
                            let mut slots = slots_arc.lock().unwrap();
                            if let Some(s) = slots.get_mut(i) {
                                s.next_poll_ms = now_ms + (cfg.interval_ms.max(250) as u64);
                            }
                        }
                        if let Some(val) = run_command_capture(&cfg.command) {
                            let formatted = apply_format(&cfg.format, &val);
                            let mut slots = slots_arc.lock().unwrap();
                            if let Some(s) = slots.get_mut(i) {
                                s.text = formatted;
                                s.raw = val;
                            }
                        }
                    }
                    thread::sleep(Duration::from_millis(250));
                }
            });
    }

    pub fn configs(&self) -> Vec<CustomChipCfg> {
        self.configs.lock().unwrap().clone()
    }

    pub fn display_and_warn(&self, idx: usize, cfg: &CustomChipCfg) -> (String, bool) {
        let slots = self.slots.lock().unwrap();
        let slot = slots.get(idx);
        if cfg.interval_ms > 0 {
            let txt = slot
                .map(|s| {
                    if s.text.is_empty() {
                        "\u{2014}".to_string()
                    } else {
                        s.text.clone()
                    }
                })
                .unwrap_or_else(|| "\u{2014}".to_string());
            let mut warn = false;
            if let Some(s) = slot
                && (cfg.warn_above >= 0.0 || cfg.warn_below >= 0.0)
                && !s.raw.is_empty()
                && let Ok(v) = s.raw.parse::<f64>()
            {
                if cfg.warn_above >= 0.0 && v > cfg.warn_above {
                    warn = true;
                }
                if cfg.warn_below >= 0.0 && v < cfg.warn_below {
                    warn = true;
                }
            }
            (txt, warn)
        } else if cfg.toggle {
            let on = slot.map(|s| s.toggle_on).unwrap_or(false);
            (
                format!("{} {}", cfg.label, if on { "on" } else { "off" }),
                false,
            )
        } else {
            (cfg.label.clone(), false)
        }
    }

    pub fn click(&self, idx: usize) {
        let cfg = {
            let cfgs = self.configs.lock().unwrap();
            cfgs.get(idx).cloned()
        };
        let Some(cfg) = cfg else { return };
        if cfg.command.trim().is_empty() {
            return;
        }
        if cfg.toggle {
            let on = {
                let mut slots = self.slots.lock().unwrap();
                if let Some(s) = slots.get_mut(idx) {
                    s.toggle_on = !s.toggle_on;
                    s.toggle_on
                } else {
                    return;
                }
            };
            exec_shell_detached(&format!(
                "{} {}",
                cfg.command,
                if on { "on" } else { "off" }
            ));
        } else {
            exec_shell_detached(&cfg.command);
        }
    }
}
