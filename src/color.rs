use crate::Frame;

impl Frame {
    /// Write straight-alpha RGBA8 rows with no stride padding, reusing the supplied
    /// allocation. This is a full-range preview conversion, not a bit-exact RGB claim.
    pub fn write_rgba(&self, out: &mut Vec<u8>) {
        let v = &self.video;
        let (w, h) = (v.width, v.height);
        let (cw, ch) = (v.chroma_width(), v.chroma_height());
        out.resize(w * h * 4, 0);
        for y in 0..h {
            let row = y / 2 * cw;
            let adj = neighbor(y, ch) * cw;
            for x in 0..w {
                let col = x / 2;
                let side = neighbor(x, cw);
                // Center-sited 4:2:0, edge replicated. Weights sum to 16.
                let chroma = |p: &[u8]| {
                    9 * p[row + col] as i32
                        + 3 * (p[row + side] as i32 + p[adj + col] as i32)
                        + p[adj + side] as i32
                        - 2056 // 16 * 128.5
                };
                let (cb, cr) = (chroma(&v.u), chroma(&v.v));
                let i = y * w + x;
                let l = v.y[i] as i32;
                // Q14 matrix coefficients and four fractional bits from interpolation.
                let rgb = |delta: i32| (l + ((delta + 131072) >> 18)).clamp(0, 255) as u8;
                let alpha = v.alpha.as_ref().map_or(255, |a| a[i]);
                out[4 * i..][..4].copy_from_slice(&[
                    rgb(22970 * cr),
                    rgb(-5638 * cb - 11700 * cr),
                    rgb(29032 * cb),
                    alpha,
                ]);
            }
        }
    }
}

fn neighbor(pixel: usize, extent: usize) -> usize {
    if pixel & 1 == 0 {
        (pixel / 2).saturating_sub(1)
    } else {
        (pixel / 2 + 1).min(extent - 1)
    }
}
