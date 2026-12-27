//! Cross-platform `modules.custom[]` command-output poller, `$v` formatter,
//! warn-band checker, and toggle state tracker (mirrors `native/src/p_ui.c`).

use std::collections::HashMap;
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::core_ffi::{self, CustomChipCfg};
use crate::extra_cfg::ExtraCustomChip;

const POLL_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_CAPTURE_BYTES: usize = 4096;

#[derive(Clone, Default)]
struct CustomSlot {
    key: String,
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

fn chip_identity(cfg: &CustomChipCfg) -> String {
    format!("{}\x1f{}\x1f{}", cfg.command, cfg.label, cfg.icon)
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

fn first_trimmed_line(bytes: &[u8]) -> Option<String> {
    let s = String::from_utf8_lossy(bytes);
    let line = s.lines().next()?.trim();
    if line.is_empty() {
        return None;
    }
    Some(line.chars().take(95).collect())
}

fn run_command_capture(cmd: &str) -> Option<String> {
    run_command_capture_with_timeout(cmd, POLL_TIMEOUT)
}

fn run_command_capture_with_timeout(cmd: &str, timeout: Duration) -> Option<String> {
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
    let mut child = c
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    // Drain stdout on a helper thread (capped at MAX_CAPTURE_BYTES) so a chatty
    // child never blocks on a full pipe before the timeout check can kill it.
    let reader = child.stdout.take().map(|mut stdout| {
        thread::spawn(move || {
            let mut buf = Vec::with_capacity(256);
            let mut chunk = [0u8; 512];
            while buf.len() < MAX_CAPTURE_BYTES {
                match stdout.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let take = (MAX_CAPTURE_BYTES - buf.len()).min(n);
                        buf.extend_from_slice(&chunk[..take]);
                    }
                }
            }
            buf
        })
    });

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                thread::sleep(Duration::from_millis(50));
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };

    if !status.success() {
        return None;
    }
    let bytes = reader.and_then(|h| h.join().ok()).unwrap_or_default();
    first_trimmed_line(&bytes)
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
        let slots = configs
            .iter()
            .map(|c| CustomSlot {
                key: chip_identity(c),
                ..CustomSlot::default()
            })
            .collect();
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
            // Preserve toggle states and cached outputs by chip identity rather than
            // array position so reordering custom chips never scrambles states.
            let old_by_key: HashMap<String, CustomSlot> =
                slots.drain(..).map(|s| (s.key.clone(), s)).collect();
            let next_slots: Vec<CustomSlot> = fresh
                .iter()
                .map(|c| {
                    let key = chip_identity(c);
                    if let Some(old) = old_by_key.get(&key) {
                        CustomSlot {
                            key,
                            text: old.text.clone(),
                            raw: old.raw.clone(),
                            toggle_on: old.toggle_on,
                            next_poll_ms: 0,
                        }
                    } else {
                        CustomSlot {
                            key,
                            ..CustomSlot::default()
                        }
                    }
                })
                .collect();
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
                            if let Some(s) = slots.get_mut(i)
                                && s.key == chip_identity(cfg)
                            {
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

    /// Returns `(display_text, is_warn, is_toggle_on)`.
    pub fn display_state(
        &self,
        idx: usize,
        cfg: &CustomChipCfg,
        extra: Option<&ExtraCustomChip>,
    ) -> (String, bool, bool) {
        let slots = self.slots.lock().unwrap();
        let slot = slots.get(idx);
        if cfg.interval_ms > 0 {
            let val = slot
                .map(|s| s.text.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("\u{2014}");
            let txt = if cfg.format.is_empty() && !cfg.label.is_empty() && val != "\u{2014}" {
                format!("{} {val}", cfg.label)
            } else {
                val.to_string()
            };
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
            (txt, warn, false)
        } else if cfg.toggle {
            let on = slot.map(|s| s.toggle_on).unwrap_or(false);
            let txt = if on {
                if let Some(ex) = extra
                    && !ex.active_label.is_empty()
                {
                    ex.active_label.clone()
                } else if cfg.label.is_empty() {
                    "on".to_string()
                } else {
                    format!("{} on", cfg.label)
                }
            } else if let Some(ex) = extra
                && !ex.off_label.is_empty()
            {
                ex.off_label.clone()
            } else if cfg.label.is_empty() {
                "off".to_string()
            } else {
                format!("{} off", cfg.label)
            };
            (txt, false, on)
        } else {
            (cfg.label.clone(), false, false)
        }
    }

    pub fn click(&self, idx: usize, extra: Option<&ExtraCustomChip>) {
        let cfg = {
            let cfgs = self.configs.lock().unwrap();
            cfgs.get(idx).cloned()
        };
        let Some(cfg) = cfg else { return };

        // Polled chips run `clickCommand` if configured; otherwise clicking does nothing
        // so users never accidentally fire their polling script on click.
        if cfg.interval_ms > 0 {
            if let Some(ex) = extra
                && !ex.click_cmd.is_empty()
            {
                exec_shell_detached(&ex.click_cmd);
            }
            return;
        }

        let cmd = if let Some(ex) = extra
            && !ex.click_cmd.is_empty()
        {
            ex.click_cmd.as_str()
        } else {
            cfg.command.as_str()
        };
        if cmd.trim().is_empty() {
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
            exec_shell_detached(&format!("{cmd} {}", if on { "on" } else { "off" }));
        } else {
            exec_shell_detached(cmd);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_substitutes_placeholder_or_literal() {
        assert_eq!(apply_format("", "42"), "42");
        assert_eq!(apply_format("$v C", "61"), "61 C");
        assert_eq!(apply_format("ok", "ignored"), "ok");
    }

    #[test]
    fn captures_only_first_trimmed_line() {
        assert_eq!(
            first_trimmed_line(b"  first line  \nsecond line\n"),
            Some("first line".to_string())
        );
        assert_eq!(first_trimmed_line(b"   \n\n"), None);
    }

    #[cfg(unix)]
    #[test]
    fn capture_kills_command_past_timeout() {
        let start = Instant::now();
        let res =
            run_command_capture_with_timeout("sleep 5 && echo late", Duration::from_millis(200));
        assert!(res.is_none());
        assert!(start.elapsed() < Duration::from_secs(2));
    }
}
