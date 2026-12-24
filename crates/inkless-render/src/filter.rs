//! Pure-Rust SVG `<filter>` engine (`feGaussianBlur`, `feOffset`, `feDropShadow`,
//! `feColorMatrix`, `feFlood`, `feMerge`, `feComposite`).

use std::collections::HashMap;

use inkless_svg::{Color, FilterDef, FilterPrimitive};

use crate::canvas::Pixmap;

/// Estimates the pixel padding margin required around an element's rendered bounding box
/// so blurs, offsets, and drop shadows are not clipped at buffer edges.
pub fn filter_margin_px(filter: &FilterDef, scale_x: f64, scale_y: f64) -> (u32, u32) {
    let sx = scale_x.abs().max(1e-3);
    let sy = scale_y.abs().max(1e-3);
    let mut mx: f64 = 0.0;
    let mut my: f64 = 0.0;

    for prim in &filter.primitives {
        match prim {
            FilterPrimitive::GaussianBlur {
                std_dev_x,
                std_dev_y,
                ..
            } => {
                mx += (std_dev_x.abs() * sx * 3.0).ceil();
                my += (std_dev_y.abs() * sy * 3.0).ceil();
            }
            FilterPrimitive::Offset { dx, dy, .. } => {
                mx += (dx.abs() * sx).ceil();
                my += (dy.abs() * sy).ceil();
            }
            FilterPrimitive::DropShadow {
                dx, dy, std_dev, ..
            } => {
                mx += (dx.abs() * sx + std_dev.abs() * sx * 3.0).ceil();
                my += (dy.abs() * sy + std_dev.abs() * sy * 3.0).ceil();
            }
            _ => {}
        }
    }

    let pad_x = ((mx as u32) + 4).min(256);
    let pad_y = ((my as u32) + 4).min(256);
    (pad_x, pad_y)
}

/// Evaluates an SVG [`FilterDef`] graph on `source` using viewport scale `(scale_x, scale_y)`.
pub fn apply_filter(source: &Pixmap, filter: &FilterDef, scale_x: f64, scale_y: f64) -> Pixmap {
    if source.is_empty() || filter.primitives.is_empty() {
        return source.clone();
    }

    let sx = scale_x.abs().max(1e-6);
    let sy = scale_y.abs().max(1e-6);

    let mut buffers: HashMap<String, Pixmap> = HashMap::new();
    let mut last_result = source.clone();

    for prim in &filter.primitives {
        let (out, result_name) = match prim {
            FilterPrimitive::GaussianBlur {
                std_dev_x,
                std_dev_y,
                input,
                result,
            } => {
                let src = resolve_input(input, &buffers, source, &last_result);
                let blurred = gaussian_blur(&src, std_dev_x.max(0.0) * sx, std_dev_y.max(0.0) * sy);
                (blurred, result.as_str())
            }
            FilterPrimitive::Offset {
                dx,
                dy,
                input,
                result,
            } => {
                let src = resolve_input(input, &buffers, source, &last_result);
                let ox = (dx * sx).round() as i32;
                let oy = (dy * sy).round() as i32;
                (offset_pixmap(&src, ox, oy), result.as_str())
            }
            FilterPrimitive::DropShadow {
                dx,
                dy,
                std_dev,
                color,
                opacity,
                input,
                result,
            } => {
                let src = resolve_input(input, &buffers, source, &last_result);
                let out = drop_shadow(
                    &src,
                    (dx * sx).round() as i32,
                    (dy * sy).round() as i32,
                    std_dev.max(0.0) * sx,
                    std_dev.max(0.0) * sy,
                    *color,
                    *opacity,
                );
                (out, result.as_str())
            }
            FilterPrimitive::ColorMatrix {
                values,
                input,
                result,
            } => {
                let src = resolve_input(input, &buffers, source, &last_result);
                (apply_color_matrix(&src, values), result.as_str())
            }
            FilterPrimitive::Flood {
                color,
                opacity,
                result,
            } => {
                let mut pm = Pixmap::new(source.width, source.height);
                pm.fill(color.with_opacity(*opacity));
                (pm, result.as_str())
            }
            FilterPrimitive::Merge { inputs, result } => {
                let mut merged = Pixmap::new(source.width, source.height);
                for inp in inputs {
                    let layer = resolve_input(inp, &buffers, source, &last_result);
                    merged.composite_over(&layer, 1.0);
                }
                (merged, result.as_str())
            }
            FilterPrimitive::Composite {
                op,
                in1,
                in2,
                result,
            } => {
                let src1 = resolve_input(in1, &buffers, source, &last_result);
                let src2 = resolve_input(in2, &buffers, source, &last_result);
                (composite_pixmaps(&src1, &src2, op), result.as_str())
            }
        };

        if !result_name.is_empty() {
            buffers.insert(result_name.to_string(), out.clone());
        }
        last_result = out;
    }

    last_result
}

fn resolve_input(
    name: &str,
    buffers: &HashMap<String, Pixmap>,
    source: &Pixmap,
    last_result: &Pixmap,
) -> Pixmap {
    match name.trim() {
        "" => last_result.clone(),
        "SourceGraphic" => source.clone(),
        "SourceAlpha" => extract_source_alpha(source),
        other => buffers
            .get(other)
            .cloned()
            .unwrap_or_else(|| last_result.clone()),
    }
}

fn extract_source_alpha(src: &Pixmap) -> Pixmap {
    let mut out = Pixmap::new(src.width, src.height);
    for (d, s) in out
        .data
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(src.data.as_chunks::<4>().0.iter())
    {
        *d = [0, 0, 0, s[3]];
    }
    out
}

/// Applies a separable Gaussian blur in premultiplied RGBA space (preventing dark fringes)
/// using an exact 1D Gaussian kernel for small radii (`sigma <= 2.0`) and a fast `O(W*H)`
/// 3-pass sliding-window box blur for larger radii.
pub fn gaussian_blur(pixmap: &Pixmap, std_dev_x: f64, std_dev_y: f64) -> Pixmap {
    if pixmap.is_empty() || (std_dev_x <= 1e-4 && std_dev_y <= 1e-4) {
        return pixmap.clone();
    }

    let w = pixmap.width as usize;
    let h = pixmap.height as usize;
    let count = w * h;

    // Convert straight RGBA8 -> premultiplied f32 RGBA in [0.0, 255.0].
    let mut buf = vec![0.0_f32; count * 4];
    for i in 0..count {
        let s = i * 4;
        let a = pixmap.data[s + 3] as f32;
        let af = a * (1.0 / 255.0);
        buf[s] = (pixmap.data[s] as f32) * af;
        buf[s + 1] = (pixmap.data[s + 1] as f32) * af;
        buf[s + 2] = (pixmap.data[s + 2] as f32) * af;
        buf[s + 3] = a;
    }

    let mut scratch = vec![0.0_f32; count * 4];

    if std_dev_x > 1e-4 {
        blur_horizontal(&mut buf, &mut scratch, w, h, std_dev_x);
    }
    if std_dev_y > 1e-4 {
        blur_vertical(&mut buf, &mut scratch, w, h, std_dev_y);
    }

    // Unpremultiply back to straight RGBA8.
    let mut out = Pixmap::new(pixmap.width, pixmap.height);
    for i in 0..count {
        let s = i * 4;
        let a = buf[s + 3];
        if a <= 0.5 {
            out.data[s] = 0;
            out.data[s + 1] = 0;
            out.data[s + 2] = 0;
            out.data[s + 3] = 0;
        } else {
            let inv_a = 255.0 / a;
            out.data[s] = (buf[s] * inv_a).round().clamp(0.0, 255.0) as u8;
            out.data[s + 1] = (buf[s + 1] * inv_a).round().clamp(0.0, 255.0) as u8;
            out.data[s + 2] = (buf[s + 2] * inv_a).round().clamp(0.0, 255.0) as u8;
            out.data[s + 3] = a.round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

fn build_gaussian_kernel(sigma: f64) -> Vec<f32> {
    let radius = (sigma * 3.0).ceil().max(1.0) as usize;
    let mut kernel = Vec::with_capacity(radius * 2 + 1);
    let denom = 2.0 * sigma * sigma;
    let mut sum = 0.0_f64;
    for i in 0..=(radius * 2) {
        let d = (i as f64) - (radius as f64);
        let w = (-(d * d) / denom).exp();
        kernel.push(w as f32);
        sum += w;
    }
    let inv = (1.0 / sum) as f32;
    for v in &mut kernel {
        *v *= inv;
    }
    kernel
}

fn box_radii_for_gaussian(sigma: f64) -> [usize; 3] {
    let w_ideal = ((12.0 * sigma * sigma / 3.0) + 1.0).sqrt();
    let mut wl = w_ideal.floor() as usize;
    if wl.is_multiple_of(2) {
        wl = wl.saturating_sub(1);
    }
    wl = wl.max(1);
    let wu = wl + 2;
    let m_ideal = (12.0 * sigma * sigma - 3.0 * (wl * wl) as f64 - 12.0 * (wl as f64) - 9.0)
        / (-4.0 * (wl as f64) - 4.0);
    let m = m_ideal.round().clamp(0.0, 3.0) as usize;
    let mut radii = [0usize; 3];
    for (i, r) in radii.iter_mut().enumerate() {
        let width = if i < m { wl } else { wu };
        *r = width / 2;
    }
    radii
}

fn blur_horizontal(buf: &mut [f32], scratch: &mut [f32], w: usize, h: usize, sigma: f64) {
    if sigma <= 2.0 {
        let kernel = build_gaussian_kernel(sigma);
        let radius = (kernel.len() / 2) as isize;
        for y in 0..h {
            let row_off = y * w * 4;
            for x in 0..w {
                let mut acc = [0.0_f32; 4];
                for (ki, &kw) in kernel.iter().enumerate() {
                    let sx = (x as isize) + (ki as isize) - radius;
                    if sx >= 0 && (sx as usize) < w {
                        let idx = row_off + (sx as usize) * 4;
                        acc[0] += buf[idx] * kw;
                        acc[1] += buf[idx + 1] * kw;
                        acc[2] += buf[idx + 2] * kw;
                        acc[3] += buf[idx + 3] * kw;
                    }
                }
                let out_idx = row_off + x * 4;
                scratch[out_idx..out_idx + 4].copy_from_slice(&acc);
            }
        }
        buf.copy_from_slice(scratch);
        return;
    }

    let radii = box_radii_for_gaussian(sigma);
    for r in radii {
        if r == 0 {
            continue;
        }
        box_blur_h_pass(buf, scratch, w, h, r);
        buf.copy_from_slice(scratch);
    }
}

fn blur_vertical(buf: &mut [f32], scratch: &mut [f32], w: usize, h: usize, sigma: f64) {
    if sigma <= 2.0 {
        let kernel = build_gaussian_kernel(sigma);
        let radius = (kernel.len() / 2) as isize;
        let stride = w * 4;
        for y in 0..h {
            for x in 0..w {
                let mut acc = [0.0_f32; 4];
                for (ki, &kw) in kernel.iter().enumerate() {
                    let sy = (y as isize) + (ki as isize) - radius;
                    if sy >= 0 && (sy as usize) < h {
                        let idx = (sy as usize) * stride + x * 4;
                        acc[0] += buf[idx] * kw;
                        acc[1] += buf[idx + 1] * kw;
                        acc[2] += buf[idx + 2] * kw;
                        acc[3] += buf[idx + 3] * kw;
                    }
                }
                let out_idx = y * stride + x * 4;
                scratch[out_idx..out_idx + 4].copy_from_slice(&acc);
            }
        }
        buf.copy_from_slice(scratch);
        return;
    }

    let radii = box_radii_for_gaussian(sigma);
    for r in radii {
        if r == 0 {
            continue;
        }
        box_blur_v_pass(buf, scratch, w, h, r);
        buf.copy_from_slice(scratch);
    }
}

/// O(W*H) sliding-window horizontal box blur pass (zero-padded outside image bounds).
fn box_blur_h_pass(src: &[f32], dst: &mut [f32], w: usize, h: usize, radius: usize) {
    let inv = 1.0 / (2 * radius + 1) as f32;
    let r = radius as isize;
    let wi = w as isize;

    for y in 0..h {
        let row = y * w * 4;
        let mut sum = [0.0_f32; 4];

        // Seed window for x = 0: [-r..=r] clamped to [0, w)
        let init_end = r.min(wi - 1);
        for sx in 0..=init_end {
            let idx = row + (sx as usize) * 4;
            sum[0] += src[idx];
            sum[1] += src[idx + 1];
            sum[2] += src[idx + 2];
            sum[3] += src[idx + 3];
        }

        for x in 0..w {
            let out_idx = row + x * 4;
            dst[out_idx] = sum[0] * inv;
            dst[out_idx + 1] = sum[1] * inv;
            dst[out_idx + 2] = sum[2] * inv;
            dst[out_idx + 3] = sum[3] * inv;

            let leave = (x as isize) - r;
            if leave >= 0 && leave < wi {
                let idx = row + (leave as usize) * 4;
                sum[0] -= src[idx];
                sum[1] -= src[idx + 1];
                sum[2] -= src[idx + 2];
                sum[3] -= src[idx + 3];
            }
            let enter = (x as isize) + r + 1;
            if enter >= 0 && enter < wi {
                let idx = row + (enter as usize) * 4;
                sum[0] += src[idx];
                sum[1] += src[idx + 1];
                sum[2] += src[idx + 2];
                sum[3] += src[idx + 3];
            }
        }
    }
}

/// O(W*H) sliding-window vertical box blur pass (zero-padded outside image bounds).
fn box_blur_v_pass(src: &[f32], dst: &mut [f32], w: usize, h: usize, radius: usize) {
    let inv = 1.0 / (2 * radius + 1) as f32;
    let r = radius as isize;
    let hi = h as isize;
    let stride = w * 4;

    for x in 0..w {
        let col = x * 4;
        let mut sum = [0.0_f32; 4];

        let init_end = r.min(hi - 1);
        for sy in 0..=init_end {
            let idx = (sy as usize) * stride + col;
            sum[0] += src[idx];
            sum[1] += src[idx + 1];
            sum[2] += src[idx + 2];
            sum[3] += src[idx + 3];
        }

        for y in 0..h {
            let out_idx = y * stride + col;
            dst[out_idx] = sum[0] * inv;
            dst[out_idx + 1] = sum[1] * inv;
            dst[out_idx + 2] = sum[2] * inv;
            dst[out_idx + 3] = sum[3] * inv;

            let leave = (y as isize) - r;
            if leave >= 0 && leave < hi {
                let idx = (leave as usize) * stride + col;
                sum[0] -= src[idx];
                sum[1] -= src[idx + 1];
                sum[2] -= src[idx + 2];
                sum[3] -= src[idx + 3];
            }
            let enter = (y as isize) + r + 1;
            if enter >= 0 && enter < hi {
                let idx = (enter as usize) * stride + col;
                sum[0] += src[idx];
                sum[1] += src[idx + 1];
                sum[2] += src[idx + 2];
                sum[3] += src[idx + 3];
            }
        }
    }
}

fn offset_pixmap(src: &Pixmap, dx: i32, dy: i32) -> Pixmap {
    let mut out = Pixmap::new(src.width, src.height);
    if src.is_empty() {
        return out;
    }
    let w = src.width as i32;
    let h = src.height as i32;
    let x0 = dx.max(0);
    let y0 = dy.max(0);
    let x1 = (dx + w).min(w);
    let y1 = (dy + h).min(h);
    if x0 >= x1 || y0 >= y1 {
        return out;
    }
    let copy_bytes = ((x1 - x0) as usize) * 4;
    let stride = (src.width as usize) * 4;
    for y in y0..y1 {
        let sy = (y - dy) as usize;
        let sx = (x0 - dx) as usize;
        let src_off = sy * stride + sx * 4;
        let dst_off = (y as usize) * stride + (x0 as usize) * 4;
        out.data[dst_off..dst_off + copy_bytes]
            .copy_from_slice(&src.data[src_off..src_off + copy_bytes]);
    }
    out
}

fn drop_shadow(
    src: &Pixmap,
    dx: i32,
    dy: i32,
    std_dev_x: f64,
    std_dev_y: f64,
    color: Color,
    opacity: f64,
) -> Pixmap {
    let tint_a = ((color.a as f64 / 255.0) * opacity.clamp(0.0, 1.0)) as f32;
    let mut shadow = Pixmap::new(src.width, src.height);
    for (d, s) in shadow
        .data
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(src.data.as_chunks::<4>().0.iter())
    {
        let sa = ((s[3] as f32) * tint_a).round().clamp(0.0, 255.0) as u8;
        if sa > 0 {
            *d = [color.r, color.g, color.b, sa];
        }
    }
    let blurred = gaussian_blur(&shadow, std_dev_x, std_dev_y);
    let mut out = offset_pixmap(&blurred, dx, dy);
    out.composite_over(src, 1.0);
    out
}

fn apply_color_matrix(src: &Pixmap, m: &[f64; 20]) -> Pixmap {
    let mut out = Pixmap::new(src.width, src.height);
    for (d, s) in out
        .data
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(src.data.as_chunks::<4>().0.iter())
    {
        let r = (s[0] as f64) / 255.0;
        let g = (s[1] as f64) / 255.0;
        let b = (s[2] as f64) / 255.0;
        let a = (s[3] as f64) / 255.0;

        let nr = m[0] * r + m[1] * g + m[2] * b + m[3] * a + m[4];
        let ng = m[5] * r + m[6] * g + m[7] * b + m[8] * a + m[9];
        let nb = m[10] * r + m[11] * g + m[12] * b + m[13] * a + m[14];
        let na = m[15] * r + m[16] * g + m[17] * b + m[18] * a + m[19];

        *d = [
            (nr.clamp(0.0, 1.0) * 255.0).round() as u8,
            (ng.clamp(0.0, 1.0) * 255.0).round() as u8,
            (nb.clamp(0.0, 1.0) * 255.0).round() as u8,
            (na.clamp(0.0, 1.0) * 255.0).round() as u8,
        ];
    }
    out
}

fn composite_pixmaps(in1: &Pixmap, in2: &Pixmap, op: &str) -> Pixmap {
    let w = in1.width.min(in2.width);
    let h = in1.height.min(in2.height);
    let mut out = Pixmap::new(w, h);
    let op_lower = op.trim().to_ascii_lowercase();

    for y in 0..h {
        for x in 0..w {
            let s = in1.get_pixel(x, y);
            let d = in2.get_pixel(x, y);

            let sa = (s.a as f32) / 255.0;
            let da = (d.a as f32) / 255.0;
            let sr = (s.r as f32) / 255.0 * sa;
            let sg = (s.g as f32) / 255.0 * sa;
            let sb = (s.b as f32) / 255.0 * sa;
            let dr = (d.r as f32) / 255.0 * da;
            let dg = (d.g as f32) / 255.0 * da;
            let db = (d.b as f32) / 255.0 * da;

            let (or, og, ob, oa) = match op_lower.as_str() {
                "in" => (sr * da, sg * da, sb * da, sa * da),
                "out" => {
                    let inv_da = 1.0 - da;
                    (sr * inv_da, sg * inv_da, sb * inv_da, sa * inv_da)
                }
                "atop" => {
                    let inv_sa = 1.0 - sa;
                    (
                        sr * da + dr * inv_sa,
                        sg * da + dg * inv_sa,
                        sb * da + db * inv_sa,
                        sa * da + da * inv_sa,
                    )
                }
                "xor" => {
                    let inv_sa = 1.0 - sa;
                    let inv_da = 1.0 - da;
                    (
                        sr * inv_da + dr * inv_sa,
                        sg * inv_da + dg * inv_sa,
                        sb * inv_da + db * inv_sa,
                        sa * inv_da + da * inv_sa,
                    )
                }
                "lighter" | "plus" => (
                    (sr + dr).min(1.0),
                    (sg + dg).min(1.0),
                    (sb + db).min(1.0),
                    (sa + da).min(1.0),
                ),
                // Default: "over"
                _ => {
                    let inv_sa = 1.0 - sa;
                    (
                        sr + dr * inv_sa,
                        sg + dg * inv_sa,
                        sb + db * inv_sa,
                        sa + da * inv_sa,
                    )
                }
            };

            let px = if oa <= 1e-6 {
                Color::TRANSPARENT
            } else {
                Color::rgba(
                    ((or / oa).clamp(0.0, 1.0) * 255.0).round() as u8,
                    ((og / oa).clamp(0.0, 1.0) * 255.0).round() as u8,
                    ((ob / oa).clamp(0.0, 1.0) * 255.0).round() as u8,
                    (oa.clamp(0.0, 1.0) * 255.0).round() as u8,
                )
            };
            out.set_pixel(x, y, px);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaussian_blur_spreads_alpha_smoothly_without_dark_halos() {
        let mut src = Pixmap::new(64, 64);
        for y in 24..40 {
            for x in 24..40 {
                src.set_pixel(x, y, Color::rgb(255, 255, 255));
            }
        }
        let blurred = gaussian_blur(&src, 3.0, 3.0);
        // Center stays bright white
        let center = blurred.get_pixel(32, 32);
        assert!(center.a > 240);
        assert!(center.r > 250 && center.g > 250 && center.b > 250);
        // Outside original square has smooth non-zero alpha and stays white (no dark halo!)
        let outside = blurred.get_pixel(21, 32);
        assert!(outside.a > 10 && outside.a < 230, "got alpha {}", outside.a);
        assert!(outside.r >= 250 && outside.g >= 250 && outside.b >= 250);
        // Far corner stays transparent
        assert_eq!(blurred.get_pixel(0, 0).a, 0);
    }

    #[test]
    fn drop_shadow_offsets_and_preserves_source() {
        let mut src = Pixmap::new(64, 64);
        for y in 16..32 {
            for x in 16..32 {
                src.set_pixel(x, y, Color::RED);
            }
        }
        let filter = FilterDef {
            id: "ds".to_string(),
            primitives: vec![FilterPrimitive::DropShadow {
                dx: 8.0,
                dy: 8.0,
                std_dev: 2.0,
                color: Color::BLACK,
                opacity: 0.75,
                input: "SourceGraphic".to_string(),
                result: String::new(),
            }],
        };
        let out = apply_filter(&src, &filter, 1.0, 1.0);
        // Original red shape still crisp red
        assert_eq!(out.get_pixel(20, 20), Color::RED);
        // Offset shadow region (36, 36) should be translucent black
        let sh = out.get_pixel(36, 36);
        assert!(sh.a > 50, "expected shadow alpha > 50, got {}", sh.a);
        assert!(sh.r < 10 && sh.g < 10 && sh.b < 10);
    }

    #[test]
    fn color_matrix_and_composite_operators() {
        let mut src = Pixmap::new(8, 8);
        src.fill(Color::rgb(200, 100, 50));
        // Identity matrix with alpha halved
        let mut m = [0.0; 20];
        m[0] = 1.0;
        m[6] = 1.0;
        m[12] = 1.0;
        m[18] = 0.5;
        let out = apply_color_matrix(&src, &m);
        let p = out.get_pixel(4, 4);
        assert_eq!((p.r, p.g, p.b), (200, 100, 50));
        assert!((p.a as i32 - 128).abs() <= 1);

        // Composite "in" clips flood to SourceAlpha
        let mut shape = Pixmap::new(10, 10);
        shape.set_pixel(5, 5, Color::WHITE);
        let f = FilterDef {
            id: "comp".to_string(),
            primitives: vec![
                FilterPrimitive::Flood {
                    color: Color::BLUE,
                    opacity: 1.0,
                    result: "fl".to_string(),
                },
                FilterPrimitive::Composite {
                    op: "in".to_string(),
                    in1: "fl".to_string(),
                    in2: "SourceAlpha".to_string(),
                    result: String::new(),
                },
            ],
        };
        let res = apply_filter(&shape, &f, 1.0, 1.0);
        assert_eq!(res.get_pixel(5, 5), Color::BLUE);
        assert_eq!(res.get_pixel(0, 0), Color::TRANSPARENT);
    }
}
