use std::{
    mem::{size_of, size_of_val},
    ptr, slice,
};
use windows_sys::Win32::{
    Foundation::{GlobalFree, HWND},
    System::{
        DataExchange::{
            CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
        },
        Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock},
        Ole::CF_UNICODETEXT,
    },
};

pub struct WindowsClipboard(pub HWND);

struct OpenClipboardGuard;

impl OpenClipboardGuard {
    fn open(window: HWND) -> Option<Self> {
        if unsafe { OpenClipboard(window) } == 0 {
            return None;
        }
        Some(Self)
    }
}

impl Drop for OpenClipboardGuard {
    fn drop(&mut self) {
        unsafe { CloseClipboard() };
    }
}

impl imgui::ClipboardBackend for WindowsClipboard {
    fn get(&mut self) -> Option<String> {
        let _clipboard = OpenClipboardGuard::open(self.0)?;
        // Clipboard handles belong to Windows. Use the buffer only while it is locked.
        unsafe {
            let data = GetClipboardData(u32::from(CF_UNICODETEXT));
            if data.is_null() {
                return None;
            }
            let size = GlobalSize(data);
            if !(size_of::<u16>()..=isize::MAX as usize).contains(&size) {
                return None;
            }
            let start = GlobalLock(data).cast::<u16>();
            if start.is_null() {
                return None;
            }
            let end = (0..size / size_of::<u16>()).find(|&offset| *start.add(offset) == 0);
            let text = end.map(|len| String::from_utf16_lossy(slice::from_raw_parts(start, len)));
            GlobalUnlock(data);
            text
        }
    }

    fn set(&mut self, value: &str) {
        let Some(_clipboard) = OpenClipboardGuard::open(self.0) else {
            return;
        };
        let units: Vec<_> = value.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            let data = GlobalAlloc(GMEM_MOVEABLE, size_of_val(units.as_slice()));
            if data.is_null() {
                return;
            }
            let start = GlobalLock(data).cast::<u16>();
            if start.is_null() {
                GlobalFree(data);
                return;
            }
            ptr::copy_nonoverlapping(units.as_ptr(), start, units.len());
            GlobalUnlock(data);
            // Windows owns the allocation once SetClipboardData succeeds.
            if EmptyClipboard() == 0 || SetClipboardData(u32::from(CF_UNICODETEXT), data).is_null()
            {
                GlobalFree(data);
            }
        }
    }
}
