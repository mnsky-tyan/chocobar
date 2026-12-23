//! Cross-platform single-instance lock held for the lifetime of `main()`.
//! Uses the same mutex name (`ChocobarSingleInstanceMutex`) as `native/src/chocobar.c`
//! on Windows, and an advisory `flock` lockfile on Unix so two bars never stack.

pub struct InstanceGuard {
    #[cfg(unix)]
    _fd: std::ffi::c_int,
    #[cfg(windows)]
    handle: *mut std::ffi::c_void,
}

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        #[cfg(unix)]
        unsafe {
            libc::close(self._fd);
        }
        #[cfg(windows)]
        unsafe {
            if !self.handle.is_null() {
                CloseHandle(self.handle);
            }
        }
    }
}

#[cfg(windows)]
unsafe extern "system" {
    fn CreateMutexW(
        attrs: *mut std::ffi::c_void,
        initial_owner: i32,
        name: *const u16,
    ) -> *mut std::ffi::c_void;
    fn GetLastError() -> u32;
    fn CloseHandle(h: *mut std::ffi::c_void) -> i32;
}

#[cfg(unix)]
pub fn acquire() -> Option<InstanceGuard> {
    use std::ffi::CString;
    let dir = std::env::var("XDG_RUNTIME_DIR")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| {
            std::env::var("HOME")
                .ok()
                .filter(|s| !s.is_empty())
                .map(|h| format!("{h}/.wizbar"))
        })
        .unwrap_or_else(|| "/tmp".to_string());
    let _ = std::fs::create_dir_all(&dir);
    let path = format!("{dir}/chocobar.lock");
    let cpath = CString::new(path).ok()?;
    let fd = unsafe {
        libc::open(
            cpath.as_ptr(),
            libc::O_CREAT | libc::O_RDWR | libc::O_CLOEXEC,
            0o600,
        )
    };
    if fd < 0 {
        return None;
    }
    let rc = unsafe { libc::flock(fd, libc::LOCK_EX | libc::LOCK_NB) };
    if rc != 0 {
        unsafe { libc::close(fd) };
        return None;
    }
    Some(InstanceGuard { _fd: fd })
}

#[cfg(windows)]
pub fn acquire() -> Option<InstanceGuard> {
    use std::os::windows::ffi::OsStrExt;
    const ERROR_ALREADY_EXISTS: u32 = 183;
    let name: Vec<u16> = std::ffi::OsStr::new("ChocobarSingleInstanceMutex")
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let handle = unsafe { CreateMutexW(std::ptr::null_mut(), 0, name.as_ptr()) };
    if handle.is_null() {
        return None;
    }
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe { CloseHandle(handle) };
        return None;
    }
    Some(InstanceGuard { handle })
}
