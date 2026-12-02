//! Procedural icon artwork (no external image files). Shared with build.rs.
#![allow(dead_code)]

type Rgb = [u8; 3];

fn rounded_rect_cov(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> bool {
    if px < x0 || px > x1 || py < y0 || py > y1 {
        return false;
    }
    let cx = px.clamp(x0 + r, x1 - r);
    let cy = py.clamp(y0 + r, y1 - r);
    let (dx, dy) = (px - cx, py - cy);
    dx * dx + dy * dy <= r * r
}

/// Render using 4x4 supersampling. `shade` returns Some(rgba) for a sample in unit space [0,1].
fn render(size: u32, shade: impl Fn(f32, f32) -> Option<[f32; 4]>) -> Vec<u8> {
    const SS: u32 = 4;
    let mut out = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let mut acc = [0f32; 4];
            for sy in 0..SS {
                for sx in 0..SS {
                    let u = (x as f32 + (sx as f32 + 0.5) / SS as f32) / size as f32;
                    let v = (y as f32 + (sy as f32 + 0.5) / SS as f32) / size as f32;
                    if let Some(c) = shade(u, v) {
                        // premultiplied accumulation
                        acc[0] += c[0] * c[3];
                        acc[1] += c[1] * c[3];
                        acc[2] += c[2] * c[3];
                        acc[3] += c[3];
                    }
                }
            }
            let n = (SS * SS) as f32;
            let a = acc[3] / n;
            let i = ((y * size + x) * 4) as usize;
            if a > 0.0 {
                out[i] = (acc[0] / acc[3] * 255.0) as u8;
                out[i + 1] = (acc[1] / acc[3] * 255.0) as u8;
                out[i + 2] = (acc[2] / acc[3] * 255.0) as u8;
                out[i + 3] = (a * 255.0).round() as u8;
            }
        }
    }
    out
}

fn mix(a: Rgb, b: Rgb, t: f32) -> [f32; 3] {
    let f = |i: usize| (a[i] as f32 * (1.0 - t) + b[i] as f32 * t) / 255.0;
    [f(0), f(1), f(2)]
}

/// Application icon: teal tile with a white memory module.
pub fn app_icon_rgba(size: u32) -> Vec<u8> {
    render(size, |u, v| {
        if !rounded_rect_cov(u, v, 0.03, 0.03, 0.97, 0.97, 0.2) {
            return None;
        }
        // module body
        let in_body = rounded_rect_cov(u, v, 0.14, 0.30, 0.86, 0.66, 0.05);
        if in_body {
            // chips
            for k in 0..3 {
                let x0 = 0.21 + k as f32 * 0.21;
                if rounded_rect_cov(u, v, x0, 0.37, x0 + 0.15, 0.55, 0.02) {
                    let c = mix([14, 116, 144], [8, 80, 100], 0.5);
                    return Some([c[0], c[1], c[2], 1.0]);
                }
            }
            return Some([1.0, 1.0, 1.0, 1.0]);
        }
        // pins
        if (0.69..=0.78).contains(&v) && (0.18..=0.82).contains(&u) {
            let t = ((u - 0.18) / 0.08).fract();
            if t < 0.55 {
                return Some([1.0, 1.0, 1.0, 0.92]);
            }
        }
        let c = mix([45, 212, 191], [14, 116, 144], (u + v) * 0.5);
        Some([c[0], c[1], c[2], 1.0])
    })
}

// 3x5 digit font, rows top->bottom, 3 bits each (MSB = left).
const DIGITS: [[u8; 5]; 10] = [
    [0b111, 0b101, 0b101, 0b101, 0b111],
    [0b010, 0b110, 0b010, 0b010, 0b111],
    [0b111, 0b001, 0b111, 0b100, 0b111],
    [0b111, 0b001, 0b111, 0b001, 0b111],
    [0b101, 0b101, 0b111, 0b001, 0b001],
    [0b111, 0b100, 0b111, 0b001, 0b111],
    [0b111, 0b100, 0b111, 0b101, 0b111],
    [0b111, 0b001, 0b010, 0b010, 0b010],
    [0b111, 0b101, 0b111, 0b101, 0b111],
    [0b111, 0b101, 0b111, 0b001, 0b111],
];

/// Tray icon showing a percentage (0-99) on a colored tile. Pixel-crisp (no AA on text).
pub fn usage_icon_rgba(size: u32, percent: u32, bg: Rgb, fg: Rgb) -> Vec<u8> {
    let mut out = render(size, |u, v| {
        if rounded_rect_cov(u, v, 0.0, 0.0, 1.0, 1.0, 0.18) {
            Some([bg[0] as f32 / 255.0, bg[1] as f32 / 255.0, bg[2] as f32 / 255.0, 1.0])
        } else {
            None
        }
    });
    let p = percent.min(99);
    let digits = [p / 10, p % 10];
    // scale so two 3-wide digits + 1 gap fit: width = 7*scale
    let scale = (size / 8).max(1);
    let w = 7 * scale;
    let h = 5 * scale;
    let ox = (size.saturating_sub(w)) / 2;
    let oy = (size.saturating_sub(h)) / 2;
    for (d_i, d) in digits.iter().enumerate() {
        let glyph = DIGITS[*d as usize];
        let gx = ox + d_i as u32 * 4 * scale;
        for (row, bits) in glyph.iter().enumerate() {
            for col in 0..3u32 {
                if bits & (0b100 >> col) != 0 {
                    for yy in 0..scale {
                        for xx in 0..scale {
                            let x = gx + col * scale + xx;
                            let y = oy + row as u32 * scale + yy;
                            if x < size && y < size {
                                let i = ((y * size + x) * 4) as usize;
                                out[i..i + 4].copy_from_slice(&[fg[0], fg[1], fg[2], 255]);
                            }
                        }
                    }
                }
            }
        }
    }
    out
}
