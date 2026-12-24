//! Thin macOS AppKit `NSPanel` host for Slint's `MinimalSoftwareWindow`.
//! Delegates Objective-C calls to `macos_host.m` (compiled with `-fobjc-arc`).

use std::cell::RefCell;
use std::ffi::{CString, c_char, c_int, c_uint, c_void};
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::platform::software_renderer::{
    MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType, TargetPixel,
};
use slint::platform::{Platform, PlatformError, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{LogicalPosition, PhysicalSize};

use crate::format::{MENU_DISMISSED_BY_PRESS, MENU_ITEMS, MENU_NONE};

const CB_EV_EXPOSE: c_int = 1;
const CB_EV_CLOSE: c_int = 2;
const CB_EV_BTN_PRESS: c_int = 3;
const CB_EV_BTN_RELEASE: c_int = 4;
const CB_EV_MOTION: c_int = 5;
const CB_EV_LEAVE: c_int = 6;
const CB_EV_KEY: c_int = 7;
const CB_EV_RESIZE: c_int = 8;

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct CbMacEvent {
    win: *mut c_void,
    kind: c_int,
    button: c_int,
    x: c_int,
    y: c_int,
    x_root: c_int,
    y_root: c_int,
    w: c_int,
    h: c_int,
    keysym: c_uint,
}

unsafe extern "C" {
    fn macHostInitApp();
    fn macHostScale() -> f64;
    fn macHostScreenWidth() -> c_int;
    fn macHostScreenHeight() -> c_int;
    fn macHostVisibleTopY() -> c_int;
    fn macHostCreateBar(w_pts: c_int, h_pts: c_int) -> *mut c_void;
    fn macHostCreateBoard(
        title: *const c_char,
        x_pts: c_int,
        y_pts: c_int,
        w_pts: c_int,
        h_pts: c_int,
    ) -> *mut c_void;
    fn macHostCreatePopup(
        x_pts: c_int,
        y_pts: c_int,
        w_pts: c_int,
        h_pts: c_int,
        ignores_mouse: c_int,
    ) -> *mut c_void;
    fn macHostSetFrame(win: *mut c_void, x_pts: c_int, y_pts: c_int, w_pts: c_int, h_pts: c_int);
    fn macHostShow(win: *mut c_void, make_key: c_int);
    fn macHostHide(win: *mut c_void);
    fn macHostSetCursorHand(win: *mut c_void, hand: c_int);
    fn macHostPresentBgra(win: *mut c_void, bgra: *const u8, w_px: c_int, h_px: c_int, scale: f64);
    fn macHostDestroy(win: *mut c_void);
    fn macHostPumpEvents(timeout_ms: c_int);
    fn macHostPopEvent(out: *mut CbMacEvent) -> c_int;
    fn macHostFindTarget(
        cls_spec: *const c_char,
        title_spec: *const c_char,
        out_x: *mut c_int,
        out_y: *mut c_int,
        out_w: *mut c_int,
    ) -> c_int;
}

/// Premultiplied BGRA matching `kCGBitmapByteOrder32Little | kCGImageAlphaPremultipliedFirst`.
#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct BgraPremul {
    pub b: u8,
    pub g: u8,
    pub r: u8,
    pub a: u8,
}

impl TargetPixel for BgraPremul {
    fn blend(&mut self, color: PremultipliedRgbaColor) {
        let a = color.alpha as u32;
        if a == 0 {
            return;
        }
        if a == 255 {
            self.b = color.blue;
            self.g = color.green;
            self.r = color.red;
            self.a = 255;
            return;
        }
        let inv = 255 - a;
        self.b = (color.blue as u32 + (self.b as u32 * inv + 127) / 255).min(255) as u8;
        self.g = (color.green as u32 + (self.g as u32 * inv + 127) / 255).min(255) as u8;
        self.r = (color.red as u32 + (self.r as u32 * inv + 127) / 255).min(255) as u8;
        self.a = (a + (self.a as u32 * inv + 127) / 255).min(255) as u8;
    }

    fn from_rgb(red: u8, green: u8, blue: u8) -> Self {
        Self {
            b: blue,
            g: green,
            r: red,
            a: 255,
        }
    }

    fn background() -> Self {
        Self {
            b: 0,
            g: 0,
            r: 0,
            a: 0,
        }
    }
}

pub enum BarEvent {
    Expose,
    ButtonPress {
        button: u32,
        x: i32,
        y: i32,
    },
    ButtonRelease {
        button: u32,
        x_root: i32,
        y_root: i32,
    },
    Motion {
        x: i32,
        y: i32,
        x_root: i32,
        y_root: i32,
    },
    Leave,
    Configure {
        w: i32,
        h: i32,
    },
    #[allow(dead_code)]
    TrayClick {
        button: u32,
        x_root: i32,
        y_root: i32,
    },
}

pub enum BoardEvent {
    Expose,
    CloseRequested,
    ButtonPress {
        button: u32,
        x: i32,
        y: i32,
        x_root: i32,
        y_root: i32,
    },
    ButtonRelease {
        button: u32,
        x: i32,
        y: i32,
    },
    Motion {
        x: i32,
        y: i32,
        x_root: i32,
        y_root: i32,
    },
    Leave,
    KeyPress {
        keysym: u32,
    },
    Configure {
        w: i32,
        h: i32,
    },
    #[allow(dead_code)]
    Moved {
        x: i32,
        y: i32,
    },
}

pub enum RoutedEvent {
    Bar(BarEvent),
    Board(BoardEvent),
}

pub struct BoardHandle {
    pub win: *mut c_void,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub dragging: bool,
    drag_dx: i32,
    drag_dy: i32,
    pixels: Vec<BgraPremul>,
}

thread_local! {
    static NEXT_WINDOW: RefCell<Option<Rc<MinimalSoftwareWindow>>> = const { RefCell::new(None) };
    static START_INSTANT: Instant = Instant::now();
}

pub struct SlintSoftwarePlatform;

impl Platform for SlintSoftwarePlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        let win = NEXT_WINDOW.with(|slot| slot.borrow_mut().take());
        Ok(win.unwrap_or_else(|| MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer)))
    }

    fn duration_since_start(&self) -> Duration {
        START_INSTANT.with(|t| t.elapsed())
    }
}

pub fn install_platform() -> Result<(), PlatformError> {
    slint::platform::set_platform(Box::new(SlintSoftwarePlatform))
        .map_err(|_| PlatformError::Other("Slint platform already installed".into()))
}

pub fn prepare_next_window() -> Rc<MinimalSoftwareWindow> {
    let win = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    NEXT_WINDOW.with(|slot| *slot.borrow_mut() = Some(win.clone()));
    win
}

pub struct MacHost {
    pub win: *mut c_void,
    pub scale: f64,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub hidden: bool,
    cur_is_hand: bool,
    pixels: Vec<BgraPremul>,
    tip_win: *mut c_void,
    tip_text: String,
    tip_pixels: Vec<BgraPremul>,
}

impl MacHost {
    pub fn open(initial_w: i32, initial_h: i32) -> Result<Self, String> {
        unsafe { macHostInitApp() };
        let scale = unsafe { macHostScale() }.clamp(1.0, 4.0);
        let w = initial_w.max(10);
        let h = initial_h.max(8);
        let win = unsafe { macHostCreateBar(w, h) };
        if win.is_null() {
            return Err("macHostCreateBar failed".into());
        }
        let pw = (w as f64 * scale + 0.5) as i32;
        let ph = (h as f64 * scale + 0.5) as i32;
        Ok(Self {
            win,
            scale,
            x: 0,
            y: 0,
            w: pw,
            h: ph,
            hidden: true,
            cur_is_hand: false,
            pixels: vec![BgraPremul::default(); (pw * ph) as usize],
            tip_win: std::ptr::null_mut(),
            tip_text: String::new(),
            tip_pixels: Vec::new(),
        })
    }

    pub fn screen_width(&self) -> i32 {
        (unsafe { macHostScreenWidth() } as f64 * self.scale + 0.5) as i32
    }

    pub fn screen_height(&self) -> i32 {
        (unsafe { macHostScreenHeight() } as f64 * self.scale + 0.5) as i32
    }

    pub fn visible_top_px(&self) -> i32 {
        (unsafe { macHostVisibleTopY() } as f64 * self.scale + 0.5) as i32
    }

    pub fn find_target_terminal(
        &self,
        spec_cls: &str,
        spec_title: &str,
    ) -> Option<(i32, i32, i32)> {
        let c = CString::new(spec_cls).unwrap_or_default();
        let t = CString::new(spec_title).unwrap_or_default();
        let (mut x, mut y, mut w) = (0, 0, 0);
        let ok = unsafe { macHostFindTarget(c.as_ptr(), t.as_ptr(), &mut x, &mut y, &mut w) };
        if ok != 0 {
            Some((
                (x as f64 * self.scale + 0.5) as i32,
                (y as f64 * self.scale + 0.5) as i32,
                (w as f64 * self.scale + 0.5) as i32,
            ))
        } else {
            None
        }
    }

    pub fn apply_shape(&mut self, _radius_css: f64) {}

    fn set_frame_px(&self, win: *mut c_void, x: i32, y: i32, w: i32, h: i32) {
        let s = self.scale;
        unsafe {
            macHostSetFrame(
                win,
                (x as f64 / s).round() as c_int,
                (y as f64 / s).round() as c_int,
                (w as f64 / s).round() as c_int,
                (h as f64 / s).round() as c_int,
            );
        }
    }

    pub fn sync_size(&mut self, w: i32, h: i32, _radius_css: f64) {
        let w = w.max(1);
        let h = h.max(1);
        if w == self.w && h == self.h {
            return;
        }
        self.w = w;
        self.h = h;
        self.pixels.resize((w * h) as usize, BgraPremul::default());
    }

    pub fn resize(&mut self, w: i32, h: i32, _radius_css: f64) {
        let w = w.max(80);
        let h = h.max(8);
        if w == self.w && h == self.h {
            return;
        }
        self.w = w;
        self.h = h;
        self.pixels.resize((w * h) as usize, BgraPremul::default());
        self.set_frame_px(self.win, self.x, self.y, w, h);
    }

    pub fn move_to(&mut self, x: i32, y: i32) {
        if x == self.x && y == self.y {
            return;
        }
        self.x = x;
        self.y = y;
        self.set_frame_px(self.win, x, y, self.w, self.h);
    }

    pub fn map_and_after_map(&mut self) {
        self.hidden = false;
        unsafe { macHostShow(self.win, 0) };
    }

    pub fn unmap(&mut self) {
        if self.hidden {
            return;
        }
        self.hidden = true;
        unsafe { macHostHide(self.win) };
    }

    pub fn set_cursor_hand(&mut self, hand: bool) {
        if hand == self.cur_is_hand {
            return;
        }
        self.cur_is_hand = hand;
        unsafe { macHostSetCursorHand(self.win, if hand { 1 } else { 0 }) };
    }

    pub fn show_tooltip(
        &mut self,
        text: &str,
        cx_pts: i32,
        cy_pts: i32,
        tip_win: &crate::TooltipWindow,
        sw: &MinimalSoftwareWindow,
    ) {
        if text.is_empty() {
            self.hide_tooltip();
            return;
        }
        if self.tip_win.is_null() {
            self.tip_win = unsafe { macHostCreatePopup(0, 0, 16, 16, 1) };
            if self.tip_win.is_null() {
                return;
            }
        }
        tip_win.set_text(slint::SharedString::from(text));
        sw.dispatch_event(WindowEvent::ScaleFactorChanged {
            scale_factor: self.scale as f32,
        });
        let w_css = tip_win.get_content_width().max(24.0) as f64;
        let h_css = tip_win.get_content_height().max(18.0) as f64;
        let scr_w = unsafe { macHostScreenWidth() };
        let scr_h = unsafe { macHostScreenHeight() };
        let mut x = cx_pts + 6;
        let mut y = cy_pts + 16;
        if x + w_css as i32 > scr_w {
            x = cx_pts - w_css as i32 - 6;
        }
        if y + h_css as i32 > scr_h {
            y = cy_pts - h_css as i32 - 14;
        }
        x = x.max(0);
        y = y.max(0);
        let wp = (w_css * self.scale + 0.5) as i32;
        let hp = (h_css * self.scale + 0.5) as i32;
        let needed = (wp * hp) as usize;
        if self.tip_pixels.len() != needed {
            self.tip_pixels.resize(needed, BgraPremul::default());
        }
        self.tip_pixels.fill(BgraPremul::default());
        sw.set_size(PhysicalSize::new(wp as u32, hp as u32));
        sw.request_redraw();
        sw.draw_if_needed(|renderer| {
            renderer.render(&mut self.tip_pixels, wp as usize);
        });
        unsafe {
            macHostSetFrame(
                self.tip_win,
                x,
                y,
                w_css.round() as c_int,
                h_css.round() as c_int,
            );
            macHostPresentBgra(
                self.tip_win,
                self.tip_pixels.as_ptr() as *const u8,
                wp,
                hp,
                self.scale,
            );
            macHostShow(self.tip_win, 0);
        }
        self.tip_text = text.to_string();
    }

    pub fn hide_tooltip(&mut self) {
        if self.tip_win.is_null() || self.tip_text.is_empty() {
            return;
        }
        self.tip_text.clear();
        unsafe { macHostHide(self.tip_win) };
    }

    pub fn sync_tray(&mut self, _show: bool, _tip: &str) {}

    pub fn present_slint(&mut self, sw: &MinimalSoftwareWindow) {
        sw.dispatch_event(WindowEvent::ScaleFactorChanged {
            scale_factor: self.scale as f32,
        });
        sw.set_size(PhysicalSize::new(self.w as u32, self.h as u32));
        let needed = (self.w * self.h) as usize;
        if self.pixels.len() != needed {
            self.pixels.resize(needed, BgraPremul::default());
        }
        self.pixels.fill(BgraPremul::default());
        sw.request_redraw();
        let w_usize = self.w as usize;
        sw.draw_if_needed(|renderer| {
            renderer.render(&mut self.pixels, w_usize);
        });
        unsafe {
            macHostPresentBgra(
                self.win,
                self.pixels.as_ptr() as *const u8,
                self.w,
                self.h,
                self.scale,
            );
        }
    }

    pub fn open_board(&self, title: &str, _res_name: &str, w_css: i32, h_css: i32) -> BoardHandle {
        let w = (w_css as f64 * self.scale + 0.5).max(320.0) as i32;
        let h = (h_css as f64 * self.scale + 0.5).max(200.0) as i32;
        let x = ((self.screen_width() - w) / 2).max(0);
        let y = ((self.screen_height() - h) / 2).max(0);
        let ctitle = CString::new(title).unwrap_or_default();
        let win = unsafe {
            macHostCreateBoard(
                ctitle.as_ptr(),
                (x as f64 / self.scale).round() as c_int,
                (y as f64 / self.scale).round() as c_int,
                (w as f64 / self.scale).round() as c_int,
                (h as f64 / self.scale).round() as c_int,
            )
        };
        BoardHandle {
            win,
            x,
            y,
            w,
            h,
            dragging: false,
            drag_dx: 0,
            drag_dy: 0,
            pixels: vec![BgraPremul::default(); (w * h) as usize],
        }
    }

    pub fn board_fit_and_center(
        &self,
        b: &mut BoardHandle,
        h_css: f64,
        _radius_css: f64,
        recenter: bool,
    ) {
        let max_h = (self.screen_height() - (40.0 * self.scale) as i32).max(200);
        let new_h = ((h_css * self.scale + 0.5) as i32).clamp(180, max_h);
        if new_h != b.h {
            b.h = new_h;
            b.pixels.resize((b.w * b.h) as usize, BgraPremul::default());
        }
        if recenter {
            b.x = ((self.screen_width() - b.w) / 2).max(0);
            b.y = ((self.screen_height() - b.h) / 2).max(0);
        }
        self.set_frame_px(b.win, b.x, b.y, b.w, b.h);
    }

    pub fn board_sync_size(&self, b: &mut BoardHandle, w: i32, h: i32, _radius_css: f64) {
        let w = w.max(1);
        let h = h.max(1);
        if w == b.w && h == b.h {
            return;
        }
        b.w = w;
        b.h = h;
        b.pixels.resize((w * h) as usize, BgraPremul::default());
    }

    pub fn board_map(&self, b: &BoardHandle) {
        unsafe { macHostShow(b.win, 1) };
    }

    pub fn board_begin_drag(&self, b: &mut BoardHandle, x_root: i32, y_root: i32) {
        b.dragging = true;
        b.drag_dx = x_root - (b.x as f64 / self.scale).round() as i32;
        b.drag_dy = y_root - (b.y as f64 / self.scale).round() as i32;
    }

    pub fn board_drag_move(&self, b: &mut BoardHandle, x_root: i32, y_root: i32) {
        if !b.dragging {
            return;
        }
        let nx = (x_root - b.drag_dx) as f64 * self.scale;
        let ny = (y_root - b.drag_dy) as f64 * self.scale;
        b.x = nx.round() as i32;
        b.y = ny.round() as i32;
        self.set_frame_px(b.win, b.x, b.y, b.w, b.h);
    }

    pub fn board_end_drag(&self, b: &mut BoardHandle) {
        b.dragging = false;
    }

    pub fn board_present_slint(&self, b: &mut BoardHandle, sw: &MinimalSoftwareWindow) {
        sw.dispatch_event(WindowEvent::ScaleFactorChanged {
            scale_factor: self.scale as f32,
        });
        sw.set_size(PhysicalSize::new(b.w as u32, b.h as u32));
        let needed = (b.w * b.h) as usize;
        if b.pixels.len() != needed {
            b.pixels.resize(needed, BgraPremul::default());
        }
        b.pixels.fill(BgraPremul::default());
        sw.request_redraw();
        let w_usize = b.w as usize;
        sw.draw_if_needed(|renderer| {
            renderer.render(&mut b.pixels, w_usize);
        });
        unsafe {
            macHostPresentBgra(b.win, b.pixels.as_ptr() as *const u8, b.w, b.h, self.scale);
        }
    }

    pub fn close_board(&self, b: BoardHandle) {
        unsafe { macHostDestroy(b.win) };
    }

    pub fn wait_or_drain_routed(
        &self,
        timeout_ms: i32,
        board_win: Option<*mut c_void>,
        out: &mut Vec<RoutedEvent>,
    ) {
        out.clear();
        unsafe { macHostPumpEvents(timeout_ms) };
        let mut ev = CbMacEvent::default();
        while unsafe { macHostPopEvent(&mut ev) } != 0 {
            if Some(ev.win) == board_win {
                match ev.kind {
                    CB_EV_EXPOSE => out.push(RoutedEvent::Board(BoardEvent::Expose)),
                    CB_EV_CLOSE => out.push(RoutedEvent::Board(BoardEvent::CloseRequested)),
                    CB_EV_RESIZE => out.push(RoutedEvent::Board(BoardEvent::Configure {
                        w: ev.w,
                        h: ev.h,
                    })),
                    CB_EV_MOTION => out.push(RoutedEvent::Board(BoardEvent::Motion {
                        x: ev.x,
                        y: ev.y,
                        x_root: ev.x_root,
                        y_root: ev.y_root,
                    })),
                    CB_EV_LEAVE => out.push(RoutedEvent::Board(BoardEvent::Leave)),
                    CB_EV_BTN_PRESS => out.push(RoutedEvent::Board(BoardEvent::ButtonPress {
                        button: ev.button as u32,
                        x: ev.x,
                        y: ev.y,
                        x_root: ev.x_root,
                        y_root: ev.y_root,
                    })),
                    CB_EV_BTN_RELEASE => out.push(RoutedEvent::Board(BoardEvent::ButtonRelease {
                        button: ev.button as u32,
                        x: ev.x,
                        y: ev.y,
                    })),
                    CB_EV_KEY => out.push(RoutedEvent::Board(BoardEvent::KeyPress {
                        keysym: ev.keysym,
                    })),
                    _ => {}
                }
                continue;
            }
            if ev.win != self.win {
                continue;
            }
            match ev.kind {
                CB_EV_EXPOSE => out.push(RoutedEvent::Bar(BarEvent::Expose)),
                CB_EV_MOTION => out.push(RoutedEvent::Bar(BarEvent::Motion {
                    x: ev.x,
                    y: ev.y,
                    x_root: ev.x_root,
                    y_root: ev.y_root,
                })),
                CB_EV_LEAVE => out.push(RoutedEvent::Bar(BarEvent::Leave)),
                CB_EV_BTN_PRESS => out.push(RoutedEvent::Bar(BarEvent::ButtonPress {
                    button: ev.button as u32,
                    x: ev.x,
                    y: ev.y,
                })),
                CB_EV_BTN_RELEASE => out.push(RoutedEvent::Bar(BarEvent::ButtonRelease {
                    button: ev.button as u32,
                    x_root: ev.x_root,
                    y_root: ev.y_root,
                })),
                _ => {}
            }
        }
    }

    pub fn run_popup_menu(
        &self,
        at_x_pts: i32,
        at_y_pts: i32,
        menu_w_css: f64,
        _radius_css: f64,
        menu_win: &crate::MenuWindow,
        sw: &MinimalSoftwareWindow,
    ) -> i32 {
        let mut h_css: f64 = 8.0;
        for item in MENU_ITEMS {
            h_css += if item.separator { 5.0 } else { 21.0 };
        }
        let scr_w = unsafe { macHostScreenWidth() };
        let scr_h = unsafe { macHostScreenHeight() };
        let mx = at_x_pts.clamp(0, (scr_w - menu_w_css as i32).max(0));
        let my = at_y_pts.clamp(0, (scr_h - h_css as i32).max(0));
        let mwin = unsafe {
            macHostCreatePopup(
                mx,
                my,
                menu_w_css.round() as c_int,
                h_css.round() as c_int,
                0,
            )
        };
        if mwin.is_null() {
            return MENU_NONE;
        }
        let wp = (menu_w_css * self.scale + 0.5) as i32;
        let hp = (h_css * self.scale + 0.5) as i32;
        let mut buf = vec![BgraPremul::default(); (wp * hp) as usize];
        sw.dispatch_event(WindowEvent::ScaleFactorChanged {
            scale_factor: self.scale as f32,
        });
        sw.set_size(PhysicalSize::new(wp as u32, hp as u32));

        let hit_test = |px: i32, py: i32| -> i32 {
            if px < 0 || px >= wp || py < 0 || py >= hp {
                return -1;
            }
            let mut y = 4.0 * self.scale;
            for (i, item) in MENU_ITEMS.iter().enumerate() {
                let rh = (if item.separator { 5.0 } else { 21.0 }) * self.scale;
                if !item.separator && (py as f64) >= y && (py as f64) < y + rh {
                    return i as i32;
                }
                y += rh;
            }
            -1
        };
        let paint = |hover: i32, buf: &mut Vec<BgraPremul>| {
            menu_win.set_hover_index(hover);
            buf.fill(BgraPremul::default());
            sw.request_redraw();
            sw.draw_if_needed(|renderer| {
                renderer.render(buf, wp as usize);
            });
            unsafe {
                macHostPresentBgra(mwin, buf.as_ptr() as *const u8, wp, hp, self.scale);
            }
        };

        let mut hover = -1i32;
        let mut result = MENU_NONE;
        paint(hover, &mut buf);
        unsafe { macHostShow(mwin, 1) };

        let mut running = true;
        while running && !crate::QUIT.load(std::sync::atomic::Ordering::Relaxed) {
            unsafe { macHostPumpEvents(100) };
            let mut ev = CbMacEvent::default();
            while unsafe { macHostPopEvent(&mut ev) } != 0 {
                if ev.win != mwin {
                    if ev.kind == CB_EV_BTN_PRESS {
                        result = MENU_DISMISSED_BY_PRESS;
                        running = false;
                    }
                    continue;
                }
                match ev.kind {
                    CB_EV_MOTION => {
                        let hn = hit_test(ev.x, ev.y);
                        if hn != hover {
                            hover = hn;
                            paint(hover, &mut buf);
                        }
                    }
                    CB_EV_BTN_PRESS => {
                        if ev.x < 0 || ev.x >= wp || ev.y < 0 || ev.y >= hp {
                            result = MENU_DISMISSED_BY_PRESS;
                            running = false;
                        }
                    }
                    CB_EV_BTN_RELEASE => {
                        let idx = hit_test(ev.x, ev.y);
                        if idx >= 0 {
                            result = MENU_ITEMS[idx as usize].id;
                        }
                        running = false;
                    }
                    CB_EV_KEY => match ev.keysym {
                        0xff1b => {
                            result = MENU_NONE;
                            running = false;
                        }
                        0xff0d => {
                            if hover >= 0 && (hover as usize) < MENU_ITEMS.len() {
                                let it = &MENU_ITEMS[hover as usize];
                                if !it.separator {
                                    result = it.id;
                                }
                            }
                            running = false;
                        }
                        0xff54 => {
                            let mut next = hover;
                            for _ in 0..MENU_ITEMS.len() {
                                next = (next + 1) % MENU_ITEMS.len() as i32;
                                if !MENU_ITEMS[next as usize].separator {
                                    break;
                                }
                            }
                            hover = next;
                            paint(hover, &mut buf);
                        }
                        0xff52 => {
                            let mut next = if hover <= 0 {
                                MENU_ITEMS.len() as i32
                            } else {
                                hover
                            };
                            for _ in 0..MENU_ITEMS.len() {
                                next =
                                    (next - 1 + MENU_ITEMS.len() as i32) % MENU_ITEMS.len() as i32;
                                if !MENU_ITEMS[next as usize].separator {
                                    break;
                                }
                            }
                            hover = next;
                            paint(hover, &mut buf);
                        }
                        _ => {}
                    },
                    _ => {}
                }
            }
        }
        unsafe { macHostDestroy(mwin) };
        result
    }
}

impl Drop for MacHost {
    fn drop(&mut self) {
        if !self.tip_win.is_null() {
            unsafe { macHostDestroy(self.tip_win) };
        }
        unsafe { macHostDestroy(self.win) };
    }
}

pub fn dispatch_pointer_move(sw: &MinimalSoftwareWindow, scale: f64, x: i32, y: i32) {
    sw.dispatch_event(WindowEvent::PointerMoved {
        position: LogicalPosition::new(x as f32 / scale as f32, y as f32 / scale as f32),
    });
}

pub fn dispatch_pointer_press(sw: &MinimalSoftwareWindow, scale: f64, x: i32, y: i32) {
    let pos = LogicalPosition::new(x as f32 / scale as f32, y as f32 / scale as f32);
    sw.dispatch_event(WindowEvent::PointerPressed {
        position: pos,
        button: PointerEventButton::Left,
    });
}

pub fn dispatch_pointer_release(sw: &MinimalSoftwareWindow, scale: f64, x: i32, y: i32) {
    let pos = LogicalPosition::new(x as f32 / scale as f32, y as f32 / scale as f32);
    sw.dispatch_event(WindowEvent::PointerReleased {
        position: pos,
        button: PointerEventButton::Left,
    });
}

pub fn dispatch_pointer_left(sw: &MinimalSoftwareWindow, scale: f64, x: i32, y: i32) {
    dispatch_pointer_press(sw, scale, x, y);
    dispatch_pointer_release(sw, scale, x, y);
}

pub fn dispatch_pointer_exit(sw: &MinimalSoftwareWindow) {
    sw.dispatch_event(WindowEvent::PointerExited);
}
