//! Compile-time circular aperture geometry for the 240x240 round GC9A01 display.
//!
//! A 240x240 square has 57,600 pixels, but a round 240px-diameter bezel only exposes
//! ~45,239 pixels (`π * 120^2`). Skipping the 12,361 occluded corner pixels saves ~21.5%
//! SPI wire time on full-screen clears and circular flushes.

/// Inclusive `(x_start, x_end)` pixel bounds for each row `y` in `0..240`
/// inside the 240px-diameter circular aperture centered at `(119.5, 119.5)`.
pub const CIRCLE_SPANS_240: [(u8, u8); 240] = compute_circle_spans_240();

/// Bitmask of 16x16 tiles (15x15 grid = 225 bits) that intersect [`CIRCLE_SPANS_240`].
/// Tiles completely outside the circular bezel have their bit cleared to `0`.
pub const VISIBLE_TILES_240: [u32; 8] = compute_visible_tiles_240();

const fn compute_visible_tiles_240() -> [u32; 8] {
    let mut mask = [0u32; 8];
    let mut ty = 0usize;
    while ty < 15 {
        let mut tx = 0usize;
        while tx < 15 {
            let tile_x0 = (tx * 16) as u8;
            let tile_x1 = (tx * 16 + 15) as u8;
            let mut visible = false;
            let mut dy = 0usize;
            while dy < 16 {
                let (cx0, cx1) = CIRCLE_SPANS_240[ty * 16 + dy];
                if cx1 >= tile_x0 && cx0 <= tile_x1 {
                    visible = true;
                    break;
                }
                dy += 1;
            }
            if visible {
                let idx = ty * 15 + tx;
                mask[idx / 32] |= 1u32 << (idx % 32);
            }
            tx += 1;
        }
        ty += 1;
    }
    mask
}

/// Total number of visible pixels inside [`CIRCLE_SPANS_240`].
pub const CIRCLE_VISIBLE_PIXELS_240: u32 = {
    let mut total = 0u32;
    let mut y = 0;
    while y < 240 {
        let (x0, x1) = CIRCLE_SPANS_240[y];
        total += (x1 - x0) as u32 + 1;
        y += 1;
    }
    total
};

const fn compute_circle_spans_240() -> [(u8, u8); 240] {
    // Scaled by 2: center = (239, 239), radius = 240 -> r^2 = 57600.
    // Pixel (x, y) center is (2*x + 1, 2*y + 1), so dx = 2*x - 238, dy = 2*y - 238.
    let mut spans = [(0u8, 239u8); 240];
    let mut y = 0usize;
    while y < 240 {
        let dy = 2 * (y as i32) - 239;
        let dy2 = dy * dy;
        let mut x = 0usize;
        while x < 120 {
            let dx = 2 * (x as i32) - 239;
            if dx * dx + dy2 <= 57_600 {
                break;
            }
            x += 1;
        }
        let x_start = x as u8;
        let x_end = (239 - x) as u8;
        spans[y] = (x_start, x_end);
        y += 1;
    }
    spans
}

/// Returns `true` if the pixel `(x, y)` lies inside the 240x240 circular aperture.
#[inline]
pub const fn is_in_circle_240(x: u16, y: u16) -> bool {
    if x >= 240 || y >= 240 {
        return false;
    }
    let (x0, x1) = CIRCLE_SPANS_240[y as usize];
    x >= x0 as u16 && x <= x1 as u16
}

/// Iterator yielding coalesced rectangular bands `(x0, y0, x1, y1, pixel_count)`
/// for [`CIRCLE_SPANS_240`], merging consecutive rows with identical horizontal bounds.
pub(crate) struct CircleBandIter {
    y: usize,
}

impl CircleBandIter {
    #[inline]
    pub(crate) const fn new() -> Self {
        Self { y: 0 }
    }
}

impl Iterator for CircleBandIter {
    type Item = (u16, u16, u16, u16, u32);

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.y >= 240 {
            return None;
        }
        let (x0, x1) = CIRCLE_SPANS_240[self.y];
        let y_start = self.y;
        while self.y + 1 < 240 && CIRCLE_SPANS_240[self.y + 1] == (x0, x1) {
            self.y += 1;
        }
        let y_end = self.y;
        self.y += 1;

        let row_px = (x1 as u32) - (x0 as u32) + 1;
        let pixel_count = row_px * ((y_end - y_start + 1) as u32);
        Some((
            x0 as u16,
            y_start as u16,
            x1 as u16,
            y_end as u16,
            pixel_count,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_circle_spans_symmetry_and_savings() {
        assert_eq!(CIRCLE_SPANS_240[0], (109, 130));
        assert_eq!(CIRCLE_SPANS_240[239], (109, 130));
        assert_eq!(CIRCLE_SPANS_240[119], (0, 239));
        assert_eq!(CIRCLE_SPANS_240[120], (0, 239));
        // Should be strictly less than 57,600 and close to pi * 120^2 (~45,239)
        const { assert!(CIRCLE_VISIBLE_PIXELS_240 > 45_000 && CIRCLE_VISIBLE_PIXELS_240 < 45_500) };
        // Corner tile (0, 0) is outside circle; center tile (7, 7) is inside
        assert_eq!(VISIBLE_TILES_240[0] & 1, 0);
        let center_idx = 7 * 15 + 7;
        assert_ne!(
            VISIBLE_TILES_240[center_idx / 32] & (1 << (center_idx % 32)),
            0
        );
    }

    #[test]
    fn test_circle_matches_f64_euclidean() {
        for y in 0..240u16 {
            for x in 0..240u16 {
                let dx = (x as f64) - 119.5;
                let dy = (y as f64) - 119.5;
                let expected = dx * dx + dy * dy <= 120.0 * 120.0;
                assert_eq!(is_in_circle_240(x, y), expected, "mismatch at ({x}, {y})");
            }
        }
    }
}
