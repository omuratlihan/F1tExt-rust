//! A disabled, never-shown render target. No winit platform initialization,
//! cursor, clipboard, event pump, global input or frame presentation.
use super::{Dx11, Gl, Graphics, RendererKind, prepare_context};
use glutin::{
    config::ConfigTemplateBuilder,
    display::{Display, DisplayApiPreference, GlDisplay},
};
use raw_window_handle::{
    RawDisplayHandle, RawWindowHandle, Win32WindowHandle, WindowsDisplayHandle,
};
use std::{error::Error, num::NonZeroIsize, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, GetClientRect, GetForegroundWindow, IsWindowVisible,
        WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_DISABLED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        WS_POPUP,
    },
};
use winit::dpi::PhysicalSize;

pub(crate) struct Surface(HWND);

impl Surface {
    pub(crate) fn check(&self, size: PhysicalSize<u32>) -> Result<(), &'static str> {
        let mut rect = RECT::default();
        // SAFETY: self owns this HWND until Drop on this same thread.
        unsafe {
            if IsWindowVisible(self.0) != 0
                || GetForegroundWindow() == self.0
                || GetClientRect(self.0, &mut rect) == 0
                || (rect.right, rect.bottom) != (size.width as i32, size.height as i32)
            {
                return Err("Expected a hidden, inactive surface of the requested size");
            }
        }
        Ok(())
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: private to this thread, after its renderer is dropped.
        unsafe {
            DestroyWindow(self.0);
        }
    }
}

impl Graphics<Surface> {
    pub fn offscreen(
        size: PhysicalSize<u32>,
        opengl: bool,
        cache: bool,
    ) -> Result<Self, Box<dyn Error>> {
        // SAFETY: built-in class with no parent, menu, title or creation data.
        // No WS_VISIBLE, activation, input handling or connection to the app window.
        let (surface, handle) = unsafe {
            let module = GetModuleHandleW(std::ptr::null());
            let instance = NonZeroIsize::new(module as isize).ok_or("Missing image handle")?;
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                windows_sys::core::w!("STATIC"),
                std::ptr::null(),
                WS_POPUP | WS_DISABLED | WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
                0,
                0,
                size.width as i32,
                size.height as i32,
                null_mut(),
                null_mut(),
                module,
                std::ptr::null(),
            );
            let mut handle = Win32WindowHandle::new(
                NonZeroIsize::new(hwnd as isize).ok_or_else(std::io::Error::last_os_error)?,
            );
            handle.hinstance = Some(instance);
            (Surface(hwnd), RawWindowHandle::Win32(handle))
        };
        surface.check(size)?;
        let (mut imgui, save) = prepare_context(cache)?;
        // Do not silently substitute one renderer for another in test evidence.
        let renderer = if opengl {
            let raw = RawDisplayHandle::Windows(WindowsDisplayHandle::new());
            let template = ConfigTemplateBuilder::new()
                .compatible_with_native_window(handle)
                .build();
            // SAFETY: the HWND remains valid through WGL setup, rendering and teardown.
            let config = unsafe {
                let display = Display::new(raw, DisplayApiPreference::Wgl(Some(handle)))?;
                display
                    .find_configs(template)?
                    .next()
                    .ok_or("No WGL configuration")?
            };
            RendererKind::Gl(Box::new(Gl::new(handle, size, config, &mut imgui)?))
        } else {
            RendererKind::Dx11(Dx11::new(handle)?)
        };
        Ok(Self::assemble(renderer, imgui, surface, save))
    }
}
