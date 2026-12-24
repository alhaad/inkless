//! Tightly packed RGBA8 pixel buffer (`Pixmap`) with exact Porter-Duff alpha compositing.

use inkless_svg::Color;

/// A tightly packed row-major RGBA8 pixel buffer (4 bytes per pixel, straight alpha).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pixmap {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl Pixmap {
    /// Allocates a new transparent (`rgba(0, 0, 0, 0)`) pixel buffer of size `width × height`.
    pub fn new(width: u32, height: u32) -> Self {
        let len = (width as usize)
            .saturating_mul(height as usize)
            .saturating_mul(4);
        Self {
            width,
            height,
            data: vec![0u8; len],
        }
    }

    /// Returns `true` if either dimension is zero.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0
    }

    /// Fills the entire buffer with `color`.
    pub fn fill(&mut self, color: Color) {
        let px = [color.r, color.g, color.b, color.a];
        if px == [0, 0, 0, 0] {
            self.data.fill(0);
            return;
        }
        for chunk in self.data.as_chunks_mut::<4>().0 {
            *chunk = px;
        }
    }

    /// Reads the pixel at `(x, y)`, returning [`Color::TRANSPARENT`] if out of bounds.
    #[inline]
    pub fn get_pixel(&self, x: u32, y: u32) -> Color {
        if x >= self.width || y >= self.height {
            return Color::TRANSPARENT;
        }
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        Color::rgba(
            self.data[idx],
            self.data[idx + 1],
            self.data[idx + 2],
            self.data[idx + 3],
        )
    }

    /// Overwrites the pixel at `(x, y)` with `c` (no-op if out of bounds).
    #[inline]
    pub fn set_pixel(&mut self, x: u32, y: u32, c: Color) {
        if x >= self.width || y >= self.height {
            return;
        }
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        self.data[idx] = c.r;
        self.data[idx + 1] = c.g;
        self.data[idx + 2] = c.b;
        self.data[idx + 3] = c.a;
    }

    /// Composites straight-alpha `src` over the pixel at `(x, y)` using exact Porter-Duff
    /// source-over blending (no-op if out of bounds or `src.a == 0`).
    #[inline]
    pub fn blend_pixel(&mut self, x: u32, y: u32, src: Color) {
        if x >= self.width || y >= self.height || src.a == 0 {
            return;
        }
        let idx = ((y as usize) * (self.width as usize) + (x as usize)) * 4;
        blend_rgba_over(&mut self.data[idx..idx + 4], src.r, src.g, src.b, src.a);
    }

    /// Composites straight-alpha `src` at `(x, y)` without bounds checks.
    #[inline(always)]
    pub(crate) fn blend_pixel_unchecked(&mut self, idx: usize, r: u8, g: u8, b: u8, a: u8) {
        if a == 0 {
            return;
        }
        blend_rgba_over(&mut self.data[idx..idx + 4], r, g, b, a);
    }

    /// Composites `layer` over `self` at `(0, 0)` using Porter-Duff source-over scaled by `opacity`.
    pub fn composite_over(&mut self, layer: &Pixmap, opacity: f64) {
        self.composite_at(layer, 0, 0, opacity, None);
    }

    /// Composites `layer` over `self` at signed offset `(dx, dy)` scaled by `opacity`,
    /// optionally modulated by a destination-sized 8-bit `clip_mask`.
    pub fn composite_at(
        &mut self,
        layer: &Pixmap,
        dx: i32,
        dy: i32,
        opacity: f64,
        clip_mask: Option<&[u8]>,
    ) {
        let op = if opacity.is_finite() {
            opacity.clamp(0.0, 1.0)
        } else {
            return;
        };
        if op <= 0.0 || self.is_empty() || layer.is_empty() {
            return;
        }

        let dst_w = self.width as i32;
        let dst_h = self.height as i32;
        let src_w = layer.width as i32;
        let src_h = layer.height as i32;

        let x0 = dx.max(0);
        let y0 = dy.max(0);
        let x1 = (dx + src_w).min(dst_w);
        let y1 = (dy + src_h).min(dst_h);
        if x0 >= x1 || y0 >= y1 {
            return;
        }

        let full_opacity = (op - 1.0).abs() < 1e-6;
        let op_f = op as f32;
        let dst_stride = self.width as usize;
        let src_stride = layer.width as usize;

        for y in y0..y1 {
            let sy = (y - dy) as usize;
            let dy_u = y as usize;
            let dst_row = dy_u * dst_stride;
            let src_row = sy * src_stride;

            for x in x0..x1 {
                let sx = (x - dx) as usize;
                let dx_u = x as usize;
                let s_idx = (src_row + sx) * 4;
                let mut sa = layer.data[s_idx + 3];
                if sa == 0 {
                    continue;
                }
                if !full_opacity {
                    sa = ((sa as f32) * op_f + 0.5) as u8;
                    if sa == 0 {
                        continue;
                    }
                }
                if let Some(mask) = clip_mask {
                    let ma = mask[dst_row + dx_u];
                    if ma == 0 {
                        continue;
                    }
                    if ma < 255 {
                        sa = (((sa as u16) * (ma as u16) + 127) / 255) as u8;
                        if sa == 0 {
                            continue;
                        }
                    }
                }
                let d_idx = (dst_row + dx_u) * 4;
                blend_rgba_over(
                    &mut self.data[d_idx..d_idx + 4],
                    layer.data[s_idx],
                    layer.data[s_idx + 1],
                    layer.data[s_idx + 2],
                    sa,
                );
            }
        }
    }

    /// Copies pixels from `src` directly onto `self` starting at `(dx, dy)`, clipping to bounds.
    pub fn blit_at(&mut self, src: &Pixmap, dx: u32, dy: u32) {
        if self.is_empty() || src.is_empty() || dx >= self.width || dy >= self.height {
            return;
        }
        let copy_w = src.width.min(self.width - dx) as usize;
        let copy_h = src.height.min(self.height - dy) as usize;
        let row_bytes = copy_w * 4;
        let dst_stride = (self.width as usize) * 4;
        let src_stride = (src.width as usize) * 4;
        let dx_bytes = (dx as usize) * 4;

        for row in 0..copy_h {
            let src_off = row * src_stride;
            let dst_off = ((dy as usize) + row) * dst_stride + dx_bytes;
            self.data[dst_off..dst_off + row_bytes]
                .copy_from_slice(&src.data[src_off..src_off + row_bytes]);
        }
    }
}

/// Exact Porter-Duff source-over compositing of straight-alpha `(sr, sg, sb, sa)` over `dst`.
#[inline(always)]
pub(crate) fn blend_rgba_over(dst: &mut [u8], sr: u8, sg: u8, sb: u8, sa: u8) {
    if sa == 0 {
        return;
    }
    let da = dst[3];
    if sa == 255 || da == 0 {
        dst[0] = sr;
        dst[1] = sg;
        dst[2] = sb;
        dst[3] = sa;
        return;
    }
    if da == 255 {
        let sa_u = sa as u32;
        let inv_sa = 255 - sa_u;
        dst[0] = ((sr as u32 * sa_u + dst[0] as u32 * inv_sa + 127) / 255) as u8;
        dst[1] = ((sg as u32 * sa_u + dst[1] as u32 * inv_sa + 127) / 255) as u8;
        dst[2] = ((sb as u32 * sa_u + dst[2] as u32 * inv_sa + 127) / 255) as u8;
        dst[3] = 255;
        return;
    }

    let sa_f = (sa as f32) * (1.0 / 255.0);
    let da_f = (da as f32) * (1.0 / 255.0);
    let da_rem = da_f * (1.0 - sa_f);
    let out_a = sa_f + da_rem;
    if out_a <= 1e-6 {
        dst[0] = 0;
        dst[1] = 0;
        dst[2] = 0;
        dst[3] = 0;
        return;
    }
    let inv_out_a = 1.0 / out_a;
    dst[0] = ((sr as f32 * sa_f + dst[0] as f32 * da_rem) * inv_out_a)
        .round()
        .clamp(0.0, 255.0) as u8;
    dst[1] = ((sg as f32 * sa_f + dst[1] as f32 * da_rem) * inv_out_a)
        .round()
        .clamp(0.0, 255.0) as u8;
    dst[2] = ((sb as f32 * sa_f + dst[2] as f32 * da_rem) * inv_out_a)
        .round()
        .clamp(0.0, 255.0) as u8;
    dst[3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixmap_basics_and_porter_duff_over() {
        let mut pm = Pixmap::new(10, 10);
        assert_eq!(pm.data.len(), 400);
        assert_eq!(pm.get_pixel(5, 5), Color::TRANSPARENT);

        pm.fill(Color::rgb(0, 0, 255));
        assert_eq!(pm.get_pixel(0, 0), Color::rgb(0, 0, 255));
        assert_eq!(pm.get_pixel(9, 9), Color::rgb(0, 0, 255));

        // 50% red over opaque blue -> ~(128, 0, 127, 255)
        pm.blend_pixel(3, 4, Color::rgba(255, 0, 0, 128));
        let blended = pm.get_pixel(3, 4);
        assert_eq!(blended.a, 255);
        assert!((blended.r as i32 - 128).abs() <= 1);
        assert_eq!(blended.g, 0);
        assert!((blended.b as i32 - 127).abs() <= 1);

        // Semi-transparent over semi-transparent matches Color::blend_over.
        let bg = Color::rgba(20, 180, 90, 120);
        let fg = Color::rgba(220, 40, 10, 100);
        pm.set_pixel(1, 1, bg);
        pm.blend_pixel(1, 1, fg);
        let expected = Color::blend_over(fg, bg);
        let actual = pm.get_pixel(1, 1);
        assert!((actual.r as i32 - expected.r as i32).abs() <= 1);
        assert!((actual.g as i32 - expected.g as i32).abs() <= 1);
        assert!((actual.b as i32 - expected.b as i32).abs() <= 1);
        assert!((actual.a as i32 - expected.a as i32).abs() <= 1);
    }

    #[test]
    fn pixmap_blit_and_composite() {
        let mut dst = Pixmap::new(8, 8);
        dst.fill(Color::WHITE);

        let mut src = Pixmap::new(4, 4);
        src.fill(Color::RED);
        dst.blit_at(&src, 4, 4);
        assert_eq!(dst.get_pixel(3, 3), Color::WHITE);
        assert_eq!(dst.get_pixel(4, 4), Color::RED);
        assert_eq!(dst.get_pixel(7, 7), Color::RED);

        let mut overlay = Pixmap::new(8, 8);
        overlay.fill(Color::BLACK);
        dst.composite_over(&overlay, 0.5);
        // White (255) blended with 50% black -> ~127
        let p = dst.get_pixel(0, 0);
        assert!((p.r as i32 - 127).abs() <= 1);
        assert_eq!(p.a, 255);
    }
}
