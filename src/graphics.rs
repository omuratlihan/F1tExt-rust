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
    fn f1t_dx11_create(window: *mut c_void, out: *mut *mut c_void) -> i32;
    fn f1t_dx11_upload(dx: *mut c_void) -> i32;
    fn f1t_dx11_destroy(dx: *mut c_void);
    fn f1t_dx11_resize(dx: *mut c_void, width: u32, height: u32) -> i32;
    fn f1t_dx11_draw(dx: *mut c_void);
    fn f1t_dx11_present(dx: *mut c_void) -> i32;
    fn f1t_dx11_read_rgb(dx: *mut c_void, output: *mut u8, width: u32, height: u32) -> i32;
}

struct Dx11(NonNull<c_void>);

impl Dx11 {
    fn new(window: &Window) -> Result<Self, Box<dyn Error>> {
        let RawWindowHandle::Win32(handle) = window.window_handle()?.as_raw() else {
            return Err("Expected a Windows window".into());
        };
        let mut dx = std::ptr::null_mut();
        dx_result("create device", unsafe {
            f1t_dx11_create(handle.hwnd.get() as *mut c_void, &mut dx)
        })?;
        Ok(Self(NonNull::new(dx).ok_or("Missing Direct3D device")?))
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
        window: &Window,
        config: Config,
        imgui: &mut imgui::Context,
        cache: Option<&Cache>,
    ) -> Result<Self, Box<dyn Error>> {
        let handle = window.window_handle()?.as_raw();
        let display = config.display();
        let attrs = ContextAttributesBuilder::new().build(Some(handle));
        let context = unsafe { display.create_context(&config, &attrs)? };
        let size = window.inner_size();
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
        let built = prepare_fonts(imgui, cache);
        let renderer = AutoRenderer::new(gl, imgui)?;
        if built && let Some(cache) = cache {
            let _ = cache.save(imgui);
        }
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

pub struct Graphics {
    // The renderer's native shutdown still needs the ImGui context and the window.
    renderer: Renderer,
    imgui: imgui::Context,
    window: Window,
}

impl Graphics {
    #[allow(deprecated)] // The current app creates its window before entering the loop.
    pub fn new<T>(
        event_loop: &EventLoop<T>,
        attributes: WindowAttributes,
        opengl: bool,
        font_cache: bool,
    ) -> Result<Self, Box<dyn Error>> {
        let mut imgui = imgui::Context::create();
        imgui.set_ini_filename(None);
        crate::ui::theme(imgui.style_mut());
        imgui
            .fonts()
            .flags
            .insert(imgui::FontAtlasFlags::NO_POWER_OF_TWO_HEIGHT);
        let cache = font_cache.then(Cache::new).flatten();
        if !opengl {
            let window = event_loop.create_window(attributes.clone())?;
            let init = (|| -> Result<Dx11, Box<dyn Error>> {
                let dx = Dx11::new(&window)?;
                let built = prepare_fonts(&mut imgui, cache.as_ref());
                dx_result("upload font atlas", unsafe {
                    f1t_dx11_upload(dx.0.as_ptr())
                })?;
                if built && let Some(cache) = &cache {
                    let _ = cache.save(&mut imgui);
                }
                Ok(dx)
            })();
            match init {
                Ok(dx) => return Ok(Self::finish(RendererKind::Dx11(dx), imgui, window)),
                Err(error) => eprintln!("{error}. Trying OpenGL."),
            }
        }

        let (window, config) = glutin_winit::DisplayBuilder::new()
            .with_window_attributes(Some(attributes))
            .build(event_loop, ConfigTemplateBuilder::new(), |mut configs| {
                configs.next().expect("No GL configuration")
            })?;
        let window = window.ok_or("Window unavailable")?;
        let gl = Gl::new(&window, config, &mut imgui, cache.as_ref())?;
        Ok(Self::finish(RendererKind::Gl(Box::new(gl)), imgui, window))
    }

    fn finish(renderer: RendererKind, mut imgui: imgui::Context, window: Window) -> Self {
        if let Ok(handle) = window.window_handle()
            && let RawWindowHandle::Win32(handle) = handle.as_raw()
        {
            imgui.set_clipboard_backend(crate::clipboard::WindowsClipboard(
                handle.hwnd.get() as *mut c_void
            ));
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

    pub fn parts(&mut self) -> (&mut Renderer, &mut imgui::Context, &Window) {
        (&mut self.renderer, &mut self.imgui, &self.window)
    }
}

fn prepare_fonts(imgui: &mut imgui::Context, cache: Option<&Cache>) -> bool {
    if !imgui.fonts().fonts().is_empty() {
        return false;
    }
    if cache.and_then(|cache| cache.load(imgui)).is_some() {
        println!("Font atlas: cached");
        return false;
    }
    println!("Font atlas: built");
    crate::add_fonts(imgui);
    true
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
                gl.renderer.render(data)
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
        let mut out = std::io::BufWriter::new(std::fs::File::create(path)?);
        write!(out, "P6\n{} {}\n255\n", size.width, size.height)?;
        match &self.0 {
            RendererKind::Dx11(dx) => {
                dx_result("read frame", unsafe {
                    f1t_dx11_read_rgb(dx.0.as_ptr(), pixels.as_mut_ptr(), size.width, size.height)
                })?;
                out.write_all(&pixels)?;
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
                }
                for row in pixels.chunks_exact(size.width as usize * 3).rev() {
                    out.write_all(row)?;
                }
            }
        }
        out.flush()?;
        Ok(())
    }
}
