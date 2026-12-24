use std::cell::RefCell;
use std::ffi::{CString, c_char, c_int, c_long, c_uchar, c_uint, c_ulong, c_void};
use std::mem::{self, MaybeUninit};
use std::ptr;
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::platform::software_renderer::{
    MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType, TargetPixel,
};
use slint::platform::{Platform, PlatformError, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{LogicalPosition, PhysicalSize};
use x11::{xcursor, xfixes, xlib, xrender};

use crate::format::{MENU_DISMISSED_BY_PRESS, MENU_ITEMS, MENU_NONE};

/// Premultiplied BGRA pixel layout matching X11 32-bit TrueColor ARGB visuals on LE hosts.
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

unsafe extern "C" fn on_x_error(dpy: *mut xlib::Display, err: *mut xlib::XErrorEvent) -> c_int {
    let mut buf = [0i8; 200];
    unsafe {
        xlib::XGetErrorText(dpy, (*err).error_code as c_int, buf.as_mut_ptr(), 200);
        let msg = std::ffi::CStr::from_ptr(buf.as_ptr()).to_string_lossy();
        eprintln!(
            "chocobar-slint: X error ignored: {} (request {})",
            msg,
            (*err).request_code
        );
    }
    0
}

unsafe extern "C" fn on_x_io_error(_dpy: *mut xlib::Display) -> c_int {
    eprintln!("chocobar-slint: X connection lost; exiting");
    unsafe { libc::_exit(3) };
}

/// Integer-steps rounded rectangle scanlines (mirrors `linux/src/linux_shape.c`).
/// Deriving the middle band from integer `steps` avoids the 1 px hairline gap.
fn rounded_rect_scanlines(w: i32, h: i32, radius: f64, max_rects: usize) -> Vec<xlib::XRectangle> {
    let mut rects = Vec::with_capacity(max_rects.min(80));
    if radius < 0.5 || max_rects == 0 {
        rects.push(xlib::XRectangle {
            x: 0,
            y: 0,
            width: w.max(1) as u16,
            height: h.max(1) as u16,
        });
        return rects;
    }
    let max_steps = (max_rects as i32 / 2 - 2).max(0);
    let steps = ((radius + 0.5) as i32).min(max_steps).min(h / 2).max(0);
    for i in 0..steps {
        let dy = radius - i as f64;
        let inset = radius - (radius * radius - dy * dy).max(0.0).sqrt();
        rects.push(xlib::XRectangle {
            x: inset as i16,
            y: i as i16,
            width: (w as f64 - 2.0 * inset).max(1.0) as u16,
            height: 1,
        });
    }
    if rects.len() < max_rects {
        rects.push(xlib::XRectangle {
            x: 0,
            y: steps as i16,
            width: w.max(1) as u16,
            height: (h - 2 * steps).max(1) as u16,
        });
    }
    for i in 0..steps {
        if rects.len() >= max_rects {
            break;
        }
        // i=0 sits right under the full-width middle band (dy=1);
        // i=steps-1 is the bottommost corner row (dy=steps).
        let dy = (i + 1) as f64;
        let inset = radius - (radius * radius - dy * dy).max(0.0).sqrt();
        rects.push(xlib::XRectangle {
            x: inset as i16,
            y: (h - steps + i) as i16,
            width: (w as f64 - 2.0 * inset).max(1.0) as u16,
            height: 1,
        });
    }
    rects
}

#[repr(C)]
struct MotifHints {
    flags: c_ulong,
    functions: c_ulong,
    decorations: c_ulong,
    input_mode: c_long,
    status: c_ulong,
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
    pub win: xlib::Window,
    gc: xlib::GC,
    region: xfixes::XserverRegion,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub dragging: bool,
    drag_dx: i32,
    drag_dy: i32,
    #[allow(dead_code)]
    wm_delete: xlib::Atom,
    pixels: Vec<BgraPremul>,
}

pub struct X11Host {
    pub dpy: *mut xlib::Display,
    pub screen: c_int,
    pub root: xlib::Window,
    pub visual: *mut xlib::Visual,
    pub cmap: xlib::Colormap,
    pub win: xlib::Window,
    pub gc: xlib::GC,
    pub scale: f64,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub hidden: bool,
    region: xfixes::XserverRegion,
    cur_arrow: xlib::Cursor,
    cur_hand: xlib::Cursor,
    cur_is_hand: bool,
    pixels: Vec<BgraPremul>,
    tip_win: xlib::Window,
    tip_gc: xlib::GC,
    tip_text: String,
    tip_pixels: Vec<BgraPremul>,
}

impl X11Host {
    pub fn open(initial_w: i32, initial_h: i32) -> Result<Self, String> {
        unsafe {
            xlib::XSetErrorHandler(Some(on_x_error));
            xlib::XSetIOErrorHandler(Some(on_x_io_error));
            let dpy = xlib::XOpenDisplay(ptr::null());
            if dpy.is_null() {
                return Err("cannot open X display (is DISPLAY set?)".into());
            }
            let screen = xlib::XDefaultScreen(dpy);
            let root = xlib::XRootWindow(dpy, screen);

            // Mandatory 32-bit ARGB TrueColor visual; depth 24 drops alpha.
            let mut vinfo: MaybeUninit<xlib::XVisualInfo> = MaybeUninit::uninit();
            if xlib::XMatchVisualInfo(dpy, screen, 32, xlib::TrueColor, vinfo.as_mut_ptr()) == 0 {
                xlib::XCloseDisplay(dpy);
                return Err("no 32-bit ARGB visual on this screen".into());
            }
            let vinfo = vinfo.assume_init();
            let visual = vinfo.visual;
            let pfmt = xrender::XRenderFindVisualFormat(dpy, visual);
            if pfmt.is_null() || (*pfmt).direct.alphaMask == 0 {
                xlib::XCloseDisplay(dpy);
                return Err("chosen 32-bit visual has no alpha channel".into());
            }
            let mut ev_base = 0;
            let mut err_base = 0;
            if xfixes::XFixesQueryExtension(dpy, &mut ev_base, &mut err_base) == 0 {
                xlib::XCloseDisplay(dpy);
                return Err("XFixes extension missing".into());
            }

            let cmap = xlib::XCreateColormap(dpy, root, visual, xlib::AllocNone);
            let scale = detect_scale(dpy, screen);
            let w = initial_w.max(10);
            let h = initial_h.max(8);

            let mut swa: xlib::XSetWindowAttributes = mem::zeroed();
            swa.background_pixel = 0;
            swa.border_pixel = 0;
            swa.colormap = cmap;
            swa.event_mask = xlib::ExposureMask
                | xlib::ButtonPressMask
                | xlib::ButtonReleaseMask
                | xlib::ButtonMotionMask
                | xlib::PointerMotionMask
                | xlib::LeaveWindowMask
                | xlib::KeyPressMask
                | xlib::StructureNotifyMask;

            // Managed window (NOT override-redirect) so KWin honours BELOW layer.
            // CWEventMask is mandatory or X drops every input event.
            let win = xlib::XCreateWindow(
                dpy,
                root,
                0,
                0,
                w as c_uint,
                h as c_uint,
                0,
                32,
                xlib::InputOutput as c_uint,
                visual,
                xlib::CWBackPixel | xlib::CWBorderPixel | xlib::CWColormap | xlib::CWEventMask,
                &mut swa,
            );

            // Set pre-map EWMH/Motif/WM hints: BELOW, undecorated, no focus steal.
            // Deliberately NO _KDE_NET_WM_BLUR_BEHIND_REGION (see AGENTS.md).
            set_bar_state_atoms(dpy, win);
            let mut wm_hints: xlib::XWMHints = mem::zeroed();
            wm_hints.flags = xlib::InputHint;
            wm_hints.input = xlib::False;
            xlib::XSetWMHints(dpy, win, &mut wm_hints);

            let mh = MotifHints {
                flags: 2, // MWM_HINTS_DECORATIONS
                functions: 0,
                decorations: 0,
                input_mode: 0,
                status: 0,
            };
            let motif_atom = intern(dpy, "_MOTIF_WM_HINTS");
            xlib::XChangeProperty(
                dpy,
                win,
                motif_atom,
                motif_atom,
                32,
                xlib::PropModeReplace,
                &mh as *const MotifHints as *const c_uchar,
                5,
            );

            let wm_type = intern(dpy, "_NET_WM_WINDOW_TYPE");
            let type_normal = intern(dpy, "_NET_WM_WINDOW_TYPE_NORMAL");
            xlib::XChangeProperty(
                dpy,
                win,
                wm_type,
                xlib::XA_ATOM,
                32,
                xlib::PropModeReplace,
                &type_normal as *const xlib::Atom as *const c_uchar,
                1,
            );

            let zero_time: c_ulong = 0;
            let user_time = intern(dpy, "_NET_WM_USER_TIME");
            xlib::XChangeProperty(
                dpy,
                win,
                user_time,
                xlib::XA_CARDINAL,
                32,
                xlib::PropModeReplace,
                &zero_time as *const c_ulong as *const c_uchar,
                1,
            );

            let name = CString::new("Chocobar").unwrap();
            xlib::XStoreName(dpy, win, name.as_ptr());
            let mut cls_hint = xlib::XClassHint {
                res_name: CString::new("chocobar").unwrap().into_raw(),
                res_class: CString::new("Chocobar").unwrap().into_raw(),
            };
            xlib::XSetClassHint(dpy, win, &mut cls_hint);
            drop(CString::from_raw(cls_hint.res_name));
            drop(CString::from_raw(cls_hint.res_class));

            let gc = xlib::XCreateGC(dpy, win, 0, ptr::null_mut());
            let cur_arrow = load_cursor(dpy, "left_ptr", scale);
            let cur_hand = load_cursor(dpy, "hand2", scale);
            if cur_arrow != 0 {
                xlib::XDefineCursor(dpy, win, cur_arrow);
            }

            Ok(Self {
                dpy,
                screen,
                root,
                visual,
                cmap,
                win,
                gc,
                scale,
                x: 0,
                y: 0,
                w,
                h,
                hidden: false,
                region: 0,
                cur_arrow,
                cur_hand,
                cur_is_hand: false,
                pixels: vec![BgraPremul::default(); (w * h) as usize],
                tip_win: 0,
                tip_gc: ptr::null_mut(),
                tip_text: String::new(),
                tip_pixels: Vec::new(),
            })
        }
    }

    pub fn screen_width(&self) -> i32 {
        unsafe { xlib::XDisplayWidth(self.dpy, self.screen) }
    }

    pub fn xfd(&self) -> c_int {
        unsafe { xlib::XConnectionNumber(self.dpy) }
    }

    pub fn set_size_hints(&self) {
        unsafe {
            let mut sh: xlib::XSizeHints = mem::zeroed();
            sh.flags = xlib::USPosition | xlib::PPosition | xlib::USSize | xlib::PSize;
            sh.x = self.x;
            sh.y = self.y;
            sh.width = self.w;
            sh.height = self.h;
            xlib::XSetWMNormalHints(self.dpy, self.win, &mut sh);
        }
    }

    pub fn apply_shape(&mut self, radius_css: f64) {
        let mut r = radius_css * self.scale;
        if r < 0.0 {
            r = 0.0;
        }
        if r > self.h as f64 / 2.0 {
            r = self.h as f64 / 2.0;
        }
        let rects = rounded_rect_scanlines(self.w, self.h, r, 80);
        unsafe {
            if self.region != 0 {
                xfixes::XFixesDestroyRegion(self.dpy, self.region);
            }
            self.region = xfixes::XFixesCreateRegion(
                self.dpy,
                rects.as_ptr() as *mut xlib::XRectangle,
                rects.len() as c_int,
            );
            // ShapeInput (2): keeps transparent corners click-through while letting
            // Slint's anti-aliased ARGB alpha round the visual corners without clipping.
            xfixes::XFixesSetWindowShapeRegion(self.dpy, self.win, 2, 0, 0, self.region);
            xlib::XFlush(self.dpy);
        }
    }

    pub fn sync_size(&mut self, w: i32, h: i32, radius_css: f64) {
        let w = w.max(1);
        let h = h.max(1);
        if w == self.w && h == self.h {
            return;
        }
        self.w = w;
        self.h = h;
        self.pixels.resize((w * h) as usize, BgraPremul::default());
        self.apply_shape(radius_css);
    }

    pub fn resize(&mut self, w: i32, h: i32, radius_css: f64) {
        let w = w.max(80);
        let h = h.max(8);
        if w == self.w && h == self.h {
            return;
        }
        self.w = w;
        self.h = h;
        self.pixels.resize((w * h) as usize, BgraPremul::default());
        unsafe {
            xlib::XResizeWindow(self.dpy, self.win, w as c_uint, h as c_uint);
        }
        self.apply_shape(radius_css);
        self.set_size_hints();
    }

    pub fn move_to(&mut self, x: i32, y: i32) {
        if x == self.x && y == self.y {
            return;
        }
        self.x = x;
        self.y = y;
        self.set_size_hints();
        unsafe {
            xlib::XMoveWindow(self.dpy, self.win, x, y);
        }
    }

    pub fn map_and_after_map(&mut self) {
        self.hidden = false;
        self.set_size_hints();
        unsafe {
            xlib::XMapWindow(self.dpy, self.win);
            xlib::XFlush(self.dpy);
            // Wait (bounded) for WM management, then rewrite _NET_WM_STATE and
            // request all-desktops via ClientMessage (matches linux/src/main.c).
            let mut ev: MaybeUninit<xlib::XEvent> = MaybeUninit::uninit();
            for _ in 0..200 {
                if xlib::XCheckTypedWindowEvent(
                    self.dpy,
                    self.win,
                    xlib::MapNotify,
                    ev.as_mut_ptr(),
                ) != 0
                {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            set_bar_state_atoms(self.dpy, self.win);
            let mut cm: xlib::XEvent = mem::zeroed();
            cm.client_message.type_ = xlib::ClientMessage;
            cm.client_message.window = self.win;
            cm.client_message.message_type = intern(self.dpy, "_NET_WM_DESKTOP");
            cm.client_message.format = 32;
            cm.client_message.data.set_long(0, 0xFFFF_FFFFu32 as c_long);
            cm.client_message.data.set_long(1, 1);
            xlib::XSendEvent(
                self.dpy,
                self.root,
                xlib::False,
                xlib::SubstructureNotifyMask | xlib::SubstructureRedirectMask,
                &mut cm,
            );
            xlib::XFlush(self.dpy);
        }
    }

    pub fn unmap(&mut self) {
        if self.hidden {
            return;
        }
        self.hidden = true;
        unsafe {
            xlib::XUnmapWindow(self.dpy, self.win);
            xlib::XFlush(self.dpy);
        }
    }

    pub fn set_cursor_hand(&mut self, hand: bool) {
        if hand == self.cur_is_hand || self.cur_arrow == 0 {
            return;
        }
        let want = if hand && self.cur_hand != 0 {
            self.cur_hand
        } else {
            self.cur_arrow
        };
        unsafe {
            xlib::XDefineCursor(self.dpy, self.win, want);
        }
        self.cur_is_hand = hand;
    }

    pub fn show_tooltip(
        &mut self,
        text: &str,
        cx: i32,
        cy: i32,
        tip_win: &crate::TooltipWindow,
        sw: &MinimalSoftwareWindow,
    ) {
        if text.is_empty() {
            self.hide_tooltip();
            return;
        }
        if self.tip_win == 0 {
            unsafe {
                let mut swa: xlib::XSetWindowAttributes = mem::zeroed();
                swa.override_redirect = xlib::True;
                swa.background_pixel = 0;
                swa.border_pixel = 0;
                swa.colormap = self.cmap;
                swa.event_mask = 0;
                let tw = xlib::XCreateWindow(
                    self.dpy,
                    self.root,
                    0,
                    0,
                    16,
                    16,
                    0,
                    32,
                    xlib::InputOutput as c_uint,
                    self.visual,
                    xlib::CWOverrideRedirect
                        | xlib::CWBackPixel
                        | xlib::CWBorderPixel
                        | xlib::CWColormap
                        | xlib::CWEventMask,
                    &mut swa,
                );
                if tw == 0 {
                    return;
                }
                // Empty ShapeInput region keeps tooltip completely click-through.
                let empty = xfixes::XFixesCreateRegion(self.dpy, ptr::null_mut(), 0);
                if empty != 0 {
                    xfixes::XFixesSetWindowShapeRegion(self.dpy, tw, 2, 0, 0, empty);
                    xfixes::XFixesDestroyRegion(self.dpy, empty);
                }
                let mut cls_hint = xlib::XClassHint {
                    res_name: CString::new("chocobar-tip").unwrap().into_raw(),
                    res_class: CString::new("ChocobarTip").unwrap().into_raw(),
                };
                xlib::XSetClassHint(self.dpy, tw, &mut cls_hint);
                drop(CString::from_raw(cls_hint.res_name));
                drop(CString::from_raw(cls_hint.res_class));
                self.tip_win = tw;
                self.tip_gc = xlib::XCreateGC(self.dpy, tw, 0, ptr::null_mut());
            }
        }
        tip_win.set_text(slint::SharedString::from(text));
        sw.dispatch_event(WindowEvent::ScaleFactorChanged {
            scale_factor: self.scale as f32,
        });
        let w = ((tip_win.get_content_width().max(24.0) as f64) * self.scale + 0.5) as i32;
        let h = ((tip_win.get_content_height().max(18.0) as f64) * self.scale + 0.5) as i32;
        let scr_w = self.screen_width();
        let scr_h = unsafe { xlib::XDisplayHeight(self.dpy, self.screen) };
        let mut x = cx + (6.0 * self.scale) as i32;
        let mut y = cy + (16.0 * self.scale) as i32;
        if x + w > scr_w {
            x = cx - w - (6.0 * self.scale) as i32;
        }
        if y + h > scr_h {
            y = cy - h - (14.0 * self.scale) as i32;
        }
        x = x.max(0);
        y = y.max(0);
        let needed = (w * h) as usize;
        if self.tip_pixels.len() != needed {
            self.tip_pixels.resize(needed, BgraPremul::default());
        }
        self.tip_pixels.fill(BgraPremul::default());
        sw.set_size(PhysicalSize::new(w as u32, h as u32));
        sw.request_redraw();
        sw.draw_if_needed(|renderer| {
            renderer.render(&mut self.tip_pixels, w as usize);
        });
        unsafe {
            xlib::XMoveResizeWindow(self.dpy, self.tip_win, x, y, w as c_uint, h as c_uint);
            // Map before XPutImage so 32-bit ARGB contents survive on Xvfb.
            xlib::XMapRaised(self.dpy, self.tip_win);
        }
        put_bgra_image(
            self.dpy,
            self.tip_win,
            self.tip_gc,
            self.visual,
            w,
            h,
            &mut self.tip_pixels,
        );
        unsafe {
            xlib::XRaiseWindow(self.dpy, self.tip_win);
            xlib::XFlush(self.dpy);
        }
        self.tip_text = text.to_string();
    }

    pub fn hide_tooltip(&mut self) {
        if self.tip_win == 0 || self.tip_text.is_empty() {
            return;
        }
        self.tip_text.clear();
        unsafe {
            xlib::XUnmapWindow(self.dpy, self.tip_win);
            xlib::XFlush(self.dpy);
        }
    }

    pub fn sync_tray(&mut self, _show: bool, _tip: &str) {}

    pub fn present_slint(&mut self, sw: &MinimalSoftwareWindow) {
        sw.dispatch_event(WindowEvent::ScaleFactorChanged {
            scale_factor: self.scale as f32,
        });
        let size = PhysicalSize::new(self.w as u32, self.h as u32);
        sw.set_size(size);
        let needed = (self.w as usize) * (self.h as usize);
        if self.pixels.len() != needed {
            self.pixels.resize(needed, BgraPremul::default());
        }
        self.pixels.fill(BgraPremul::default());
        sw.request_redraw();
        let w_usize = self.w as usize;
        sw.draw_if_needed(|renderer| {
            renderer.render(&mut self.pixels, w_usize);
        });
        put_bgra_image(
            self.dpy,
            self.win,
            self.gc,
            self.visual,
            self.w,
            self.h,
            &mut self.pixels,
        );
    }

    pub fn screen_height(&self) -> i32 {
        unsafe { xlib::XDisplayHeight(self.dpy, self.screen) }
    }

    pub fn open_board(&self, title: &str, res_name: &str, w_css: i32, h_css: i32) -> BoardHandle {
        let w = (w_css as f64 * self.scale + 0.5).max(320.0) as i32;
        let h = (h_css as f64 * self.scale + 0.5).max(200.0) as i32;
        let x = ((self.screen_width() - w) / 2).max(0);
        let y = ((self.screen_height() - h) / 2).max(0);

        unsafe {
            let mut swa: xlib::XSetWindowAttributes = mem::zeroed();
            swa.background_pixel = 0;
            swa.border_pixel = 0;
            swa.colormap = self.cmap;
            swa.event_mask = xlib::ExposureMask
                | xlib::ButtonPressMask
                | xlib::ButtonReleaseMask
                | xlib::PointerMotionMask
                | xlib::ButtonMotionMask
                | xlib::LeaveWindowMask
                | xlib::KeyPressMask
                | xlib::StructureNotifyMask;

            let win = xlib::XCreateWindow(
                self.dpy,
                self.root,
                x,
                y,
                w as c_uint,
                h as c_uint,
                0,
                32,
                xlib::InputOutput as c_uint,
                self.visual,
                xlib::CWBackPixel | xlib::CWBorderPixel | xlib::CWColormap | xlib::CWEventMask,
                &mut swa,
            );

            // Managed popup (NOT BELOW, NOT override-redirect): coverable, draggable, keyboard focusable.
            let wm_state = intern(self.dpy, "_NET_WM_STATE");
            let states = [
                intern(self.dpy, "_NET_WM_STATE_SKIP_TASKBAR"),
                intern(self.dpy, "_NET_WM_STATE_SKIP_PAGER"),
                intern(self.dpy, "_NET_WM_STATE_STICKY"),
            ];
            xlib::XChangeProperty(
                self.dpy,
                win,
                wm_state,
                xlib::XA_ATOM,
                32,
                xlib::PropModeReplace,
                states.as_ptr() as *const c_uchar,
                states.len() as c_int,
            );

            let mh = MotifHints {
                flags: 2,
                functions: 0,
                decorations: 0,
                input_mode: 0,
                status: 0,
            };
            let motif_atom = intern(self.dpy, "_MOTIF_WM_HINTS");
            xlib::XChangeProperty(
                self.dpy,
                win,
                motif_atom,
                motif_atom,
                32,
                xlib::PropModeReplace,
                &mh as *const MotifHints as *const c_uchar,
                5,
            );

            let wm_type = intern(self.dpy, "_NET_WM_WINDOW_TYPE");
            let type_normal = intern(self.dpy, "_NET_WM_WINDOW_TYPE_NORMAL");
            xlib::XChangeProperty(
                self.dpy,
                win,
                wm_type,
                xlib::XA_ATOM,
                32,
                xlib::PropModeReplace,
                &type_normal as *const xlib::Atom as *const c_uchar,
                1,
            );

            // Register WM_DELETE_WINDOW so closing a board never falls back to XKillClient.
            let mut wm_delete = intern(self.dpy, "WM_DELETE_WINDOW");
            xlib::XSetWMProtocols(self.dpy, win, &mut wm_delete, 1);

            let cname = CString::new(title).unwrap();
            xlib::XStoreName(self.dpy, win, cname.as_ptr());
            let mut cls_hint = xlib::XClassHint {
                res_name: CString::new(res_name).unwrap().into_raw(),
                res_class: CString::new("Chocobar").unwrap().into_raw(),
            };
            xlib::XSetClassHint(self.dpy, win, &mut cls_hint);
            drop(CString::from_raw(cls_hint.res_name));
            drop(CString::from_raw(cls_hint.res_class));

            let mut sh: xlib::XSizeHints = mem::zeroed();
            sh.flags = xlib::USPosition | xlib::PPosition | xlib::USSize | xlib::PSize;
            sh.x = x;
            sh.y = y;
            sh.width = w;
            sh.height = h;
            xlib::XSetWMNormalHints(self.dpy, win, &mut sh);

            if self.cur_arrow != 0 {
                xlib::XDefineCursor(self.dpy, win, self.cur_arrow);
            }
            let gc = xlib::XCreateGC(self.dpy, win, 0, ptr::null_mut());

            BoardHandle {
                win,
                gc,
                region: 0,
                x,
                y,
                w,
                h,
                dragging: false,
                drag_dx: 0,
                drag_dy: 0,
                wm_delete,
                pixels: vec![BgraPremul::default(); (w * h) as usize],
            }
        }
    }

    pub fn board_apply_shape(&self, b: &mut BoardHandle, radius_css: f64) {
        let mut r = radius_css * self.scale;
        r = r.clamp(0.0, b.h as f64 / 2.0);
        let rects = rounded_rect_scanlines(b.w, b.h, r, 80);
        unsafe {
            if b.region != 0 {
                xfixes::XFixesDestroyRegion(self.dpy, b.region);
            }
            b.region = xfixes::XFixesCreateRegion(
                self.dpy,
                rects.as_ptr() as *mut xlib::XRectangle,
                rects.len() as c_int,
            );
            // ShapeInput (2): unclipped smooth anti-aliased corners + click-through.
            xfixes::XFixesSetWindowShapeRegion(self.dpy, b.win, 2, 0, 0, b.region);
        }
    }

    pub fn board_fit_and_center(
        &self,
        b: &mut BoardHandle,
        h_css: f64,
        radius_css: f64,
        recenter: bool,
    ) {
        let max_h = (self.screen_height() - 40).max(200);
        let new_h = ((h_css * self.scale + 0.5) as i32).clamp(180, max_h);
        let resized = new_h != b.h;
        if resized {
            b.h = new_h;
            b.pixels.resize((b.w * b.h) as usize, BgraPremul::default());
        }
        if recenter {
            b.x = ((self.screen_width() - b.w) / 2).max(0);
            b.y = ((self.screen_height() - b.h) / 2).max(0);
        }
        if resized || recenter {
            unsafe {
                let mut sh: xlib::XSizeHints = mem::zeroed();
                sh.flags = xlib::USSize | xlib::PSize;
                sh.width = b.w;
                sh.height = b.h;
                if recenter {
                    sh.flags |= xlib::USPosition | xlib::PPosition;
                    sh.x = b.x;
                    sh.y = b.y;
                }
                xlib::XSetWMNormalHints(self.dpy, b.win, &mut sh);
                if resized {
                    xlib::XResizeWindow(self.dpy, b.win, b.w as c_uint, b.h as c_uint);
                }
                if recenter {
                    xlib::XMoveWindow(self.dpy, b.win, b.x, b.y);
                }
                xlib::XFlush(self.dpy);
            }
        }
        self.board_apply_shape(b, radius_css);
    }

    pub fn board_sync_size(&self, b: &mut BoardHandle, w: i32, h: i32, radius_css: f64) {
        let w = w.max(1);
        let h = h.max(1);
        if w == b.w && h == b.h {
            return;
        }
        b.w = w;
        b.h = h;
        b.pixels.resize((w * h) as usize, BgraPremul::default());
        self.board_apply_shape(b, radius_css);
    }

    pub fn board_map(&self, b: &BoardHandle) {
        unsafe {
            xlib::XMapRaised(self.dpy, b.win);
            xlib::XFlush(self.dpy);
            let mut cm: xlib::XEvent = mem::zeroed();
            cm.client_message.type_ = xlib::ClientMessage;
            cm.client_message.window = b.win;
            cm.client_message.message_type = intern(self.dpy, "_NET_WM_DESKTOP");
            cm.client_message.format = 32;
            cm.client_message.data.set_long(0, 0xFFFF_FFFFu32 as c_long);
            cm.client_message.data.set_long(1, 1);
            xlib::XSendEvent(
                self.dpy,
                self.root,
                xlib::False,
                xlib::SubstructureNotifyMask | xlib::SubstructureRedirectMask,
                &mut cm,
            );
            xlib::XSetInputFocus(self.dpy, b.win, xlib::RevertToParent, xlib::CurrentTime);
            xlib::XFlush(self.dpy);
        }
    }

    fn wm_supports_moveresize(&self) -> bool {
        unsafe {
            let net_supported = intern(self.dpy, "_NET_SUPPORTED");
            let moveresize = intern(self.dpy, "_NET_WM_MOVERESIZE");
            let mut actual_type: xlib::Atom = 0;
            let mut actual_fmt: c_int = 0;
            let mut nitems: c_ulong = 0;
            let mut bytes_after: c_ulong = 0;
            let mut prop: *mut c_uchar = ptr::null_mut();
            let rc = xlib::XGetWindowProperty(
                self.dpy,
                self.root,
                net_supported,
                0,
                1024,
                xlib::False,
                xlib::XA_ATOM,
                &mut actual_type,
                &mut actual_fmt,
                &mut nitems,
                &mut bytes_after,
                &mut prop,
            );
            if rc != 0 || prop.is_null() {
                return false;
            }
            let atoms = std::slice::from_raw_parts(prop as *const xlib::Atom, nitems as usize);
            let ok = atoms.contains(&moveresize);
            xlib::XFree(prop as *mut c_void);
            ok
        }
    }

    fn window_root_origin(
        &self,
        win: xlib::Window,
        fallback_x: i32,
        fallback_y: i32,
    ) -> (i32, i32) {
        let mut rx: c_int = fallback_x;
        let mut ry: c_int = fallback_y;
        let mut child: xlib::Window = 0;
        let ok = unsafe {
            xlib::XTranslateCoordinates(
                self.dpy, win, self.root, 0, 0, &mut rx, &mut ry, &mut child,
            )
        };
        if ok != 0 {
            (rx, ry)
        } else {
            (fallback_x, fallback_y)
        }
    }

    pub fn board_begin_drag(&self, b: &mut BoardHandle, x_root: i32, y_root: i32) {
        if self.wm_supports_moveresize() {
            // Hand the drag to the window manager (KWin, Mutter, XWayland, etc.)
            // so dashboards can cross screen edges like normal windows without
            // client-side XMoveWindow clamping or border-coordinate desync.
            b.dragging = false;
            unsafe {
                xlib::XUngrabPointer(self.dpy, xlib::CurrentTime);
                let mut cm: xlib::XEvent = mem::zeroed();
                cm.client_message.type_ = xlib::ClientMessage;
                cm.client_message.window = b.win;
                cm.client_message.message_type = intern(self.dpy, "_NET_WM_MOVERESIZE");
                cm.client_message.format = 32;
                cm.client_message.data.set_long(0, x_root as c_long);
                cm.client_message.data.set_long(1, y_root as c_long);
                cm.client_message.data.set_long(2, 8); // _NET_WM_MOVERESIZE_MOVE
                cm.client_message.data.set_long(3, 1); // Button1
                cm.client_message.data.set_long(4, 1); // source: normal application
                xlib::XSendEvent(
                    self.dpy,
                    self.root,
                    xlib::False,
                    xlib::SubstructureRedirectMask | xlib::SubstructureNotifyMask,
                    &mut cm,
                );
                xlib::XFlush(self.dpy);
            }
            return;
        }
        // Fallback for WM-less displays (e.g. bare Xvfb): sync real origin first.
        let (rx, ry) = self.window_root_origin(b.win, b.x, b.y);
        b.x = rx;
        b.y = ry;
        b.dragging = true;
        b.drag_dx = x_root - b.x;
        b.drag_dy = y_root - b.y;
        unsafe {
            xlib::XGrabPointer(
                self.dpy,
                b.win,
                xlib::True,
                (xlib::ButtonReleaseMask | xlib::PointerMotionMask | xlib::ButtonMotionMask)
                    as c_uint,
                xlib::GrabModeAsync,
                xlib::GrabModeAsync,
                0,
                self.cur_arrow,
                xlib::CurrentTime,
            );
        }
    }

    pub fn board_drag_move(&self, b: &mut BoardHandle, x_root: i32, y_root: i32) {
        if !b.dragging {
            return;
        }
        b.x = x_root - b.drag_dx;
        b.y = y_root - b.drag_dy;
        unsafe {
            xlib::XMoveWindow(self.dpy, b.win, b.x, b.y);
            xlib::XFlush(self.dpy);
        }
    }

    pub fn board_end_drag(&self, b: &mut BoardHandle) {
        if !b.dragging {
            return;
        }
        b.dragging = false;
        unsafe {
            xlib::XUngrabPointer(self.dpy, xlib::CurrentTime);
            xlib::XFlush(self.dpy);
        }
    }

    pub fn board_present_slint(&self, b: &mut BoardHandle, sw: &MinimalSoftwareWindow) {
        sw.dispatch_event(WindowEvent::ScaleFactorChanged {
            scale_factor: self.scale as f32,
        });
        sw.set_size(PhysicalSize::new(b.w as u32, b.h as u32));
        let needed = (b.w as usize) * (b.h as usize);
        if b.pixels.len() != needed {
            b.pixels.resize(needed, BgraPremul::default());
        }
        b.pixels.fill(BgraPremul::default());
        sw.request_redraw();
        let w_usize = b.w as usize;
        sw.draw_if_needed(|renderer| {
            renderer.render(&mut b.pixels, w_usize);
        });
        put_bgra_image(self.dpy, b.win, b.gc, self.visual, b.w, b.h, &mut b.pixels);
    }

    pub fn close_board(&self, b: BoardHandle) {
        if b.dragging {
            unsafe {
                xlib::XUngrabPointer(self.dpy, xlib::CurrentTime);
            }
        }
        unsafe {
            if b.region != 0 {
                xfixes::XFixesDestroyRegion(self.dpy, b.region);
            }
            if !b.gc.is_null() {
                xlib::XFreeGC(self.dpy, b.gc);
            }
            xlib::XDestroyWindow(self.dpy, b.win);
            xlib::XFlush(self.dpy);
        }
    }

    pub fn wait_or_drain_routed(
        &self,
        timeout_ms: i32,
        board_win: Option<(xlib::Window, xlib::Atom)>,
        out: &mut Vec<RoutedEvent>,
    ) {
        out.clear();
        unsafe {
            let pending = xlib::XPending(self.dpy);
            if pending == 0 && timeout_ms > 0 {
                let mut pfd = libc::pollfd {
                    fd: self.xfd(),
                    events: libc::POLLIN,
                    revents: 0,
                };
                libc::poll(&mut pfd, 1, timeout_ms);
            }
            while xlib::XPending(self.dpy) > 0 {
                let mut ev: MaybeUninit<xlib::XEvent> = MaybeUninit::uninit();
                xlib::XNextEvent(self.dpy, ev.as_mut_ptr());
                let ev = ev.assume_init();
                let ev_win = ev.any.window;
                if let Some((bw, wm_del)) = board_win
                    && ev_win == bw
                {
                    match ev.get_type() {
                        xlib::Expose => {
                            if ev.expose.count == 0 {
                                out.push(RoutedEvent::Board(BoardEvent::Expose));
                            }
                        }
                        xlib::ClientMessage => {
                            if ev.client_message.data.get_long(0) as xlib::Atom == wm_del {
                                out.push(RoutedEvent::Board(BoardEvent::CloseRequested));
                            }
                        }
                        xlib::ButtonPress => {
                            out.push(RoutedEvent::Board(BoardEvent::ButtonPress {
                                button: ev.button.button,
                                x: ev.button.x,
                                y: ev.button.y,
                                x_root: ev.button.x_root,
                                y_root: ev.button.y_root,
                            }))
                        }
                        xlib::ButtonRelease => {
                            out.push(RoutedEvent::Board(BoardEvent::ButtonRelease {
                                button: ev.button.button,
                                x: ev.button.x,
                                y: ev.button.y,
                            }))
                        }
                        xlib::MotionNotify => out.push(RoutedEvent::Board(BoardEvent::Motion {
                            x: ev.motion.x,
                            y: ev.motion.y,
                            x_root: ev.motion.x_root,
                            y_root: ev.motion.y_root,
                        })),
                        xlib::LeaveNotify => out.push(RoutedEvent::Board(BoardEvent::Leave)),
                        xlib::KeyPress => {
                            let mut ke = ev.key;
                            let ks = xlib::XLookupKeysym(&mut ke, 0) as u32;
                            out.push(RoutedEvent::Board(BoardEvent::KeyPress { keysym: ks }));
                        }
                        xlib::ConfigureNotify => {
                            let (rx, ry) = if ev.configure.send_event != 0 {
                                (ev.configure.x, ev.configure.y)
                            } else {
                                self.window_root_origin(bw, ev.configure.x, ev.configure.y)
                            };
                            out.push(RoutedEvent::Board(BoardEvent::Moved { x: rx, y: ry }));
                            out.push(RoutedEvent::Board(BoardEvent::Configure {
                                w: ev.configure.width,
                                h: ev.configure.height,
                            }))
                        }
                        _ => {}
                    }
                    continue;
                }
                if ev_win != self.win {
                    continue;
                }
                match ev.get_type() {
                    xlib::Expose => {
                        if ev.expose.count == 0 {
                            out.push(RoutedEvent::Bar(BarEvent::Expose));
                        }
                    }
                    xlib::ButtonPress => out.push(RoutedEvent::Bar(BarEvent::ButtonPress {
                        button: ev.button.button,
                        x: ev.button.x,
                        y: ev.button.y,
                    })),
                    xlib::ButtonRelease => out.push(RoutedEvent::Bar(BarEvent::ButtonRelease {
                        button: ev.button.button,
                        x_root: ev.button.x_root,
                        y_root: ev.button.y_root,
                    })),
                    xlib::MotionNotify => out.push(RoutedEvent::Bar(BarEvent::Motion {
                        x: ev.motion.x,
                        y: ev.motion.y,
                        x_root: ev.motion.x_root,
                        y_root: ev.motion.y_root,
                    })),
                    xlib::LeaveNotify => out.push(RoutedEvent::Bar(BarEvent::Leave)),
                    xlib::ConfigureNotify => out.push(RoutedEvent::Bar(BarEvent::Configure {
                        w: ev.configure.width,
                        h: ev.configure.height,
                    })),
                    _ => {}
                }
            }
        }
    }

    /// Run the override-redirect right-click menu modally with pointer grab.
    /// Mirrors `linux/src/menu.c` traps:
    /// - opened on ButtonRelease by caller
    /// - bounds-checked hit testing (`inside`) because grab redirects screen clicks
    /// - left-button-only row selection (wheel notches must not activate rows)
    /// - returns `MENU_DISMISSED_BY_PRESS` on an outside press so caller swallows its release
    pub fn run_popup_menu(
        &self,
        at_x: i32,
        at_y: i32,
        menu_w_css: f64,
        radius_css: f64,
        menu_win: &crate::MenuWindow,
        sw: &MinimalSoftwareWindow,
    ) -> i32 {
        let mut h_css = 8.0; // top + bottom padding (4 + 4)
        for item in MENU_ITEMS {
            h_css += if item.separator { 5.0 } else { 21.0 };
        }
        let w = (menu_w_css * self.scale).round() as i32;
        let h = (h_css * self.scale).round() as i32;
        let scr_w = self.screen_width();
        let scr_h = unsafe { xlib::XDisplayHeight(self.dpy, self.screen) };
        let mx = at_x.clamp(0, (scr_w - w).max(0));
        let my = at_y.clamp(0, (scr_h - h).max(0));

        let mwin = unsafe {
            let mut swa: xlib::XSetWindowAttributes = mem::zeroed();
            swa.background_pixel = 0;
            swa.border_pixel = 0;
            swa.colormap = self.cmap;
            swa.override_redirect = xlib::True;
            swa.event_mask = xlib::ExposureMask
                | xlib::ButtonPressMask
                | xlib::ButtonReleaseMask
                | xlib::PointerMotionMask
                | xlib::KeyPressMask;

            xlib::XCreateWindow(
                self.dpy,
                self.root,
                mx,
                my,
                w as c_uint,
                h as c_uint,
                0,
                32,
                xlib::InputOutput as c_uint,
                self.visual,
                xlib::CWBackPixel
                    | xlib::CWBorderPixel
                    | xlib::CWColormap
                    | xlib::CWOverrideRedirect
                    | xlib::CWEventMask,
                &mut swa,
            )
        };

        let mut r = radius_css * self.scale;
        r = r.clamp(0.0, h as f64 / 2.0);
        let rects = rounded_rect_scanlines(w, h, r, 40);
        let region = unsafe {
            let rg = xfixes::XFixesCreateRegion(
                self.dpy,
                rects.as_ptr() as *mut xlib::XRectangle,
                rects.len() as c_int,
            );
            // ShapeInput (2): keeps rounded-corner alpha unclipped and click-through.
            xfixes::XFixesSetWindowShapeRegion(self.dpy, mwin, 2, 0, 0, rg);
            // Enable KWin rounded acrylic blur behind the popup menu (the bar itself stays
            // unblurred per repo AGENTS.md, while the floating menu sits over busy text).
            let mut blur_rects: Vec<c_ulong> = Vec::with_capacity(rects.len() * 4);
            for rr in &rects {
                blur_rects.push(rr.x as c_ulong);
                blur_rects.push(rr.y as c_ulong);
                blur_rects.push(rr.width as c_ulong);
                blur_rects.push(rr.height as c_ulong);
            }
            let blur_atom = intern(self.dpy, "_KDE_NET_WM_BLUR_BEHIND_REGION");
            xlib::XChangeProperty(
                self.dpy,
                mwin,
                blur_atom,
                xlib::XA_CARDINAL,
                32,
                xlib::PropModeReplace,
                blur_rects.as_ptr() as *const c_uchar,
                blur_rects.len() as c_int,
            );
            let mut cls_hint = xlib::XClassHint {
                res_name: CString::new("chocobar-menu").unwrap().into_raw(),
                res_class: CString::new("ChocobarMenu").unwrap().into_raw(),
            };
            xlib::XSetClassHint(self.dpy, mwin, &mut cls_hint);
            drop(CString::from_raw(cls_hint.res_name));
            drop(CString::from_raw(cls_hint.res_class));
            if self.cur_arrow != 0 {
                xlib::XDefineCursor(self.dpy, mwin, self.cur_arrow);
            }
            xlib::XMapRaised(self.dpy, mwin);
            xlib::XGrabPointer(
                self.dpy,
                mwin,
                xlib::True,
                (xlib::ButtonPressMask | xlib::ButtonReleaseMask | xlib::PointerMotionMask)
                    as c_uint,
                xlib::GrabModeAsync,
                xlib::GrabModeAsync,
                0,
                self.cur_arrow,
                xlib::CurrentTime,
            );
            xlib::XGrabKeyboard(
                self.dpy,
                mwin,
                xlib::True,
                xlib::GrabModeAsync,
                xlib::GrabModeAsync,
                xlib::CurrentTime,
            );
            rg
        };

        let gc = unsafe { xlib::XCreateGC(self.dpy, mwin, 0, ptr::null_mut()) };
        let mut buf = vec![BgraPremul::default(); (w * h) as usize];
        sw.dispatch_event(WindowEvent::ScaleFactorChanged {
            scale_factor: self.scale as f32,
        });
        sw.set_size(PhysicalSize::new(w as u32, h as u32));

        let hit_test = |px: i32, py: i32| -> i32 {
            if px < 0 || px >= w || py < 0 || py >= h {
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
                renderer.render(buf, w as usize);
            });
            put_bgra_image(self.dpy, mwin, gc, self.visual, w, h, buf);
        };

        let mut hover: i32 = -1;
        let mut result: i32 = MENU_NONE;
        paint(hover, &mut buf);

        let mut running = true;
        while running && !crate::QUIT.load(std::sync::atomic::Ordering::Relaxed) {
            let pending = unsafe { xlib::XPending(self.dpy) };
            if pending == 0 {
                let mut pfd = libc::pollfd {
                    fd: self.xfd(),
                    events: libc::POLLIN,
                    revents: 0,
                };
                let r = unsafe { libc::poll(&mut pfd, 1, 200) };
                if r <= 0 {
                    continue;
                }
            }
            let mut ev: MaybeUninit<xlib::XEvent> = MaybeUninit::uninit();
            unsafe {
                xlib::XNextEvent(self.dpy, ev.as_mut_ptr());
            }
            let ev = unsafe { ev.assume_init() };
            match ev.get_type() {
                xlib::Expose => {
                    if unsafe { ev.expose.count } == 0 {
                        paint(hover, &mut buf);
                    }
                }
                xlib::MotionNotify => {
                    let (px, py) = unsafe { (ev.motion.x, ev.motion.y) };
                    let hnew = hit_test(px, py);
                    if hnew != hover {
                        hover = hnew;
                        paint(hover, &mut buf);
                    }
                }
                xlib::ButtonPress => {
                    let (px, py, btn) = unsafe { (ev.button.x, ev.button.y, ev.button.button) };
                    if px < 0 || px >= w || py < 0 || py >= h {
                        result = MENU_DISMISSED_BY_PRESS;
                        running = false;
                    } else if btn == 1 {
                        hover = hit_test(px, py);
                        paint(hover, &mut buf);
                    }
                }
                xlib::ButtonRelease => {
                    let (px, py, btn) = unsafe { (ev.button.x, ev.button.y, ev.button.button) };
                    if btn != 1 {
                        continue;
                    }
                    let idx = hit_test(px, py);
                    if idx >= 0 {
                        result = MENU_ITEMS[idx as usize].id;
                        running = false;
                    } else if px < 0 || px >= w || py < 0 || py >= h {
                        result = MENU_NONE;
                        running = false;
                    }
                }
                xlib::KeyPress => {
                    let ks = unsafe {
                        let mut ke = ev.key;
                        xlib::XLookupKeysym(&mut ke, 0) as u32
                    };
                    match ks {
                        0xff1b => {
                            // XK_Escape
                            result = MENU_NONE;
                            running = false;
                        }
                        0xff0d => {
                            // XK_Return
                            if hover >= 0 && (hover as usize) < MENU_ITEMS.len() {
                                let item = &MENU_ITEMS[hover as usize];
                                if !item.separator {
                                    result = item.id;
                                }
                            }
                            running = false;
                        }
                        0xff54 => {
                            // XK_Down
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
                            // XK_Up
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
                    }
                }
                _ => {}
            }
        }

        unsafe {
            xlib::XUngrabPointer(self.dpy, xlib::CurrentTime);
            xlib::XUngrabKeyboard(self.dpy, xlib::CurrentTime);
            xlib::XFreeGC(self.dpy, gc);
            xfixes::XFixesDestroyRegion(self.dpy, region);
            xlib::XDestroyWindow(self.dpy, mwin);
            xlib::XFlush(self.dpy);
        }
        result
    }
}

impl Drop for X11Host {
    fn drop(&mut self) {
        unsafe {
            if self.tip_win != 0 {
                if !self.tip_gc.is_null() {
                    xlib::XFreeGC(self.dpy, self.tip_gc);
                }
                xlib::XDestroyWindow(self.dpy, self.tip_win);
            }
            if self.region != 0 {
                xfixes::XFixesDestroyRegion(self.dpy, self.region);
            }
            if !self.gc.is_null() {
                xlib::XFreeGC(self.dpy, self.gc);
            }
            xlib::XDestroyWindow(self.dpy, self.win);
            xlib::XCloseDisplay(self.dpy);
        }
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

unsafe fn intern(dpy: *mut xlib::Display, name: &str) -> xlib::Atom {
    let c = CString::new(name).unwrap();
    unsafe { xlib::XInternAtom(dpy, c.as_ptr(), xlib::False) }
}

unsafe fn set_bar_state_atoms(dpy: *mut xlib::Display, win: xlib::Window) {
    unsafe {
        let wm_state = intern(dpy, "_NET_WM_STATE");
        let states = [
            intern(dpy, "_NET_WM_STATE_BELOW"),
            intern(dpy, "_NET_WM_STATE_SKIP_TASKBAR"),
            intern(dpy, "_NET_WM_STATE_SKIP_PAGER"),
            intern(dpy, "_NET_WM_STATE_STICKY"),
        ];
        xlib::XChangeProperty(
            dpy,
            win,
            wm_state,
            xlib::XA_ATOM,
            32,
            xlib::PropModeReplace,
            states.as_ptr() as *const c_uchar,
            states.len() as c_int,
        );
    }
}

unsafe fn detect_scale(dpy: *mut xlib::Display, screen: c_int) -> f64 {
    let mut scale = 1.0f64;
    unsafe {
        let res = xlib::XResourceManagerString(dpy);
        if !res.is_null() {
            let s = std::ffi::CStr::from_ptr(res).to_string_lossy();
            if let Some(pos) = s.find("Xft.dpi:") {
                let tail = s[pos + 8..].trim_start();
                let num: String = tail
                    .chars()
                    .take_while(|c| c.is_ascii_digit() || *c == '.')
                    .collect();
                if let Ok(dpi) = num.parse::<f64>()
                    && dpi > 40.0
                    && dpi < 1000.0
                {
                    scale = dpi / 96.0;
                }
            }
        }
        if scale <= 1.01 {
            let wmm = xlib::XDisplayWidthMM(dpy, screen);
            let wpix = xlib::XDisplayWidth(dpy, screen);
            if wmm > 0 {
                let dpi = wpix as f64 * 25.4 / wmm as f64;
                if dpi > 40.0 && dpi < 1000.0 {
                    scale = dpi / 96.0;
                }
            }
        }
    }
    scale.clamp(1.0, 4.0)
}

unsafe fn load_cursor(dpy: *mut xlib::Display, name: &str, scale: f64) -> xlib::Cursor {
    let base = std::env::var("XCURSOR_SIZE")
        .ok()
        .and_then(|s| s.parse::<i32>().ok())
        .filter(|&v| v > 0 && v < 512)
        .unwrap_or(24);
    let want = (base as f64 * scale + 0.5) as c_int;
    let cname = CString::new(name).unwrap();
    unsafe {
        let img = xcursor::XcursorLibraryLoadImage(cname.as_ptr(), ptr::null(), want);
        if img.is_null() {
            return 0;
        }
        let cur = xcursor::XcursorImageLoadCursor(dpy, img);
        xcursor::XcursorImageDestroy(img);
        cur
    }
}

fn put_bgra_image(
    dpy: *mut xlib::Display,
    win: xlib::Window,
    gc: xlib::GC,
    visual: *mut xlib::Visual,
    w: i32,
    h: i32,
    pixels: &mut [BgraPremul],
) {
    unsafe {
        let img = xlib::XCreateImage(
            dpy,
            visual,
            32,
            xlib::ZPixmap,
            0,
            pixels.as_mut_ptr() as *mut c_char,
            w as c_uint,
            h as c_uint,
            32,
            (w * 4) as c_int,
        );
        if img.is_null() {
            return;
        }
        (*img).byte_order = xlib::LSBFirst;
        xlib::XPutImage(dpy, win, gc, img, 0, 0, 0, 0, w as c_uint, h as c_uint);
        // Prevent XDestroyImage from freeing Rust's Vec storage.
        (*img).data = ptr::null_mut();
        xlib::XDestroyImage(img);
        let _ = mem::size_of::<c_void>();
        xlib::XFlush(dpy);
    }
}
