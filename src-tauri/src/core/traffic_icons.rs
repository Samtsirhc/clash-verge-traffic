use base64::{Engine as _, engine::general_purpose::STANDARD};
use sha2::{Digest as _, Sha256};
use std::{fs, mem::size_of, path::Path, ptr};
use windows_sys::Win32::{
    Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC,
        DeleteObject, GdiFlush, SelectObject,
    },
    UI::{
        Shell::SHDefExtractIconW,
        WindowsAndMessaging::{DI_NORMAL, DestroyIcon, DrawIconEx, HICON},
    },
};

const SIZE: i32 = 64;

pub fn load(path: &str, cache: &Path) -> Option<String> {
    let normalized = path.replace('/', "\\");
    let bytes = normalized.as_bytes();
    // Only recorded local executables are eligible; shell extraction must not visit a network path.
    if bytes.len() < 4
        || !bytes[0].is_ascii_alphabetic()
        || &bytes[1..3] != b":\\"
        || normalized.contains('\0')
        || !normalized.to_ascii_lowercase().ends_with(".exe")
    {
        return None;
    }
    let key =
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(normalized.to_lowercase().as_bytes()));
    let cached = cache.join(format!("{key}.png"));
    let modified = fs::metadata(&normalized).and_then(|m| m.modified()).ok();
    let cached_modified = fs::metadata(&cached).and_then(|m| m.modified()).ok();
    if cached_modified.is_some()
        && (modified.is_none() || cached_modified >= modified)
        && let Ok(png) = fs::read(&cached)
    {
        return Some(format!("data:image/png;base64,{}", STANDARD.encode(png)));
    }
    let png = extract(&normalized)?;
    if fs::create_dir_all(cache).is_ok() {
        let _ = fs::write(cached, &png);
    }
    Some(format!("data:image/png;base64,{}", STANDARD.encode(png)))
}

fn extract(path: &str) -> Option<Vec<u8>> {
    let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
    let mut icon = ptr::null_mut();
    let result = unsafe { SHDefExtractIconW(wide.as_ptr(), 0, 0, &mut icon, ptr::null_mut(), SIZE as u32) };
    if icon.is_null() {
        return None;
    }
    scopeguard::defer! { unsafe { DestroyIcon(icon); } }
    if result != 0 {
        return None;
    }
    let black = render(icon, 0)?;
    let white = render(icon, 255)?;
    let mut rgba = Vec::with_capacity(black.len());
    // Recover straight alpha from two backgrounds, including icons that use a legacy AND mask.
    for (b, w) in black.as_chunks::<4>().0.iter().zip(white.as_chunks::<4>().0) {
        let alpha = 255 - (0..3).map(|i| w[i].saturating_sub(b[i])).max().unwrap_or(255);
        for i in [2, 1, 0] {
            rgba.push(if alpha == 0 {
                0
            } else {
                (u32::from(b[i]) * 255 / u32::from(alpha)).min(255) as u8
            });
        }
        rgba.push(alpha);
    }
    let mut output = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut output, SIZE as u32, SIZE as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(&rgba).ok()?;
    }
    Some(output)
}

fn render(icon: HICON, background: u8) -> Option<Vec<u8>> {
    unsafe {
        let dc = CreateCompatibleDC(ptr::null_mut());
        if dc.is_null() {
            return None;
        }
        scopeguard::defer! { DeleteDC(dc); }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: SIZE,
                biHeight: -SIZE,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = ptr::null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
        if bitmap.is_null() {
            return None;
        }
        scopeguard::defer! { DeleteObject(bitmap); }
        if bits.is_null() {
            return None;
        }
        let previous = SelectObject(dc, bitmap);
        if previous.is_null() || previous as isize == -1 {
            return None;
        }
        scopeguard::defer! { SelectObject(dc, previous); }
        let len = (SIZE * SIZE * 4) as usize;
        ptr::write_bytes(bits.cast::<u8>(), background, len);
        if DrawIconEx(dc, 0, 0, icon, SIZE, SIZE, 0, ptr::null_mut(), DI_NORMAL) == 0 {
            return None;
        }
        GdiFlush();
        Some(std::slice::from_raw_parts(bits.cast::<u8>(), len).to_vec())
    }
}
