use imgui::{internal::RawCast, sys};
use std::{
    collections::hash_map::DefaultHasher,
    ffi::c_void,
    fs::{self, File},
    hash::{Hash, Hasher},
    io::{self, Read, Write},
    mem::size_of,
    path::{Path, PathBuf},
    ptr::{self, NonNull},
    slice,
};

const PRIMARY_FONT: &str = "segoeui.ttf";
pub const SIZE: f32 = 16.;
const FALLBACK_FONTS: [&str; 7] = [
    "seguiemj.ttf",
    "segoeuib.ttf",
    "malgunbd.ttf",
    "YuGothB.ttc",
    "simsun.ttc",
    "msjh.ttc",
    "seguisym.ttf",
];

const MAGIC: &[u8; 8] = b"F1ATLAS3";
const GLYPH_SIZE: usize = size_of::<sys::ImFontGlyph>();
const _: () = assert!(GLYPH_SIZE == 40);
const HEADER_SIZE: usize = 8 + 8 + 11 * 4;

fn font_directory() -> PathBuf {
    std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| "C:/Windows".into())
        .join("Fonts")
}

const DENSE_RANGES: &[u32] = &[32, 126, 160, 0x17f, 0];
const FALLBACK_RANGES: &[u32] = &[1, 31, 127, 159, 0x180, 0x1ffff, 0];

pub fn build(context: &mut imgui::Context) -> Result<(), &'static str> {
    let directory = font_directory();
    let atlas = context.fonts();
    let primary = std::fs::read(directory.join(PRIMARY_FONT)).ok();
    let dense = primary.as_ref().is_some_and(|data| !data.is_empty());
    let config = imgui::FontConfig {
        size_pixels: SIZE,
        oversample_h: 1,
        oversample_v: 1,
        ..Default::default()
    };
    let source = match primary.as_deref().filter(|data| !data.is_empty()) {
        Some(data) => imgui::FontSource::TtfData {
            data,
            size_pixels: SIZE * 2.,
            config: Some(imgui::FontConfig {
                glyph_ranges: imgui::FontGlyphRanges::from_slice(DENSE_RANGES),
                ..config
            }),
        },
        None => imgui::FontSource::DefaultFontData {
            config: Some(config),
        },
    };
    atlas.add_font(&[source]);
    static RANGES: [u32; 3] = [1, 0x1ffff, 0];
    let ranges = if dense { FALLBACK_RANGES } else { &RANGES };
    // The atlas owns the fallback font bytes. Load each file straight into it when possible.
    let config = unsafe {
        let raw = sys::ImFontConfig_ImFontConfig();
        let mut config = *raw
            .as_ref()
            .ok_or("Could not prepare fallback font configuration")?;
        sys::ImFontConfig_destroy(raw);
        config.MergeMode = true;
        config.OversampleH = 1;
        config.OversampleV = 1;
        config.FontBuilderFlags = 1 << 8; // ImGuiFreeTypeBuilderFlags_LoadColor
        config
    };
    for name in FALLBACK_FONTS {
        let path = directory.join(name);
        if !path.is_file() {
            continue;
        }
        if let Some(path) = path.to_str().filter(|path| path.is_ascii())
            && let Ok(path) = std::ffi::CString::new(path)
        {
            unsafe {
                sys::ImFontAtlas_AddFontFromFileTTF(
                    atlas.raw_mut(),
                    path.as_ptr(),
                    SIZE,
                    &config,
                    ranges.as_ptr(),
                );
            }
        } else if let Ok(bytes) = std::fs::read(path)
            && let Ok(size) = i32::try_from(bytes.len())
            && size > 0
        {
            unsafe {
                let data = sys::igMemAlloc(bytes.len());
                if !data.is_null() {
                    std::ptr::copy_nonoverlapping(bytes.as_ptr(), data.cast::<u8>(), bytes.len());
                    sys::ImFontAtlas_AddFontFromMemoryTTF(
                        atlas.raw_mut(),
                        data,
                        size,
                        SIZE,
                        &config,
                        ranges.as_ptr(),
                    );
                }
            }
        }
    }
    if dense {
        normalize_text(atlas)?;
    }
    Ok(())
}

// Rasterize the common UI alphabet at 2x for high-DPI displays, keeping
// the large fallback set at 1x. Both share the same logical baseline.
fn normalize_text(atlas: &mut imgui::FontAtlas) -> Result<(), &'static str> {
    // SAFETY: the atlas belongs exclusively to this context, before upload or
    // the first frame. Build finalizes a single merged font. We adjust metrics
    // in place before rebuilding the index, without retaining any pointers.
    unsafe {
        let raw = atlas.raw_mut();
        if !sys::ImFontAtlas_Build(raw) || raw.Fonts.Size != 1 || raw.Fonts.Data.is_null() {
            return Err("Could not build the merged font atlas");
        }
        let font = (*raw.Fonts.Data).as_mut().ok_or("Missing merged font")?;
        if font.Glyphs.Size <= 0 || font.Glyphs.Data.is_null() {
            return Err("Empty font atlas");
        }
        let original = font.Ascent;
        font.FontSize = SIZE;
        font.Ascent *= 0.5;
        font.Descent *= 0.5;
        for glyph in slice::from_raw_parts_mut(font.Glyphs.Data, font.Glyphs.Size as usize) {
            if dense_codepoint(glyph.Codepoint()) {
                glyph.AdvanceX *= 0.5;
                glyph.X0 *= 0.5;
                glyph.X1 *= 0.5;
                glyph.Y0 *= 0.5;
                glyph.Y1 *= 0.5;
            } else {
                glyph.Y0 -= original - font.Ascent;
                glyph.Y1 -= original - font.Ascent;
            }
        }
        sys::ImFont_BuildLookupTable(font);
    }
    Ok(())
}

fn dense_codepoint(code: u32) -> bool {
    matches!(code, 32..=126 | 160..=0x17f)
}

pub struct Cache {
    path: PathBuf,
    signature: u64,
}

impl Cache {
    pub fn new() -> Option<Self> {
        let path =
            PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("F1tRust/font-atlas-v1.bin");
        let mut signature = DefaultHasher::new();
        // A new executable can change the font builder or atlas ABI even at the same version.
        let executable = std::env::current_exe().ok()?.metadata().ok()?;
        executable.len().hash(&mut signature);
        executable.modified().ok()?.hash(&mut signature);
        let directory = font_directory();
        SIZE.to_bits().hash(&mut signature);
        for name in std::iter::once(PRIMARY_FONT).chain(FALLBACK_FONTS) {
            name.hash(&mut signature);
            match directory.join(name).metadata() {
                Ok(metadata) => {
                    metadata.len().hash(&mut signature);
                    metadata.modified().ok()?.hash(&mut signature);
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => 0u64.hash(&mut signature),
                Err(_) => return None,
            }
        }
        Some(Self {
            path,
            signature: signature.finish(),
        })
    }

    pub fn load(&self, context: &mut imgui::Context) -> Option<()> {
        let mut file = File::open(&self.path).ok()?;
        let mut header = [0; HEADER_SIZE];
        file.read_exact(&mut header).ok()?;
        if &header[..8] != MAGIC || header[8..16] != self.signature.to_le_bytes() {
            return None;
        }
        let mut values = [0; 11];
        let (fields, _) = header[16..].as_chunks::<4>();
        for (value, &bytes) in values.iter_mut().zip(fields) {
            *value = u32::from_le_bytes(bytes);
        }
        let [
            width,
            height,
            count,
            ascent,
            descent,
            white_x,
            white_y,
            fallback,
            ellipsis,
            dot,
            stride,
        ] = values;
        if !(1..=8192).contains(&width)
            || !(1..=8192).contains(&height)
            || !(96..0xffff).contains(&count)
            || !matches!(stride, 1 | 4)
            || ![ascent, descent]
                .into_iter()
                .all(|v| f32::from_bits(v).abs() <= 64.)
            || ![white_x, white_y]
                .into_iter()
                .all(|v| (0. ..=1.).contains(&f32::from_bits(v)))
            || ![fallback, ellipsis, dot]
                .into_iter()
                .all(|v| v <= 0x1ffff || v == u32::MAX)
        {
            return None;
        }
        let pixels_len = width as usize * height as usize * stride as usize;
        let glyphs_len = count as usize * GLYPH_SIZE;
        if pixels_len > 64 * 1024 * 1024
            || file.metadata().ok()?.len() != (HEADER_SIZE + pixels_len + glyphs_len + 8) as u64
        {
            return None;
        }
        let glyphs = AtlasMemory::read(&mut file, glyphs_len)?;
        let pixels = AtlasMemory::read(&mut file, pixels_len)?;
        let mut checksum = [0; 8];
        file.read_exact(&mut checksum).ok()?;
        if checksum != digest(&header, glyphs.bytes(), pixels.bytes()).to_le_bytes() {
            return None;
        }
        // ImFontGlyph is an aligned bitfield followed by nine floats, with no pointers.
        let entries = unsafe {
            slice::from_raw_parts(
                glyphs.ptr.cast::<sys::ImFontGlyph>().as_ptr(),
                count as usize,
            )
        };
        if !entries.iter().all(|glyph| {
            glyph.Codepoint() <= 0x1ffff
                && (stride == 4 || glyph.Colored() == 0)
                && [glyph.AdvanceX, glyph.X0, glyph.Y0, glyph.X1, glyph.Y1]
                    .into_iter()
                    .all(|v| v.abs() <= 64.)
                && [glyph.U0, glyph.V0, glyph.U1, glyph.V1]
                    .into_iter()
                    .all(|v| (0. ..=1.).contains(&v))
        }) || ![32, 63, 126]
            .into_iter()
            .all(|code| entries.iter().any(|glyph| glyph.Codepoint() == code))
        {
            return None;
        }

        // Only mutate the atlas after the file is fully validated. This app uses OS cursors
        // and disables textured anti-aliasing lines, so only the white pixel UV is needed.
        unsafe {
            let atlas = context.fonts().raw_mut();
            let font = sys::ImFontAtlas_AddFontDefault(atlas, ptr::null()).as_mut()?;
            font.ContainerAtlas = atlas;
            font.FontSize = SIZE;
            font.Ascent = f32::from_bits(ascent);
            font.Descent = f32::from_bits(descent);
            font.FallbackChar = fallback;
            font.EllipsisChar = ellipsis;
            font.DotChar = dot;
            font.Glyphs = sys::ImVector_ImFontGlyph {
                Size: count as i32,
                Capacity: count as i32,
                Data: glyphs.into_raw().cast(),
            };
            sys::ImFont_BuildLookupTable(font);
            atlas.TexWidth = width as i32;
            atlas.TexHeight = height as i32;
            atlas.TexUvScale = sys::ImVec2 {
                x: 1. / width as f32,
                y: 1. / height as f32,
            };
            atlas.TexUvWhitePixel = sys::ImVec2 {
                x: f32::from_bits(white_x),
                y: f32::from_bits(white_y),
            };
            if stride == 4 {
                atlas.TexPixelsRGBA32 = pixels.into_raw().cast();
            } else {
                atlas.TexPixelsAlpha8 = pixels.into_raw().cast();
            }
            atlas.TexPixelsUseColors = stride == 4;
            atlas.TexReady = true;
        }
        Some(())
    }

    pub fn save(&self, context: &mut imgui::Context) -> io::Result<()> {
        let atlas = unsafe { context.fonts().raw() };
        if atlas.Fonts.Size != 1
            || (atlas.TexPixelsRGBA32.is_null() && atlas.TexPixelsAlpha8.is_null())
        {
            return Ok(());
        }
        let font = unsafe { &**atlas.Fonts.Data };
        let glyphs = unsafe {
            slice::from_raw_parts(
                font.Glyphs.Data.cast::<u8>(),
                font.Glyphs.Size as usize * GLYPH_SIZE,
            )
        };
        let texels = atlas.TexWidth as usize * atlas.TexHeight as usize;
        let stride = if atlas.TexPixelsUseColors { 4 } else { 1 };
        let coverage;
        let pixels = if stride == 1 && !atlas.TexPixelsAlpha8.is_null() {
            unsafe { slice::from_raw_parts(atlas.TexPixelsAlpha8, texels) }
        } else {
            let rgba =
                unsafe { slice::from_raw_parts(atlas.TexPixelsRGBA32.cast::<u8>(), texels * 4) };
            if stride == 4 {
                rgba
            } else {
                let (pixels, _) = rgba.as_chunks::<4>();
                coverage = pixels.iter().map(|pixel| pixel[3]).collect::<Vec<_>>();
                &coverage
            }
        };
        let mut header = [0; HEADER_SIZE];
        header[..8].copy_from_slice(MAGIC);
        header[8..16].copy_from_slice(&self.signature.to_le_bytes());
        let values = [
            atlas.TexWidth as u32,
            atlas.TexHeight as u32,
            font.Glyphs.Size as u32,
            font.Ascent.to_bits(),
            font.Descent.to_bits(),
            atlas.TexUvWhitePixel.x.to_bits(),
            atlas.TexUvWhitePixel.y.to_bits(),
            font.FallbackChar,
            font.EllipsisChar,
            font.DotChar,
            stride,
        ];
        let (fields, _) = header[16..].as_chunks_mut::<4>();
        for (bytes, value) in fields.iter_mut().zip(values) {
            bytes.copy_from_slice(&value.to_le_bytes());
        }
        let parent = self.path.parent().unwrap_or(Path::new("."));
        fs::create_dir_all(parent)?;
        let temporary = self
            .path
            .with_extension(format!("{}.tmp", std::process::id()));
        // Do not truncate or remove an existing temporary file, even if
        // Windows has reused a PID after a previous interrupted write.
        let mut file = File::create_new(&temporary)?;
        let result = (move || {
            file.write_all(&header)?;
            file.write_all(glyphs)?;
            file.write_all(pixels)?;
            file.write_all(&digest(&header, glyphs, pixels).to_le_bytes())?;
            drop(file);
            Ok::<(), io::Error>(())
        })()
        .and_then(|_| fs::rename(&temporary, &self.path));
        if result.is_err() {
            let _ = fs::remove_file(temporary);
        }
        result
    }
}

fn digest(header: &[u8], glyphs: &[u8], pixels: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    hasher.write(header);
    hasher.write(glyphs);
    hasher.write(pixels);
    hasher.finish()
}

struct AtlasMemory {
    ptr: NonNull<c_void>,
    len: usize,
}

impl AtlasMemory {
    fn read(file: &mut File, len: usize) -> Option<Self> {
        let ptr = NonNull::new(unsafe { sys::igMemAlloc(len) })?;
        let buffer = Self { ptr, len };
        unsafe {
            ptr::write_bytes(ptr.as_ptr().cast::<u8>(), 0, len);
            file.read_exact(slice::from_raw_parts_mut(ptr.as_ptr().cast::<u8>(), len))
                .ok()?;
        }
        Some(buffer)
    }

    fn bytes(&self) -> &[u8] {
        unsafe { slice::from_raw_parts(self.ptr.as_ptr().cast::<u8>(), self.len) }
    }

    fn into_raw(self) -> *mut c_void {
        let ptr = self.ptr.as_ptr();
        std::mem::forget(self);
        ptr
    }
}

impl Drop for AtlasMemory {
    fn drop(&mut self) {
        unsafe { sys::igMemFree(self.ptr.as_ptr()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dense_and_fallback_ranges_cover_the_original_repertoire_exactly_once() {
        let includes = |ranges: &[u32], code| {
            let (pairs, sentinel) = ranges.as_chunks::<2>();
            assert_eq!(sentinel, &[0]);
            pairs.iter().any(|pair| (pair[0]..=pair[1]).contains(&code))
        };
        for code in 1..=0x1ffff {
            assert_eq!(dense_codepoint(code), includes(DENSE_RANGES, code));
            assert_ne!(dense_codepoint(code), includes(FALLBACK_RANGES, code));
        }
        assert!(dense_codepoint('ğ' as u32) && dense_codepoint('İ' as u32));
    }

    #[test]
    fn font_cache_round_trip_preserves_metrics_and_never_adopts_a_stale_temp_file() {
        let _guard = crate::graphics::TEST_CONTEXT.lock().unwrap();
        let dir = crate::test_dir::TestDir::new();
        let cache = Cache {
            path: dir.join("atlas.bin"),
            signature: 123,
        };
        let mut context = imgui::Context::create();
        context.set_ini_filename(None);
        build(&mut context).unwrap();
        context.fonts().build_alpha8_texture();
        let measure = |context: &mut imgui::Context| {
            context.io_mut().display_size = [765., 500.];
            let size = context
                .frame()
                .calc_text_size("Draft & Counter · İstanbul · 123");
            context.render();
            size
        };
        let built = measure(&mut context);
        assert_eq!(built[1], SIZE);
        cache.save(&mut context).unwrap();
        let saved = fs::read(&cache.path).unwrap();
        let stale = cache
            .path
            .with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&stale, b"preserve me").unwrap();
        assert_eq!(
            cache.save(&mut context).unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read(&stale).unwrap(), b"preserve me");
        assert_eq!(fs::read(&cache.path).unwrap(), saved);
        drop(context);
        let mut restored = imgui::Context::create();
        restored.set_ini_filename(None);
        cache.load(&mut restored).unwrap();
        assert_eq!(measure(&mut restored), built);
        drop(restored);
        let mut corrupt = saved;
        *corrupt.last_mut().unwrap() ^= 1;
        fs::write(&cache.path, corrupt).unwrap();
        let mut empty = imgui::Context::create();
        empty.set_ini_filename(None);
        assert!(cache.load(&mut empty).is_none());
        // SAFETY: checking the size does not form a slice from an empty vector.
        assert_eq!(unsafe { empty.fonts().raw().Fonts.Size }, 0);
    }
}
