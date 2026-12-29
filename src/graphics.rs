mod offscreen;

use crate::font_cache::Cache;
use glutin::{
    config::{Config, ConfigTemplateBuilder},
    context::{ContextAttributesBuilder, NotCurrentGlContext, PossiblyCurrentContext},
    display::{GetGlDisplay, GlDisplay},
    surface::{GlSurface, Surface, SurfaceAttributesBuilder, SwapInterval, WindowSurface},
};
use imgui_glow_renderer::{
    AutoRenderer,
    glow::{self, HasContext},
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{error::Error, ffi::c_void, io::Write, num::NonZeroU32, ptr::NonNull};
use winit::{
    dpi::PhysicalSize,
    event_loop::EventLoop,
    window::{Window, WindowAttributes},
};

unsafe extern "C" {
    fn f1t_fixture_errors_to_stderr() -> i32;
    fn f1t_dx11_create(window: *mut c_void, out: *mut *mut c_void) -> i32;
    fn f1t_dx11_upload(dx: *mut c_void) -> i32;
    fn f1t_dx11_destroy(dx: *mut c_void);
    fn f1t_dx11_resize(dx: *mut c_void, width: u32, height: u32) -> i32;
    fn f1t_dx11_draw(dx: *mut c_void);
    fn f1t_dx11_present(dx: *mut c_void) -> i32;
    fn f1t_dx11_read_rgb(dx: *mut c_void, output: *mut u8, width: u32, height: u32) -> i32;
}

pub fn fixture_errors_to_stderr() -> Result<(), &'static str> {
    // SAFETY: this only changes diagnostics inside the fixture process.
    if unsafe { f1t_fixture_errors_to_stderr() } == 0 {
        return Err("Cannot disable interactive fixture errors");
    }
    Ok(())
}

struct Dx11(NonNull<c_void>);

impl Dx11 {
    fn new(window: RawWindowHandle) -> Result<Self, Box<dyn Error>> {
        let RawWindowHandle::Win32(handle) = window else {
            return Err("Expected a Windows window".into());
        };
        let mut dx = std::ptr::null_mut();
        dx_result("create device", unsafe {
            f1t_dx11_create(handle.hwnd.get() as *mut c_void, &mut dx)
        })?;
        let dx = Self(NonNull::new(dx).ok_or("Missing Direct3D device")?);
        dx_result("upload font atlas", unsafe {
            f1t_dx11_upload(dx.0.as_ptr())
        })?;
        Ok(dx)
    }
}

impl Drop for Dx11 {
    fn drop(&mut self) {
        unsafe { f1t_dx11_destroy(self.0.as_ptr()) };
    }
}

fn dx_result(operation: &str, status: i32) -> Result<(), String> {
    if status < 0 {
        Err(format!(
            "Direct3D 11 could not {operation} (0x{:08X})",
            status as u32
        ))
    } else {
        Ok(())
    }
}

struct Gl {
    renderer: AutoRenderer,
    surface: Surface<WindowSurface>,
    context: PossiblyCurrentContext,
}

impl Gl {
    fn new(
        handle: RawWindowHandle,
        size: PhysicalSize<u32>,
        config: Config,
        imgui: &mut imgui::Context,
    ) -> Result<Self, Box<dyn Error>> {
        let display = config.display();
        let attrs = ContextAttributesBuilder::new().build(Some(handle));
        let context = unsafe { display.create_context(&config, &attrs)? };
        let attrs = SurfaceAttributesBuilder::<WindowSurface>::new()
            .with_srgb(Some(false))
            .build(
                handle,
                NonZeroU32::new(size.width).ok_or("Invalid width")?,
                NonZeroU32::new(size.height).ok_or("Invalid height")?,
            );
        let surface = unsafe { display.create_window_surface(&config, &attrs)? };
        let context = context.make_current(&surface)?;
        let _ = surface.set_swap_interval(&context, SwapInterval::Wait(NonZeroU32::MIN));
        let gl = unsafe {
            let gl = glow::Context::from_loader_function_cstr(|name| {
                display.get_proc_address(name).cast()
            });
            gl.disable(glow::FRAMEBUFFER_SRGB);
            gl
        };
        let renderer = AutoRenderer::new(gl, imgui)?;
        if let Some(atlas) = renderer.renderer().font_atlas_texture {
            let gl = renderer.gl_context();
            unsafe {
                gl.bind_texture(glow::TEXTURE_2D, Some(atlas));
                gl.tex_parameter_i32(
                    glow::TEXTURE_2D,
                    glow::TEXTURE_WRAP_S,
                    glow::CLAMP_TO_EDGE as i32,
                );
                gl.tex_parameter_i32(
                    glow::TEXTURE_2D,
                    glow::TEXTURE_WRAP_T,
                    glow::CLAMP_TO_EDGE as i32,
                );
                gl.bind_texture(glow::TEXTURE_2D, None);
            }
        }
        Ok(Self {
            renderer,
            surface,
            context,
        })
    }
}

enum RendererKind {
    Dx11(Dx11),
    Gl(Box<Gl>),
}

pub struct Renderer(RendererKind);

pub struct Graphics<W = Window> {
    // The renderer's native shutdown still needs the ImGui context and the window.
    renderer: Renderer,
    imgui: imgui::Context,
    window: W,
}

impl Graphics {
    #[allow(deprecated)] // The current app creates its window before entering the loop.
    pub fn new<T>(
        event_loop: &EventLoop<T>,
        attributes: WindowAttributes,
        opengl: bool,
        font_cache: bool,
    ) -> Result<Self, Box<dyn Error>> {
        let (mut imgui, save) = prepare_context(font_cache)?;
        if !opengl {
            let window = event_loop.create_window(attributes.clone())?;
            match Dx11::new(window.window_handle()?.as_raw()) {
                Ok(dx) => return Ok(Self::finish(RendererKind::Dx11(dx), imgui, window, save)),
                Err(error) => eprintln!("{error}. Trying OpenGL."),
            }
        }

        let (window, config) = glutin_winit::DisplayBuilder::new()
            .with_window_attributes(Some(attributes))
            .build(event_loop, ConfigTemplateBuilder::new(), |mut configs| {
                configs.next().expect("No GL configuration")
            })?;
        let window = window.ok_or("Window unavailable")?;
        let gl = Gl::new(
            window.window_handle()?.as_raw(),
            window.inner_size(),
            config,
            &mut imgui,
        )?;
        Ok(Self::finish(
            RendererKind::Gl(Box::new(gl)),
            imgui,
            window,
            save,
        ))
    }

    fn finish(
        renderer: RendererKind,
        mut imgui: imgui::Context,
        window: Window,
        save: Option<Cache>,
    ) -> Self {
        if let Ok(handle) = window.window_handle()
            && let RawWindowHandle::Win32(handle) = handle.as_raw()
        {
            imgui.set_clipboard_backend(crate::clipboard::WindowsClipboard(
                handle.hwnd.get() as *mut c_void
            ));
        }
        Self::assemble(renderer, imgui, window, save)
    }
}

fn prepare_context(font_cache: bool) -> Result<(imgui::Context, Option<Cache>), &'static str> {
    let mut imgui = imgui::Context::create();
    imgui.set_ini_filename(None);
    imgui
        .io_mut()
        .config_flags
        .insert(imgui::ConfigFlags::NAV_ENABLE_KEYBOARD);
    crate::ui::theme(imgui.style_mut());
    imgui
        .fonts()
        .flags
        .insert(imgui::FontAtlasFlags::NO_POWER_OF_TWO_HEIGHT);
    let cache = font_cache.then(Cache::new).flatten();
    // Prepare exactly once, even if DX fails and GL takes over. Enumerating
    // an empty atlas in imgui 0.12 constructs a slice from a null ImVector.
    let built = prepare_fonts(&mut imgui, cache.as_ref())?;
    Ok((imgui, cache.filter(|_| built)))
}

impl<W> Graphics<W> {
    fn assemble(
        renderer: RendererKind,
        mut imgui: imgui::Context,
        window: W,
        save: Option<Cache>,
    ) -> Self {
        if let Some(cache) = save {
            let _ = cache.save(&mut imgui);
        }
        // The GPU owns the uploaded atlas. Dear ImGui still owns the glyph layout.
        imgui.fonts().clear_input_data();
        imgui.fonts().clear_tex_data();
        Self {
            renderer: Renderer(renderer),
            imgui,
            window,
        }
    }

    pub fn parts(&mut self) -> (&mut Renderer, &mut imgui::Context, &W) {
        (&mut self.renderer, &mut self.imgui, &self.window)
    }
}

fn prepare_fonts(imgui: &mut imgui::Context, cache: Option<&Cache>) -> Result<bool, &'static str> {
    if cache.and_then(|cache| cache.load(imgui)).is_some() {
        println!("Font atlas: cached");
        return Ok(false);
    }
    println!("Font atlas: built");
    crate::font_cache::build(imgui)?;
    Ok(true)
}

// Dear ImGui has one active context per process, including parallel unit tests.
#[cfg(test)]
pub static TEST_CONTEXT: std::sync::LazyLock<std::sync::Mutex<()>> =
    std::sync::LazyLock::new(|| {
        fixture_errors_to_stderr().unwrap();
        std::sync::Mutex::new(())
    });

#[test]
fn fresh_font_atlas_can_be_prepared_without_enumerating_an_empty_vector() {
    let _guard = TEST_CONTEXT.lock().unwrap();
    let mut context = imgui::Context::create();
    context.set_ini_filename(None);
    assert!(prepare_fonts(&mut context, None).unwrap());
    assert_eq!(context.fonts().fonts().len(), 1);
}

impl Renderer {
    pub fn name(&self) -> &'static str {
        match self.0 {
            RendererKind::Dx11(_) => "Direct3D 11",
            RendererKind::Gl(_) => "OpenGL",
        }
    }

    pub fn resize(&self, width: NonZeroU32, height: NonZeroU32) -> Result<(), String> {
        match &self.0 {
            RendererKind::Dx11(dx) => dx_result("resize", unsafe {
                f1t_dx11_resize(dx.0.as_ptr(), width.get(), height.get())
            }),
            RendererKind::Gl(gl) => {
                gl.surface.resize(&gl.context, width, height);
                Ok(())
            }
        }
    }

    pub fn draw(&mut self, data: &imgui::DrawData) -> Result<(), String> {
        match &mut self.0 {
            RendererKind::Dx11(dx) => {
                // Dear ImGui's current context still holds these draw commands.
                unsafe { f1t_dx11_draw(dx.0.as_ptr()) };
                Ok(())
            }
            RendererKind::Gl(gl) => {
                unsafe {
                    gl.renderer.gl_context().clear_color(0., 0., 0., 1.);
                    gl.renderer.gl_context().clear(glow::COLOR_BUFFER_BIT);
                }
                // An auto-sized modal can spend its first frame measuring with
                // no draw lists. imgui 0.12 assumes a non-null pointer even for
                // that empty slice. The cleared frame is already complete.
                if data.draw_lists_count() == 0 {
                    Ok(())
                } else {
                    gl.renderer.render(data)
                }
            }
        }
    }

    pub fn present(&self) -> Result<(), String> {
        match &self.0 {
            RendererKind::Dx11(dx) => {
                dx_result("present", unsafe { f1t_dx11_present(dx.0.as_ptr()) })
            }
            RendererKind::Gl(gl) => gl
                .surface
                .swap_buffers(&gl.context)
                .map_err(|e| e.to_string()),
        }
    }

    pub fn save_frame(&self, size: PhysicalSize<u32>, path: &str) -> Result<(), Box<dyn Error>> {
        let mut pixels = vec![0u8; size.width as usize * size.height as usize * 3];
        match &self.0 {
            RendererKind::Dx11(dx) => {
                dx_result("read frame", unsafe {
                    f1t_dx11_read_rgb(dx.0.as_ptr(), pixels.as_mut_ptr(), size.width, size.height)
                })?;
            }
            RendererKind::Gl(gl) => {
                let gl = gl.renderer.gl_context();
                unsafe {
                    gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
                    gl.read_pixels(
                        0,
                        0,
                        size.width as i32,
                        size.height as i32,
                        glow::RGB,
                        glow::UNSIGNED_BYTE,
                        glow::PixelPackData::Slice(&mut pixels),
                    );
                    let error = gl.get_error();
                    if error != glow::NO_ERROR {
                        return Err(format!("OpenGL readback error {error:#x}").into());
                    }
                }
            }
        }
        let (colors, _) = pixels.as_chunks::<3>();
        if colors.iter().all(|rgb| *rgb == colors[0]) {
            return Err("Blank synthetic frame".into());
        }
        let mut out = std::io::BufWriter::new(std::fs::File::create(path)?);
        write!(out, "P6\n{} {}\n255\n", size.width, size.height)?;
        if matches!(self.0, RendererKind::Gl(_)) {
            for row in pixels.chunks_exact(size.width as usize * 3).rev() {
                out.write_all(row)?;
            }
        } else {
            out.write_all(&pixels)?;
        }
        out.flush()?;
        Ok(())
    }
}
