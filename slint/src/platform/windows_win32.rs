//! Thin Win32 layered-window host for Slint's `MinimalSoftwareWindow`.
//!
//! Uses `WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` + `UpdateLayeredWindow`
//! with a 32-bpp top-down premultiplied BGRA DIB section so the exact same `.slint`
//! UI renders identically on Windows and Linux with zero GPU context overhead.

#![allow(non_snake_case, non_camel_case_types, dead_code)]

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ffi::{OsStr, c_int, c_long, c_uint, c_void};
use std::mem;
use std::os::windows::ffi::OsStrExt;
use std::ptr;
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::platform::software_renderer::{
    MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType, TargetPixel,
};
use slint::platform::{Platform, PlatformError, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{LogicalPosition, PhysicalSize};

use crate::format::{MENU_DISMISSED_BY_PRESS, MENU_ITEMS, MENU_NONE};

type HWND = *mut c_void;
type HINSTANCE = *mut c_void;
type HICON = *mut c_void;
type HCURSOR = *mut c_void;
type HBRUSH = *mut c_void;
type HMENU = *mut c_void;
type HDC = *mut c_void;
type HBITMAP = *mut c_void;
type HGDIOBJ = *mut c_void;
type ATOM = u16;
type BOOL = c_int;
type UINT = c_uint;
type DWORD = u32;
type WORD = u16;
type LONG = c_long;
type WPARAM = usize;
type LPARAM = isize;
type LRESULT = isize;
type WNDPROC = Option<unsafe extern "system" fn(HWND, UINT, WPARAM, LPARAM) -> LRESULT>;
type WNDENUMPROC = Option<unsafe extern "system" fn(HWND, LPARAM) -> BOOL>;

const CS_HREDRAW: UINT = 0x0002;
const CS_VREDRAW: UINT = 0x0001;
const WS_POPUP: DWORD = 0x8000_0000;
const WS_EX_TOPMOST: DWORD = 0x0000_0008;
const WS_EX_TRANSPARENT: DWORD = 0x0000_0020;
const WS_EX_TOOLWINDOW: DWORD = 0x0000_0080;
const WS_EX_LAYERED: DWORD = 0x0008_0000;
const WS_EX_NOACTIVATE: DWORD = 0x0800_0000;
const SW_HIDE: c_int = 0;
const SW_SHOWNOACTIVATE: c_int = 4;
const SW_SHOW: c_int = 5;
const SWP_NOACTIVATE: UINT = 0x0010;
const SWP_NOZORDER: UINT = 0x0004;
const SWP_NOSIZE: UINT = 0x0001;
const SWP_NOMOVE: UINT = 0x0002;
const ULW_ALPHA: DWORD = 0x0000_0002;
const AC_SRC_OVER: u8 = 0x00;
const AC_SRC_ALPHA: u8 = 0x01;
const BI_RGB: DWORD = 0;
const DIB_RGB_COLORS: UINT = 0;
const PM_REMOVE: UINT = 0x0001;
const QS_ALLINPUT: DWORD = 0x04FF;
const INFINITE: DWORD = 0xFFFF_FFFF;
const SPI_GETWORKAREA: UINT = 0x0030;
const SM_CXSCREEN: c_int = 0;
const SM_CYSCREEN: c_int = 1;
const LOGPIXELSY: c_int = 90;
const IDC_ARROW: *const u16 = 32512 as *const u16;
const IDC_HAND: *const u16 = 32649 as *const u16;

const WM_DESTROY: UINT = 0x0002;
const WM_SIZE: UINT = 0x0005;
const WM_PAINT: UINT = 0x000F;
const WM_CLOSE: UINT = 0x0010;
const WM_KEYDOWN: UINT = 0x0100;
const WM_MOUSEMOVE: UINT = 0x0200;
const WM_LBUTTONDOWN: UINT = 0x0201;
const WM_LBUTTONUP: UINT = 0x0202;
const WM_RBUTTONUP: UINT = 0x0205;
const WM_RBUTTONDOWN: UINT = 0x0204;
const WM_MOUSELEAVE: UINT = 0x02A3;
const WM_CAPTURECHANGED: UINT = 0x0215;
const WM_APP: UINT = 0x8000;
const WM_TRAY: UINT = WM_APP + 1;
const TME_LEAVE: DWORD = 0x0000_0002;
const NIM_ADD: DWORD = 0;
const NIM_MODIFY: DWORD = 1;
const NIM_DELETE: DWORD = 2;
const NIF_MESSAGE: UINT = 0x0000_0001;
const NIF_ICON: UINT = 0x0000_0002;
const NIF_TIP: UINT = 0x0000_0004;
const IDI_APPLICATION: *const u16 = 32512 as *const u16;
const HKEY_CURRENT_USER: *mut c_void = 0x8000_0001usize as *mut c_void;
const RRF_RT_REG_SZ: DWORD = 0x0000_0002;
const KEY_WRITE: DWORD = 0x0002_0006;
const REG_SZ: DWORD = 1;
const ERROR_SUCCESS: c_long = 0;
const ATTACH_PARENT_PROCESS: DWORD = 0xFFFF_FFFF;

const VK_RETURN: usize = 0x0D;
const VK_ESCAPE: usize = 0x1B;
const VK_UP: usize = 0x26;
const VK_DOWN: usize = 0x28;
const VK_Q: usize = 0x51;

#[repr(C)]
struct WNDCLASSW {
    style: UINT,
    lpfnWndProc: WNDPROC,
    cbClsExtra: c_int,
    cbWndExtra: c_int,
    hInstance: HINSTANCE,
    hIcon: HICON,
    hCursor: HCURSOR,
    hbrBackground: HBRUSH,
    lpszMenuName: *const u16,
    lpszClassName: *const u16,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct POINT {
    x: LONG,
    y: LONG,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct SIZE {
    cx: LONG,
    cy: LONG,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct RECT {
    left: LONG,
    top: LONG,
    right: LONG,
    bottom: LONG,
}

#[repr(C)]
struct MSG {
    hwnd: HWND,
    message: UINT,
    wParam: WPARAM,
    lParam: LPARAM,
    time: DWORD,
    pt: POINT,
}

#[repr(C)]
struct BITMAPINFOHEADER {
    biSize: DWORD,
    biWidth: LONG,
    biHeight: LONG,
    biPlanes: WORD,
    biBitCount: WORD,
    biCompression: DWORD,
    biSizeImage: DWORD,
    biXPelsPerMeter: LONG,
    biYPelsPerMeter: LONG,
    biClrUsed: DWORD,
    biClrImportant: DWORD,
}

#[repr(C)]
struct BITMAPINFO {
    bmiHeader: BITMAPINFOHEADER,
    bmiColors: [DWORD; 1],
}

#[repr(C)]
struct BLENDFUNCTION {
    BlendOp: u8,
    BlendFlags: u8,
    SourceConstantAlpha: u8,
    AlphaFormat: u8,
}

#[repr(C)]
struct TRACKMOUSEEVENT {
    cbSize: DWORD,
    dwFlags: DWORD,
    hwndTrack: HWND,
    dwHoverTime: DWORD,
}

#[repr(C)]
struct GUID {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

#[repr(C)]
struct NOTIFYICONDATAW {
    cbSize: DWORD,
    hWnd: HWND,
    uID: UINT,
    uFlags: UINT,
    uCallbackMessage: UINT,
    hIcon: HICON,
    szTip: [u16; 128],
    dwState: DWORD,
    dwStateMask: DWORD,
    szInfo: [u16; 256],
    uVersion: UINT,
    szInfoTitle: [u16; 64],
    dwInfoFlags: DWORD,
    guidItem: GUID,
    hBalloonIcon: HICON,
}

unsafe extern "system" {
    fn GetModuleHandleW(lpModuleName: *const u16) -> HINSTANCE;
    fn RegisterClassW(lpWndClass: *const WNDCLASSW) -> ATOM;
    fn CreateWindowExW(
        dwExStyle: DWORD,
        lpClassName: *const u16,
        lpWindowName: *const u16,
        dwStyle: DWORD,
        x: c_int,
        y: c_int,
        nWidth: c_int,
        nHeight: c_int,
        hWndParent: HWND,
        hMenu: HMENU,
        hInstance: HINSTANCE,
        lpParam: *mut c_void,
    ) -> HWND;
    fn DestroyWindow(hWnd: HWND) -> BOOL;
    fn DefWindowProcW(hWnd: HWND, msg: UINT, wParam: WPARAM, lParam: LPARAM) -> LRESULT;
    fn ShowWindow(hWnd: HWND, nCmdShow: c_int) -> BOOL;
    fn SetWindowPos(
        hWnd: HWND,
        hWndInsertAfter: HWND,
        x: c_int,
        y: c_int,
        cx: c_int,
        cy: c_int,
        uFlags: UINT,
    ) -> BOOL;
    fn GetWindowRect(hWnd: HWND, lpRect: *mut RECT) -> BOOL;
    fn IsWindowVisible(hWnd: HWND) -> BOOL;
    fn IsIconic(hWnd: HWND) -> BOOL;
    fn GetClassNameW(hWnd: HWND, lpClassName: *mut u16, nMaxCount: c_int) -> c_int;
    fn GetWindowTextW(hWnd: HWND, lpString: *mut u16, nMaxCount: c_int) -> c_int;
    fn EnumWindows(lpEnumFunc: WNDENUMPROC, lParam: LPARAM) -> BOOL;
    fn PeekMessageW(lpMsg: *mut MSG, hWnd: HWND, min: UINT, max: UINT, remove: UINT) -> BOOL;
    fn TranslateMessage(lpMsg: *const MSG) -> BOOL;
    fn DispatchMessageW(lpMsg: *const MSG) -> LRESULT;
    fn MsgWaitForMultipleObjects(
        nCount: DWORD,
        pHandles: *const *mut c_void,
        bWaitAll: BOOL,
        dwMilliseconds: DWORD,
        dwWakeMask: DWORD,
    ) -> DWORD;
    fn LoadCursorW(hInstance: HINSTANCE, lpCursorName: *const u16) -> HCURSOR;
    fn SetCursor(hCursor: HCURSOR) -> HCURSOR;
    fn SetCapture(hWnd: HWND) -> HWND;
    fn ReleaseCapture() -> BOOL;
    fn GetCursorPos(lpPoint: *mut POINT) -> BOOL;
    fn GetSystemMetrics(nIndex: c_int) -> c_int;
    fn SystemParametersInfoW(
        uiAction: UINT,
        uiParam: UINT,
        pvParam: *mut c_void,
        fWinIni: UINT,
    ) -> BOOL;
    fn GetDC(hWnd: HWND) -> HDC;
    fn ReleaseDC(hWnd: HWND, hDC: HDC) -> c_int;
    fn CreateCompatibleDC(hdc: HDC) -> HDC;
    fn DeleteDC(hdc: HDC) -> BOOL;
    fn CreateDIBSection(
        hdc: HDC,
        pbmi: *const BITMAPINFO,
        usage: UINT,
        ppvBits: *mut *mut c_void,
        hSection: *mut c_void,
        offset: DWORD,
    ) -> HBITMAP;
    fn SelectObject(hdc: HDC, h: HGDIOBJ) -> HGDIOBJ;
    fn DeleteObject(ho: HGDIOBJ) -> BOOL;
    fn GetDeviceCaps(hdc: HDC, index: c_int) -> c_int;
    fn UpdateLayeredWindow(
        hWnd: HWND,
        hdcDst: HDC,
        pptDst: *const POINT,
        psize: *const SIZE,
        hdcSrc: HDC,
        pptSrc: *const POINT,
        crKey: DWORD,
        pblend: *const BLENDFUNCTION,
        dwFlags: DWORD,
    ) -> BOOL;
    fn SetForegroundWindow(hWnd: HWND) -> BOOL;
    fn SetFocus(hWnd: HWND) -> HWND;
    fn SetProcessDPIAware() -> BOOL;
    fn TrackMouseEvent(lpEventTrack: *mut TRACKMOUSEEVENT) -> BOOL;
    fn LoadIconW(hInstance: HINSTANCE, lpIconName: *const u16) -> HICON;
    fn Shell_NotifyIconW(dwMessage: DWORD, lpData: *const NOTIFYICONDATAW) -> BOOL;
    fn GetModuleFileNameW(hModule: HINSTANCE, lpFilename: *mut u16, nSize: DWORD) -> DWORD;
    fn RegGetValueW(
        hkey: *mut c_void,
        lpSubKey: *const u16,
        lpValue: *const u16,
        dwFlags: DWORD,
        pdwType: *mut DWORD,
        pvData: *mut c_void,
        pcbData: *mut DWORD,
    ) -> c_long;
    fn RegOpenKeyExW(
        hKey: *mut c_void,
        lpSubKey: *const u16,
        ulOptions: DWORD,
        samDesired: DWORD,
        phkResult: *mut *mut c_void,
    ) -> c_long;
    fn RegSetValueExW(
        hKey: *mut c_void,
        lpValueName: *const u16,
        Reserved: DWORD,
        dwType: DWORD,
        lpData: *const u8,
        cbData: DWORD,
    ) -> c_long;
    fn RegDeleteValueW(hKey: *mut c_void, lpValueName: *const u16) -> c_long;
    fn RegCloseKey(hKey: *mut c_void) -> c_long;
    fn GetStdHandle(nStdHandle: DWORD) -> *mut c_void;
    fn AttachConsole(dwProcessId: DWORD) -> BOOL;
}
const STD_OUTPUT_HANDLE: DWORD = 0xFFFF_FFF5;

/// Premultiplied BGRA pixel layout matching Win32 32-bpp top-down DIBs for `UpdateLayeredWindow`.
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
    pub win: HWND,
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
    static EVENT_QUEUE: RefCell<VecDeque<(HWND, UINT, WPARAM, LPARAM, i32, i32)>> =
        const { RefCell::new(VecDeque::new()) };
    static BOARD_DRAGGING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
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

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn lo_i16(lp: LPARAM) -> i32 {
    (lp as u16 as i16) as i32
}

fn hi_i16(lp: LPARAM) -> i32 {
    (((lp as usize) >> 16) as u16 as i16) as i32
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: UINT, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT | WM_CLOSE | WM_SIZE | WM_KEYDOWN | WM_MOUSEMOVE | WM_LBUTTONDOWN
        | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP | WM_MOUSELEAVE | WM_CAPTURECHANGED
        | WM_TRAY => {
            let mut pt = POINT::default();
            unsafe { GetCursorPos(&mut pt) };
            EVENT_QUEUE.with(|q| q.borrow_mut().push_back((hwnd, msg, wp, lp, pt.x, pt.y)));
            if msg == WM_CLOSE {
                return 0;
            }
        }
        WM_DESTROY => return 0,
        _ => {}
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

fn register_class_once(name: &str) -> Vec<u16> {
    let wname = wide(name);
    unsafe {
        let hinst = GetModuleHandleW(ptr::null());
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: ptr::null_mut(),
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
            hbrBackground: ptr::null_mut(),
            lpszMenuName: ptr::null(),
            lpszClassName: wname.as_ptr(),
        };
        let _ = RegisterClassW(&wc);
    }
    wname
}

fn update_layered_bgra(hwnd: HWND, x: i32, y: i32, w: i32, h: i32, pixels: &[BgraPremul]) {
    if w <= 0 || h <= 0 || pixels.len() < (w * h) as usize {
        return;
    }
    unsafe {
        let scr_dc = GetDC(ptr::null_mut());
        let mem_dc = CreateCompatibleDC(scr_dc);
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: mem::size_of::<BITMAPINFOHEADER>() as DWORD,
                biWidth: w,
                biHeight: -h, // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [0],
        };
        let mut bits: *mut c_void = ptr::null_mut();
        let bmp = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
        if !bmp.is_null() && !bits.is_null() {
            let old = SelectObject(mem_dc, bmp);
            ptr::copy_nonoverlapping(
                pixels.as_ptr() as *const u8,
                bits as *mut u8,
                (w * h * 4) as usize,
            );
            let dst = POINT { x, y };
            let sz = SIZE { cx: w, cy: h };
            let src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA,
            };
            UpdateLayeredWindow(hwnd, scr_dc, &dst, &sz, mem_dc, &src, 0, &blend, ULW_ALPHA);
            SelectObject(mem_dc, old);
            DeleteObject(bmp);
        }
        DeleteDC(mem_dc);
        ReleaseDC(ptr::null_mut(), scr_dc);
    }
}

pub struct Win32Host {
    pub win: HWND,
    pub scale: f64,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub hidden: bool,
    cur_arrow: HCURSOR,
    cur_hand: HCURSOR,
    cur_is_hand: bool,
    pixels: Vec<BgraPremul>,
    class_name: Vec<u16>,
    tip_win: HWND,
    tip_text: String,
    tip_pixels: Vec<BgraPremul>,
    tray_added: bool,
    tray_tip: String,
}

impl Win32Host {
    pub fn open(initial_w: i32, initial_h: i32) -> Result<Self, String> {
        unsafe {
            let _ = SetProcessDPIAware();
        }
        let class_name = register_class_once("ChocobarSlintWindow");
        let title = wide("Chocobar");
        let w = initial_w.max(10);
        let h = initial_h.max(8);

        let (win, scale, cur_arrow, cur_hand) = unsafe {
            let hinst = GetModuleHandleW(ptr::null());
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class_name.as_ptr(),
                title.as_ptr(),
                WS_POPUP,
                0,
                0,
                w,
                h,
                ptr::null_mut(),
                ptr::null_mut(),
                hinst,
                ptr::null_mut(),
            );
            if hwnd.is_null() {
                return Err("CreateWindowExW failed for bar window".into());
            }
            let dc = GetDC(ptr::null_mut());
            let dpi = GetDeviceCaps(dc, LOGPIXELSY).max(96);
            ReleaseDC(ptr::null_mut(), dc);
            let scale = (dpi as f64 / 96.0).clamp(1.0, 4.0);
            let arrow = LoadCursorW(ptr::null_mut(), IDC_ARROW);
            let hand = LoadCursorW(ptr::null_mut(), IDC_HAND);
            (hwnd, scale, arrow, hand)
        };

        Ok(Self {
            win,
            scale,
            x: 0,
            y: 0,
            w,
            h,
            hidden: true,
            cur_arrow,
            cur_hand,
            cur_is_hand: false,
            pixels: vec![BgraPremul::default(); (w * h) as usize],
            class_name,
            tip_win: ptr::null_mut(),
            tip_text: String::new(),
            tip_pixels: Vec::new(),
            tray_added: false,
            tray_tip: String::new(),
        })
    }

    pub fn screen_width(&self) -> i32 {
        unsafe { GetSystemMetrics(SM_CXSCREEN) }
    }

    pub fn screen_height(&self) -> i32 {
        unsafe { GetSystemMetrics(SM_CYSCREEN) }
    }

    pub fn work_area_top(&self) -> i32 {
        let mut rc = RECT::default();
        unsafe {
            SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut rc as *mut RECT as *mut c_void, 0);
        }
        rc.top
    }

    /// Find the first visible, non-iconic terminal matching `spec_cls` / `spec_title`.
    /// Returns `(x, y, width)` in device pixels.
    pub fn find_target_terminal(
        &self,
        spec_cls: &str,
        spec_title: &str,
    ) -> Option<(i32, i32, i32)> {
        struct Search {
            spec_cls: String,
            spec_title: String,
            self_win: HWND,
            found: Option<(i32, i32, i32)>,
        }

        unsafe extern "system" fn cb(hwnd: HWND, lp: LPARAM) -> BOOL {
            let st = unsafe { &mut *(lp as *mut Search) };
            if hwnd == st.self_win {
                return 1;
            }
            unsafe {
                if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
                    return 1;
                }
                let mut cbuf = [0u16; 128];
                let clen = GetClassNameW(hwnd, cbuf.as_mut_ptr(), 128);
                if clen <= 0 {
                    return 1;
                }
                let cls = String::from_utf16_lossy(&cbuf[..clen as usize]);

                const DEFAULT_TERMS: &[&str] = &[
                    "CASCADIA_HOSTING_WINDOW_CLASS",
                    "ConsoleWindowClass",
                    "VirtualConsoleClass",
                    "mintty",
                ];
                let cls_ok = if st.spec_cls.trim().is_empty() {
                    DEFAULT_TERMS.iter().any(|d| cls.eq_ignore_ascii_case(d))
                } else {
                    st.spec_cls
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .any(|s| cls.eq_ignore_ascii_case(s))
                };
                if !cls_ok {
                    return 1;
                }
                if !st.spec_title.is_empty() {
                    let mut tbuf = [0u16; 256];
                    let tlen = GetWindowTextW(hwnd, tbuf.as_mut_ptr(), 256);
                    let title = if tlen > 0 {
                        String::from_utf16_lossy(&tbuf[..tlen as usize])
                    } else {
                        String::new()
                    };
                    if !title
                        .to_ascii_lowercase()
                        .contains(&st.spec_title.to_ascii_lowercase())
                    {
                        return 1;
                    }
                }
                let mut rc = RECT::default();
                if GetWindowRect(hwnd, &mut rc) != 0 && rc.right > rc.left {
                    st.found = Some((rc.left, rc.top, rc.right - rc.left));
                    return 0;
                }
            }
            1
        }

        let mut st = Search {
            spec_cls: spec_cls.to_string(),
            spec_title: spec_title.to_string(),
            self_win: self.win,
            found: None,
        };
        unsafe {
            EnumWindows(Some(cb), &mut st as *mut Search as LPARAM);
        }
        st.found
    }

    pub fn apply_shape(&mut self, _radius_css: f64) {
        // Layered per-pixel ARGB handles anti-aliased corner rounding natively on Win32.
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
        unsafe {
            SetWindowPos(
                self.win,
                ptr::null_mut(),
                self.x,
                self.y,
                w,
                h,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOMOVE,
            );
        }
    }

    pub fn move_to(&mut self, x: i32, y: i32) {
        if x == self.x && y == self.y {
            return;
        }
        self.x = x;
        self.y = y;
        unsafe {
            SetWindowPos(
                self.win,
                ptr::null_mut(),
                x,
                y,
                self.w,
                self.h,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOSIZE,
            );
        }
    }

    pub fn map_and_after_map(&mut self) {
        self.hidden = false;
        unsafe {
            ShowWindow(self.win, SW_SHOWNOACTIVATE);
        }
    }

    pub fn unmap(&mut self) {
        if self.hidden {
            return;
        }
        self.hidden = true;
        unsafe {
            ShowWindow(self.win, SW_HIDE);
        }
    }

    pub fn set_cursor_hand(&mut self, hand: bool) {
        if hand == self.cur_is_hand {
            return;
        }
        self.cur_is_hand = hand;
        unsafe {
            SetCursor(if hand { self.cur_hand } else { self.cur_arrow });
        }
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
        if self.tip_win.is_null() {
            let hw = unsafe {
                let hinst = GetModuleHandleW(ptr::null());
                CreateWindowExW(
                    WS_EX_LAYERED
                        | WS_EX_TOPMOST
                        | WS_EX_TOOLWINDOW
                        | WS_EX_NOACTIVATE
                        | WS_EX_TRANSPARENT,
                    self.class_name.as_ptr(),
                    wide("ChocobarTip").as_ptr(),
                    WS_POPUP,
                    0,
                    0,
                    16,
                    16,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    hinst,
                    ptr::null_mut(),
                )
            };
            if hw.is_null() {
                return;
            }
            self.tip_win = hw;
        }
        tip_win.set_text(slint::SharedString::from(text));
        sw.dispatch_event(WindowEvent::ScaleFactorChanged {
            scale_factor: self.scale as f32,
        });
        let w = ((tip_win.get_content_width().max(24.0) as f64) * self.scale + 0.5) as i32;
        let h = ((tip_win.get_content_height().max(18.0) as f64) * self.scale + 0.5) as i32;
        let scr_w = self.screen_width();
        let scr_h = self.screen_height();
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
            SetWindowPos(
                self.tip_win,
                ptr::null_mut(),
                x,
                y,
                w,
                h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            ShowWindow(self.tip_win, SW_SHOWNOACTIVATE);
        }
        update_layered_bgra(self.tip_win, x, y, w, h, &self.tip_pixels);
        self.tip_text = text.to_string();
    }

    pub fn hide_tooltip(&mut self) {
        if self.tip_win.is_null() || self.tip_text.is_empty() {
            return;
        }
        self.tip_text.clear();
        unsafe {
            ShowWindow(self.tip_win, SW_HIDE);
        }
    }

    pub fn sync_tray(&mut self, show: bool, tip: &str) {
        if !show {
            if self.tray_added {
                self.remove_tray();
            }
            return;
        }
        let mut nid: NOTIFYICONDATAW = unsafe { mem::zeroed() };
        nid.cbSize = mem::size_of::<NOTIFYICONDATAW>() as DWORD;
        nid.hWnd = self.win;
        nid.uID = 1;
        let tip_w = wide(tip);
        let take = tip_w.len().min(127);
        nid.szTip[..take].copy_from_slice(&tip_w[..take]);
        if !self.tray_added {
            nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            nid.uCallbackMessage = WM_TRAY;
            nid.hIcon = unsafe { LoadIconW(ptr::null_mut(), IDI_APPLICATION) };
            if unsafe { Shell_NotifyIconW(NIM_ADD, &nid) } != 0 {
                self.tray_added = true;
                self.tray_tip = tip.to_string();
            }
        } else if self.tray_tip != tip {
            nid.uFlags = NIF_TIP;
            unsafe {
                Shell_NotifyIconW(NIM_MODIFY, &nid);
            }
            self.tray_tip = tip.to_string();
        }
    }

    fn remove_tray(&mut self) {
        if !self.tray_added {
            return;
        }
        let mut nid: NOTIFYICONDATAW = unsafe { mem::zeroed() };
        nid.cbSize = mem::size_of::<NOTIFYICONDATAW>() as DWORD;
        nid.hWnd = self.win;
        nid.uID = 1;
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &nid);
        }
        self.tray_added = false;
        self.tray_tip.clear();
    }

    pub fn present_slint(&mut self, sw: &MinimalSoftwareWindow) {
        sw.dispatch_event(WindowEvent::ScaleFactorChanged {
            scale_factor: self.scale as f32,
        });
        sw.set_size(PhysicalSize::new(self.w as u32, self.h as u32));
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
        update_layered_bgra(self.win, self.x, self.y, self.w, self.h, &self.pixels);
    }

    pub fn open_board(&self, title: &str, _res_name: &str, w_css: i32, h_css: i32) -> BoardHandle {
        let w = (w_css as f64 * self.scale + 0.5).max(320.0) as i32;
        let h = (h_css as f64 * self.scale + 0.5).max(200.0) as i32;
        let x = ((self.screen_width() - w) / 2).max(0);
        let y = ((self.screen_height() - h) / 2).max(0);
        let wtitle = wide(title);
        let win = unsafe {
            let hinst = GetModuleHandleW(ptr::null());
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW,
                self.class_name.as_ptr(),
                wtitle.as_ptr(),
                WS_POPUP,
                x,
                y,
                w,
                h,
                ptr::null_mut(),
                ptr::null_mut(),
                hinst,
                ptr::null_mut(),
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
        let max_h = (self.screen_height() - 40).max(200);
        let new_h = ((h_css * self.scale + 0.5) as i32).clamp(180, max_h);
        if new_h != b.h {
            b.h = new_h;
            b.pixels.resize((b.w * b.h) as usize, BgraPremul::default());
        }
        if recenter {
            b.x = ((self.screen_width() - b.w) / 2).max(0);
            b.y = ((self.screen_height() - b.h) / 2).max(0);
        }
        unsafe {
            SetWindowPos(
                b.win,
                ptr::null_mut(),
                b.x,
                b.y,
                b.w,
                b.h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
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
        unsafe {
            ShowWindow(b.win, SW_SHOW);
            SetForegroundWindow(b.win);
            SetFocus(b.win);
        }
    }

    pub fn board_begin_drag(&self, b: &mut BoardHandle, x_root: i32, y_root: i32) {
        b.dragging = true;
        BOARD_DRAGGING.with(|d| d.set(true));
        b.drag_dx = x_root - b.x;
        b.drag_dy = y_root - b.y;
        unsafe {
            SetCapture(b.win);
        }
    }

    pub fn board_drag_move(&self, b: &mut BoardHandle, x_root: i32, y_root: i32) {
        if !b.dragging {
            return;
        }
        b.x = x_root - b.drag_dx;
        b.y = y_root - b.drag_dy;
        unsafe {
            SetWindowPos(
                b.win,
                ptr::null_mut(),
                b.x,
                b.y,
                b.w,
                b.h,
                SWP_NOZORDER | SWP_NOSIZE,
            );
        }
    }

    pub fn board_end_drag(&self, b: &mut BoardHandle) {
        if !b.dragging {
            return;
        }
        b.dragging = false;
        BOARD_DRAGGING.with(|d| d.set(false));
        unsafe {
            ReleaseCapture();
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
        update_layered_bgra(b.win, b.x, b.y, b.w, b.h, &b.pixels);
    }

    pub fn close_board(&self, b: BoardHandle) {
        if b.dragging {
            BOARD_DRAGGING.with(|d| d.set(false));
            unsafe {
                ReleaseCapture();
            }
        }
        unsafe {
            DestroyWindow(b.win);
        }
    }

    pub fn wait_or_drain_routed(
        &self,
        timeout_ms: i32,
        board_win: Option<HWND>,
        out: &mut Vec<RoutedEvent>,
    ) {
        out.clear();
        unsafe {
            let mut msg: MSG = mem::zeroed();
            if PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_REMOVE) == 0 && timeout_ms > 0 {
                let wait = if timeout_ms < 0 {
                    INFINITE
                } else {
                    timeout_ms as DWORD
                };
                MsgWaitForMultipleObjects(0, ptr::null(), 0, wait, QS_ALLINPUT);
            }
            while PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        EVENT_QUEUE.with(|q| {
            let mut queue = q.borrow_mut();
            while let Some((hwnd, msg, wp, lp, xr, yr)) = queue.pop_front() {
                if Some(hwnd) == board_win {
                    match msg {
                        WM_PAINT => out.push(RoutedEvent::Board(BoardEvent::Expose)),
                        WM_CLOSE => out.push(RoutedEvent::Board(BoardEvent::CloseRequested)),
                        WM_SIZE => out.push(RoutedEvent::Board(BoardEvent::Configure {
                            w: lo_i16(lp),
                            h: hi_i16(lp),
                        })),
                        WM_MOUSEMOVE => {
                            let mut tme = TRACKMOUSEEVENT {
                                cbSize: mem::size_of::<TRACKMOUSEEVENT>() as DWORD,
                                dwFlags: TME_LEAVE,
                                hwndTrack: hwnd,
                                dwHoverTime: 0,
                            };
                            unsafe { TrackMouseEvent(&mut tme) };
                            out.push(RoutedEvent::Board(BoardEvent::Motion {
                                x: lo_i16(lp),
                                y: hi_i16(lp),
                                x_root: xr,
                                y_root: yr,
                            }));
                        }
                        WM_MOUSELEAVE => out.push(RoutedEvent::Board(BoardEvent::Leave)),
                        WM_LBUTTONDOWN => out.push(RoutedEvent::Board(BoardEvent::ButtonPress {
                            button: 1,
                            x: lo_i16(lp),
                            y: hi_i16(lp),
                            x_root: xr,
                            y_root: yr,
                        })),
                        WM_LBUTTONUP => out.push(RoutedEvent::Board(BoardEvent::ButtonRelease {
                            button: 1,
                            x: lo_i16(lp),
                            y: hi_i16(lp),
                        })),
                        WM_CAPTURECHANGED => {
                            if BOARD_DRAGGING.with(|d| d.get()) {
                                out.push(RoutedEvent::Board(BoardEvent::ButtonRelease {
                                    button: 1,
                                    x: lo_i16(lp),
                                    y: hi_i16(lp),
                                }));
                            }
                        }
                        WM_KEYDOWN => {
                            let ks = match wp {
                                VK_ESCAPE => 0xff1b,
                                VK_Q => 0x71,
                                _ => 0,
                            };
                            if ks != 0 {
                                out.push(RoutedEvent::Board(BoardEvent::KeyPress { keysym: ks }));
                            }
                        }
                        _ => {}
                    }
                    continue;
                }
                if hwnd != self.win {
                    continue;
                }
                match msg {
                    WM_PAINT => out.push(RoutedEvent::Bar(BarEvent::Expose)),
                    WM_SIZE => out.push(RoutedEvent::Bar(BarEvent::Configure {
                        w: lo_i16(lp),
                        h: hi_i16(lp),
                    })),
                    WM_MOUSEMOVE => {
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: mem::size_of::<TRACKMOUSEEVENT>() as DWORD,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        unsafe { TrackMouseEvent(&mut tme) };
                        out.push(RoutedEvent::Bar(BarEvent::Motion {
                            x: lo_i16(lp),
                            y: hi_i16(lp),
                            x_root: xr,
                            y_root: yr,
                        }));
                    }
                    WM_TRAY => {
                        let ev = lp as UINT;
                        if ev == WM_RBUTTONUP || ev == WM_LBUTTONUP {
                            out.push(RoutedEvent::Bar(BarEvent::TrayClick {
                                button: if ev == WM_RBUTTONUP { 3 } else { 1 },
                                x_root: xr,
                                y_root: yr,
                            }));
                        }
                    }
                    WM_MOUSELEAVE => out.push(RoutedEvent::Bar(BarEvent::Leave)),
                    WM_LBUTTONDOWN => out.push(RoutedEvent::Bar(BarEvent::ButtonPress {
                        button: 1,
                        x: lo_i16(lp),
                        y: hi_i16(lp),
                    })),
                    WM_RBUTTONUP => out.push(RoutedEvent::Bar(BarEvent::ButtonRelease {
                        button: 3,
                        x_root: xr,
                        y_root: yr,
                    })),
                    _ => {}
                }
            }
        });
    }

    pub fn run_popup_menu(
        &self,
        at_x: i32,
        at_y: i32,
        menu_w_css: f64,
        _radius_css: f64,
        menu_win: &crate::MenuWindow,
        sw: &MinimalSoftwareWindow,
    ) -> i32 {
        let mut h_css = 8.0;
        for item in MENU_ITEMS {
            h_css += if item.separator { 5.0 } else { 21.0 };
        }
        let w = (menu_w_css * self.scale).round() as i32;
        let h = (h_css * self.scale).round() as i32;
        let mx = at_x.clamp(0, (self.screen_width() - w).max(0));
        let my = at_y.clamp(0, (self.screen_height() - h).max(0));

        let mwin = unsafe {
            let hinst = GetModuleHandleW(ptr::null());
            let hw = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                self.class_name.as_ptr(),
                wide("ChocobarMenu").as_ptr(),
                WS_POPUP,
                mx,
                my,
                w,
                h,
                ptr::null_mut(),
                ptr::null_mut(),
                hinst,
                ptr::null_mut(),
            );
            ShowWindow(hw, SW_SHOW);
            SetForegroundWindow(hw);
            SetFocus(hw);
            SetCapture(hw);
            hw
        };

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
            update_layered_bgra(mwin, mx, my, w, h, buf);
        };

        let mut hover: i32 = -1;
        let mut result: i32 = MENU_NONE;
        paint(hover, &mut buf);

        let mut running = true;
        while running && !crate::QUIT.load(std::sync::atomic::Ordering::Relaxed) {
            unsafe {
                let mut msg: MSG = mem::zeroed();
                if PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_REMOVE) == 0 {
                    MsgWaitForMultipleObjects(0, ptr::null(), 0, 100, QS_ALLINPUT);
                }
                while PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            EVENT_QUEUE.with(|q| {
                let mut queue = q.borrow_mut();
                while let Some((hwnd, msg, wp, lp, _xr, _yr)) = queue.pop_front() {
                    if hwnd != mwin {
                        continue;
                    }
                    match msg {
                        WM_MOUSEMOVE => {
                            let hn = hit_test(lo_i16(lp), hi_i16(lp));
                            if hn != hover {
                                hover = hn;
                                paint(hover, &mut buf);
                            }
                        }
                        WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
                            let px = lo_i16(lp);
                            let py = hi_i16(lp);
                            if px < 0 || px >= w || py < 0 || py >= h {
                                result = MENU_DISMISSED_BY_PRESS;
                                running = false;
                            } else if msg == WM_LBUTTONDOWN {
                                hover = hit_test(px, py);
                                paint(hover, &mut buf);
                            }
                        }
                        WM_LBUTTONUP => {
                            let idx = hit_test(lo_i16(lp), hi_i16(lp));
                            if idx >= 0 {
                                result = MENU_ITEMS[idx as usize].id;
                            }
                            running = false;
                        }
                        WM_KEYDOWN => match wp {
                            VK_ESCAPE => {
                                result = MENU_NONE;
                                running = false;
                            }
                            VK_RETURN => {
                                if hover >= 0 && (hover as usize) < MENU_ITEMS.len() {
                                    let it = &MENU_ITEMS[hover as usize];
                                    if !it.separator {
                                        result = it.id;
                                    }
                                }
                                running = false;
                            }
                            VK_DOWN => {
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
                            VK_UP => {
                                let mut next = if hover <= 0 {
                                    MENU_ITEMS.len() as i32
                                } else {
                                    hover
                                };
                                for _ in 0..MENU_ITEMS.len() {
                                    next = (next - 1 + MENU_ITEMS.len() as i32)
                                        % MENU_ITEMS.len() as i32;
                                    if !MENU_ITEMS[next as usize].separator {
                                        break;
                                    }
                                }
                                hover = next;
                                paint(hover, &mut buf);
                            }
                            _ => {}
                        },
                        WM_CAPTURECHANGED => {
                            running = false;
                        }
                        _ => {}
                    }
                }
            });
        }

        unsafe {
            ReleaseCapture();
            DestroyWindow(mwin);
        }
        result
    }
}

impl Drop for Win32Host {
    fn drop(&mut self) {
        self.remove_tray();
        if !self.tip_win.is_null() {
            unsafe {
                DestroyWindow(self.tip_win);
            }
        }
        unsafe {
            DestroyWindow(self.win);
        }
    }
}

const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const AUTOSTART_NAME: &str = "Chocobar";

fn quoted_exe_path() -> Option<Vec<u16>> {
    let mut buf = [0u16; 260];
    let n = unsafe { GetModuleFileNameW(ptr::null_mut(), buf.as_mut_ptr(), buf.len() as DWORD) };
    if n == 0 || n as usize >= buf.len() {
        return None;
    }
    let exe = String::from_utf16_lossy(&buf[..n as usize]);
    Some(wide(&format!("\"{exe}\"")))
}

pub fn autostart_enabled() -> Option<bool> {
    let sub = wide(RUN_SUBKEY);
    let val_name = wide(AUTOSTART_NAME);
    let mut buf = [0u16; 264];
    let mut bytes = (buf.len() * 2) as DWORD;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            sub.as_ptr(),
            val_name.as_ptr(),
            RRF_RT_REG_SZ,
            ptr::null_mut(),
            buf.as_mut_ptr() as *mut c_void,
            &mut bytes,
        )
    };
    Some(rc == ERROR_SUCCESS && buf[0] != 0)
}

pub fn autostart_set(on: bool) {
    let sub = wide(RUN_SUBKEY);
    let val_name = wide(AUTOSTART_NAME);
    let mut key: *mut c_void = ptr::null_mut();
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, sub.as_ptr(), 0, KEY_WRITE, &mut key) }
        != ERROR_SUCCESS
    {
        return;
    }
    if on {
        if let Some(q) = quoted_exe_path() {
            unsafe {
                RegSetValueExW(
                    key,
                    val_name.as_ptr(),
                    0,
                    REG_SZ,
                    q.as_ptr() as *const u8,
                    (q.len() * 2) as DWORD,
                );
            }
        }
    } else {
        unsafe {
            RegDeleteValueW(key, val_name.as_ptr());
        }
    }
    unsafe {
        RegCloseKey(key);
    }
}

pub fn autostart_heal() {
    let sub = wide(RUN_SUBKEY);
    let val_name = wide(AUTOSTART_NAME);
    let mut buf = [0u16; 264];
    let mut bytes = (buf.len() * 2) as DWORD;
    if unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            sub.as_ptr(),
            val_name.as_ptr(),
            RRF_RT_REG_SZ,
            ptr::null_mut(),
            buf.as_mut_ptr() as *mut c_void,
            &mut bytes,
        )
    } != ERROR_SUCCESS
        || buf[0] == 0
    {
        return;
    }
    let cur =
        String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(buf.len())]);
    if let Some(want_u16) = quoted_exe_path() {
        let want = String::from_utf16_lossy(&want_u16[..want_u16.len().saturating_sub(1)]);
        if !cur.eq_ignore_ascii_case(&want) {
            autostart_set(true);
        }
    }
}

pub fn attach_parent_console() {
    unsafe {
        let h = GetStdHandle(STD_OUTPUT_HANDLE);
        if h.is_null() || h == (-1isize as *mut c_void) {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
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
