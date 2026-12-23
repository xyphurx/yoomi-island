use crate::renderer::{Palette, Rgba};
use std::mem::size_of;
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
};

/// Samples 3 tiny screen strips just outside the active capsule (left 20x6, right 20x6, below 32x6)
/// into a single 72x6 compatible bitmap via Win32 GDI, guaranteeing zero GDI handle leaks.
pub fn sample_backdrop_rgb(
    win_x: i32,
    win_y: i32,
    scale: f32,
    capsule_left_logical: f32,
    capsule_top_logical: f32,
    capsule_w_logical: f32,
    capsule_h_logical: f32,
) -> Option<[u8; 3]> {
    const STRIP_H: i32 = 6;
    const S1_W: i32 = 20;
    const S2_W: i32 = 20;
    const S3_W: i32 = 32;
    const ATLAS_W: i32 = S1_W + S2_W + S3_W; // 72

    let strips = [
        (
            win_x + ((capsule_left_logical - 30.0) * scale).round() as i32,
            win_y + ((capsule_top_logical + 10.0) * scale).round() as i32,
            S1_W,
        ),
        (
            win_x + ((capsule_left_logical + capsule_w_logical + 10.0) * scale).round() as i32,
            win_y + ((capsule_top_logical + 10.0) * scale).round() as i32,
            S2_W,
        ),
        (
            win_x + ((capsule_left_logical + capsule_w_logical * 0.5 - 16.0) * scale).round() as i32,
            win_y + ((capsule_top_logical + capsule_h_logical + 8.0) * scale).round() as i32,
            S3_W,
        ),
    ];

    unsafe {
        let screen_dc = GetDC(None);
        if screen_dc.0.is_null() {
            return None;
        }
        let mem_dc = CreateCompatibleDC(screen_dc);
        if mem_dc.0.is_null() {
            ReleaseDC(None, screen_dc);
            return None;
        }
        let bmp = CreateCompatibleBitmap(screen_dc, ATLAS_W, STRIP_H);
        if bmp.0.is_null() {
            let _ = DeleteDC(mem_dc);
            ReleaseDC(None, screen_dc);
            return None;
        }

        let old_obj = SelectObject(mem_dc, bmp);
        let mut packed_w = 0i32;
        for (sx, sy, sw) in strips {
            let cx = sx.max(0);
            let cy = sy.max(0);
            if BitBlt(mem_dc, packed_w, 0, sw, STRIP_H, screen_dc, cx, cy, SRCCOPY).is_ok() {
                packed_w += sw;
            }
        }
        SelectObject(mem_dc, old_obj);

        let mut result = None;
        if packed_w > 0 {
            let mut bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: ATLAS_W,
                    biHeight: -STRIP_H,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                bmiColors: [Default::default()],
            };
            let mut buf = vec![0u8; (ATLAS_W * STRIP_H * 4) as usize];
            let lines = GetDIBits(
                mem_dc,
                bmp,
                0,
                STRIP_H as u32,
                Some(buf.as_mut_ptr() as *mut _),
                &mut bmi,
                DIB_RGB_COLORS,
            );
            if lines > 0 {
                let mut sum_r = 0u64;
                let mut sum_g = 0u64;
                let mut sum_b = 0u64;
                let mut count = 0u64;
                for y in 0..STRIP_H {
                    for x in 0..packed_w {
                        let idx = ((y * ATLAS_W + x) * 4) as usize;
                        sum_b += buf[idx] as u64;
                        sum_g += buf[idx + 1] as u64;
                        sum_r += buf[idx + 2] as u64;
                        count += 1;
                    }
                }
                if count > 0 {
                    result = Some([
                        (sum_r / count) as u8,
                        (sum_g / count) as u8,
                        (sum_b / count) as u8,
                    ]);
                }
            }
        }

        let _ = DeleteObject(bmp);
        let _ = DeleteDC(mem_dc);
        ReleaseDC(None, screen_dc);
        result
    }
}

pub fn smooth_ema(prev: Option<[f32; 3]>, sample: [u8; 3]) -> [f32; 3] {
    match prev {
        Some(p) => [
            0.42 * sample[0] as f32 + 0.58 * p[0],
            0.42 * sample[1] as f32 + 0.58 * p[1],
            0.42 * sample[2] as f32 + 0.58 * p[2],
        ],
        None => [sample[0] as f32, sample[1] as f32, sample[2] as f32],
    }
}

pub fn color_diff_exceeds(a: [u8; 3], b: [u8; 3], threshold: i16) -> bool {
    (a[0] as i16 - b[0] as i16).abs() >= threshold
        || (a[1] as i16 - b[1] as i16).abs() >= threshold
        || (a[2] as i16 - b[2] as i16).abs() >= threshold
}

fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (f32, f32, f32) {
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;
    let max_c = rf.max(gf).max(bf);
    let min_c = rf.min(gf).min(bf);
    let l = (max_c + min_c) * 0.5;
    let d = max_c - min_c;
    if d < 1e-5 {
        return (0.0, 0.0, l);
    }
    let s = if l > 0.5 {
        d / (2.0 - max_c - min_c)
    } else {
        d / (max_c + min_c)
    };
    let h = if (max_c - rf).abs() < 1e-5 {
        ((gf - bf) / d + if gf < bf { 6.0 } else { 0.0 }) * 60.0
    } else if (max_c - gf).abs() < 1e-5 {
        ((bf - rf) / d + 2.0) * 60.0
    } else {
        ((rf - gf) / d + 4.0) * 60.0
    };
    (h, s, l)
}

/// Harmonically blends sampled desktop backdrop color into a calm translucent palette
/// matching Yoomi Island's Chameleon visual identity.
pub fn compute_chameleon_palette(r: u8, g: u8, b: u8) -> Palette {
    let (h, s, l) = rgb_to_hsl(r, g, b);

    // Near-white / bright neutral backdrop -> icy blue-white glass matching Tauri v4
    if l >= 0.72 && s < 0.24 {
        return Palette::light();
    }

    // Forest green / mint wallpaper -> misty cyan-blue glass
    if (68.0..=178.0).contains(&h) && s >= 0.12 {
        if l >= 0.50 {
            return Palette {
                bg_top: Rgba::new(0.88, 0.97, 0.97, 0.88),
                bg_bottom: Rgba::new(0.79, 0.93, 0.94, 0.86),
                rim_top: Rgba::new(1.0, 1.0, 1.0, 0.84),
                border: Rgba::new(0.16, 0.58, 0.66, 0.34),
                shadow: Rgba::new(0.04, 0.18, 0.22, 0.18),
                eye: Rgba::new(0.06, 0.46, 0.58, 1.0),
                mouth: Rgba::new(0.05, 0.20, 0.26, 0.92),
                cheek: Rgba::new(1.0, 0.54, 0.66, 0.48),
                text: Rgba::new(0.06, 0.18, 0.22, 0.96),
            };
        }
        return Palette {
            bg_top: Rgba::new(0.12, 0.26, 0.30, 0.88),
            bg_bottom: Rgba::new(0.07, 0.17, 0.20, 0.90),
            rim_top: Rgba::new(0.72, 0.96, 0.95, 0.26),
            border: Rgba::new(0.42, 0.84, 0.86, 0.30),
            shadow: Rgba::new(0.02, 0.08, 0.10, 0.34),
            eye: Rgba::new(0.46, 0.94, 0.92, 1.0),
            mouth: Rgba::new(0.76, 0.98, 0.96, 0.92),
            cheek: Rgba::new(1.0, 0.58, 0.70, 0.56),
            text: Rgba::new(0.92, 0.99, 0.99, 0.96),
        };
    }

    // General light or dark backdrop -> harmonic cool cyan-blue tint
    let rf = r as f32 / 255.0;
    let gf = g as f32 / 255.0;
    let bf = b as f32 / 255.0;

    if l >= 0.58 {
        Palette {
            bg_top: Rgba::new(rf * 0.18 + 0.79, gf * 0.18 + 0.81, bf * 0.18 + 0.82, 0.91),
            bg_bottom: Rgba::new(rf * 0.22 + 0.71, gf * 0.22 + 0.75, bf * 0.22 + 0.79, 0.89),
            rim_top: Rgba::new(1.0, 1.0, 1.0, 0.88),
            border: Rgba::new(0.26, 0.54, 0.88, 0.30),
            shadow: Rgba::new(0.08, 0.18, 0.36, 0.16),
            eye: Rgba::new(0.169, 0.490, 0.914, 1.0),
            mouth: Rgba::new(0.075, 0.176, 0.306, 0.92),
            cheek: Rgba::new(1.0, 0.52, 0.66, 0.48),
            text: Rgba::new(0.08, 0.14, 0.24, 0.96),
        }
    } else {
        Palette {
            bg_top: Rgba::new(rf * 0.22 + 0.09, gf * 0.22 + 0.14, bf * 0.22 + 0.22, 0.90),
            bg_bottom: Rgba::new(rf * 0.24 + 0.05, gf * 0.24 + 0.08, bf * 0.24 + 0.14, 0.92),
            rim_top: Rgba::new(0.80, 0.92, 1.0, 0.26),
            border: Rgba::new(0.54, 0.80, 1.0, 0.26),
            shadow: Rgba::new(0.0, 0.02, 0.06, 0.34),
            eye: Rgba::new(0.52, 0.88, 1.0, 1.0),
            mouth: Rgba::new(0.76, 0.92, 1.0, 0.92),
            cheek: Rgba::new(1.0, 0.58, 0.70, 0.56),
            text: Rgba::new(0.94, 0.97, 1.0, 0.96),
        }
    }
}
