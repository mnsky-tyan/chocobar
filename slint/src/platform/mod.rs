#[cfg(target_os = "linux")]
pub mod linux_x11;
#[cfg(target_os = "linux")]
pub use linux_x11::{
    BarEvent, BoardEvent, BoardHandle, RoutedEvent, X11Host as Host, dispatch_pointer_exit,
    dispatch_pointer_left, dispatch_pointer_move, dispatch_pointer_press, dispatch_pointer_release,
    install_platform, prepare_next_window,
};

#[cfg(target_os = "windows")]
pub mod windows_win32;
#[cfg(target_os = "windows")]
pub use windows_win32::{
    BarEvent, BoardEvent, BoardHandle, RoutedEvent, Win32Host as Host, dispatch_pointer_exit,
    dispatch_pointer_left, dispatch_pointer_move, dispatch_pointer_press, dispatch_pointer_release,
    install_platform, prepare_next_window,
};

#[cfg(target_os = "macos")]
pub mod macos_cocoa;
#[cfg(target_os = "macos")]
pub use macos_cocoa::{
    BarEvent, BoardEvent, BoardHandle, RoutedEvent, MacHost as Host, dispatch_pointer_exit,
    dispatch_pointer_left, dispatch_pointer_move, dispatch_pointer_press, dispatch_pointer_release,
    install_platform, prepare_next_window,
};
