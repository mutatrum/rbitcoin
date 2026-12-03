//! Windows IOCP completion session.
//!
//! Associates file handles with one completion port. `push_*` issues
//! overlapped ReadFile/WriteFile; `harvest_ready` drains
//! `GetQueuedCompletionStatus`.

use crate::error::StoreError;
use crate::io_handle::IoHandle;
use std::collections::{HashSet, VecDeque};
use std::path::Path;
use std::ptr::null_mut;

pub struct IocpEngine {
    pub port: *mut core::ffi::c_void,
    pub ready: VecDeque<(u64, i32)>,
    /// HANDLE values for which `CreateIoCompletionPort` has succeeded on this
    /// port. The value stays after the file is closed. Windows then reuses it
    /// for a new file, so a hit is not proof the live object is bound.
    pub associated: HashSet<isize>,
}

// SAFETY: the port is used only from the machine thread, same as the uring TLS session.
unsafe impl Send for IocpEngine {}

extern "system" {
    fn CreateIoCompletionPort(
        file: *mut core::ffi::c_void,
        existing: *mut core::ffi::c_void,
        key: usize,
        threads: u32,
    ) -> *mut core::ffi::c_void;
    fn GetQueuedCompletionStatus(
        port: *mut core::ffi::c_void,
        transferred: *mut u32,
        key: *mut usize,
        ov: *mut *mut Overlapped,
        timeout_ms: u32,
    ) -> i32;
    fn CloseHandle(h: *mut core::ffi::c_void) -> i32;
    fn ReadFile(
        h: *mut core::ffi::c_void,
        buf: *mut u8,
        n: u32,
        got: *mut u32,
        ov: *mut core::ffi::c_void,
    ) -> i32;
    fn WriteFile(
        h: *mut core::ffi::c_void,
        buf: *const u8,
        n: u32,
        got: *mut u32,
        ov: *mut core::ffi::c_void,
    ) -> i32;
    // Mutants: Windows IOCP engine; the Linux suite never compiles this module
    #[cfg_attr(false, mutants::skip)]
    fn GetLastError() -> u32;
}

#[repr(C)]
#[doc(hidden)]
pub struct Overlapped {
    pub internal: usize,
    pub internal_high: usize,
    pub off: u32,
    pub off_high: u32,
    pub event: *mut core::ffi::c_void,
    pub user_data: u64,
}

#[doc(hidden)]
pub const ERROR_IO_PENDING: u32 = 997;
/// `CreateIoCompletionPort` on a handle already bound to a port, or on a
/// handle that was not opened with `FILE_FLAG_OVERLAPPED`.
#[doc(hidden)]
pub const ERROR_INVALID_PARAMETER: u32 = 87;
/// Windows INVALID_HANDLE_VALUE. The Linux suite never compiles this module.
#[cfg_attr(false, mutants::skip)]
#[doc(hidden)]
pub const INVALID: *mut core::ffi::c_void = -1isize as *mut core::ffi::c_void;

/// Windows IOCP engine. The Linux suite never compiles this module.
#[cfg_attr(false, mutants::skip)]
impl IocpEngine {
    pub fn open(_entries: u32) -> Result<Self, StoreError> {
        // SAFETY: creates a new port (`INVALID` file, null existing). One thread.
        // Mutants: Windows IOCP engine; the Linux suite never compiles this module.
        #[cfg_attr(false, mutants::skip)]
        let port = unsafe { CreateIoCompletionPort(INVALID, null_mut(), 0, 1) };
        if port.is_null() {
            return Err(StoreError::io(
                Path::new("iocp"),
                std::io::Error::from_raw_os_error(
                    // SAFETY: reads the Win32 last-error for this thread.
                    unsafe { GetLastError() } as i32,
                ),
            ));
        }
        Ok(Self {
            port,
            ready: VecDeque::new(),
            associated: HashSet::new(),
        })
    }

    #[doc(hidden)]
    // Mutants: Windows IOCP engine; the Linux suite never compiles this module
    #[cfg_attr(false, mutants::skip)]
    pub fn associate(&mut self, handle: IoHandle) -> Result<(), StoreError> {
        // Mutants: Windows IOCP engine; the Linux suite never compiles this module.
        #[cfg_attr(false, mutants::skip)]
        let raw = handle.as_raw_handle();
        let known = self.associated.contains(&raw);
        let h = raw as *mut core::ffi::c_void;
        // SAFETY: `h` is the caller's handle. `self.port` is open.
        // Always call. A cached value is not the live file: after close,
        // Windows reuses the HANDLE. Skipping the call leaves the new file
        // off this port, `ReadFile` returns `ERROR_IO_PENDING`, and the
        // packet is never queued, so `drain_all` waits until the hard cap.
        // Success binds that new object. `ERROR_INVALID_PARAMETER` on a
        // value we already bound is the same live file still on this port.
        // The same error on an unknown value is not overlapped, or it is
        // bound to some other port.
        let p = unsafe { CreateIoCompletionPort(h, self.port, 0, 0) };
        if !p.is_null() {
            self.associated.insert(raw);
            return Ok(());
        }
        // SAFETY: reads the Win32 last-error for this thread.
        let err = unsafe { GetLastError() };
        if err == ERROR_INVALID_PARAMETER && known {
            return Ok(());
        }
        Err(StoreError::io(
            Path::new("iocp"),
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!(
                    "CreateIoCompletionPort associate failed (os error {err}); \
                     file handle must be opened with FILE_FLAG_OVERLAPPED"
                ),
            ),
        ))
    }

    // Mutants: Windows IOCP engine; the Linux suite never compiles this module
    #[cfg_attr(false, mutants::skip)]
    pub fn push_pread(
        &mut self,
        handle: IoHandle,
        offset: u64,
        buf: &mut [u8],
        user_data: u64,
    ) -> Result<(), StoreError> {
        self.issue(
            handle,
            offset,
            buf.as_mut_ptr(),
            buf.len(),
            user_data,
            false,
        )
    }

    // Mutants: Windows IOCP engine; the Linux suite never compiles this module
    #[cfg_attr(false, mutants::skip)]
    pub fn push_pwrite(
        &mut self,
        handle: IoHandle,
        offset: u64,
        buf: &[u8],
        user_data: u64,
    ) -> Result<(), StoreError> {
        self.issue(
            handle,
            offset,
            buf.as_ptr() as *mut u8,
            buf.len(),
            user_data,
            true,
        )
    }

    /// Windows has no overlapped `FlushFileBuffers`. Flush now and queue
    /// the completion.
    pub fn push_sync(&mut self, handle: IoHandle, user_data: u64) -> Result<(), StoreError> {
        self.ready
            .push_back((user_data, handle.durable_sync_data()));
        Ok(())
    }

    #[doc(hidden)]
    // Mutants: Windows IOCP engine; the Linux suite never compiles this module
    #[cfg_attr(false, mutants::skip)]
    pub fn issue(
        &mut self,
        handle: IoHandle,
        offset: u64,
        ptr: *mut u8,
        len: usize,
        user_data: u64,
        write: bool,
    ) -> Result<(), StoreError> {
        self.associate(handle)?;
        // Mutants: Windows IOCP engine; the Linux suite never compiles this module.
        #[cfg_attr(false, mutants::skip)]
        let ov = Box::into_raw(Box::new(Overlapped {
            internal: 0,
            internal_high: 0,
            off: offset as u32,
            off_high: (offset >> 32) as u32,
            event: null_mut(),
            user_data,
        }));
        let h = handle.as_raw_handle() as *mut core::ffi::c_void;
        let mut got = 0u32;
        let ovp = ov as *mut core::ffi::c_void;
        let ok = if write {
            // SAFETY: `ov` is a heap `Overlapped` live until harvest. `ptr` is the caller buffer.
            unsafe { WriteFile(h, ptr, len as u32, &mut got, ovp) }
        } else {
            // SAFETY: same as the write arm, reading into the caller buffer.
            unsafe { ReadFile(h, ptr, len as u32, &mut got, ovp) }
        };
        // Mutants: Windows IOCP engine; the Linux suite never compiles this module.
        #[cfg_attr(false, mutants::skip)]
        if ok == 0 {
            // SAFETY: reads the Win32 last-error for this thread.
            let err = unsafe { GetLastError() };
            // Mutants: Windows IOCP engine; the Linux suite never compiles this module.
            #[cfg_attr(false, mutants::skip)]
            if err != ERROR_IO_PENDING {
                // SAFETY: the issue failed before the kernel took `ov`, so we own it again.
                unsafe {
                    drop(Box::from_raw(ov));
                }
                return Err(StoreError::io(
                    Path::new("iocp"),
                    std::io::Error::from_raw_os_error(err as i32),
                ));
            }
        }
        Ok(())
    }

    // Mutants: Windows IOCP engine; the Linux suite never compiles this module
    #[cfg_attr(false, mutants::skip)]
    pub fn harvest_ready(&mut self) -> Vec<(u64, i32)> {
        self.poll(0);
        self.ready.drain(..).collect()
    }

    // Mutants: Windows IOCP engine; the Linux suite never compiles this module
    #[cfg_attr(false, mutants::skip)]
    pub fn wait_one_cqe_timeout(&mut self, timeout_ms: u32) -> bool {
        // Mutants: Windows IOCP engine; the Linux suite never compiles this module.
        #[cfg_attr(false, mutants::skip)]
        if self.ready.is_empty() {
            self.poll(timeout_ms);
        }
        !self.ready.is_empty()
    }

    // Mutants: Windows IOCP engine; the Linux suite never compiles this module
    #[cfg_attr(false, mutants::skip)]
    pub fn wait_idle(&mut self) -> Result<(), StoreError> {
        // Caller harvests until pending is empty; one long wait then drain.
        self.poll(100);
        Ok(())
    }

    #[doc(hidden)]
    // Mutants: Windows IOCP engine; the Linux suite never compiles this module
    #[cfg_attr(false, mutants::skip)]
    pub fn poll(&mut self, timeout_ms: u32) {
        loop {
            let mut xfer = 0u32;
            let mut key = 0usize;
            let mut ov: *mut Overlapped = null_mut();
            // SAFETY: `self.port` is open. `ov` is an out pointer the kernel fills.
            let ok = unsafe {
                GetQueuedCompletionStatus(self.port, &mut xfer, &mut key, &mut ov, timeout_ms)
            };
            if ov.is_null() {
                return;
            }
            // SAFETY: `ov` is the `Box<Overlapped>` from `issue`, queued until this CQE.
            let boxed = unsafe { Box::from_raw(ov) };
            // Mutants: Windows IOCP engine; the Linux suite never compiles this module.
            #[cfg_attr(false, mutants::skip)]
            let res = if ok == 0 {
                // SAFETY: reads the Win32 last-error for this thread.
                -(unsafe { GetLastError() } as i32)
            } else {
                xfer as i32
            };
            self.ready.push_back((boxed.user_data, res));
            // Mutants: Windows IOCP engine; the Linux suite never compiles this module.
            #[cfg_attr(false, mutants::skip)]
            if timeout_ms == 0 {
                // drain ready without blocking again
                continue;
            }
            return;
        }
    }
}

impl Drop for IocpEngine {
    // Mutants: Windows IOCP engine; the Linux suite never compiles this module
    #[cfg_attr(false, mutants::skip)]
    fn drop(&mut self) {
        // Mutants: Windows IOCP engine; the Linux suite never compiles this module.
        #[cfg_attr(false, mutants::skip)]
        if !self.port.is_null() {
            // SAFETY: `self.port` is the completion port this engine owns.
            unsafe {
                CloseHandle(self.port);
            }
            self.port = null_mut();
        }
    }
}
