//! Formal bounded model checking proofs for `GC9A01` invariants (run via `cargo kani`).

#[cfg(kani)]
mod proofs {
    use GC9A01::DisplayConfig;
    use GC9A01::circle::{CIRCLE_SPANS_240, VISIBLE_TILES_240, is_in_circle_240};
    use GC9A01::color::rgb565_to_bytes;

    #[kani::proof]
    fn prove_circle_spans_symmetry_and_bounds() {
        let y: usize = kani::any();
        kani::assume(y < 240);
        let (x0, x1) = CIRCLE_SPANS_240[y];
        assert!(x0 <= x1);
        assert!(x1 < 240);
        assert_eq!(x1, 239 - x0);
        assert!(is_in_circle_240(x0 as u16, y as u16));
        assert!(is_in_circle_240(x1 as u16, y as u16));
    }

    #[kani::proof]
    fn prove_visible_tiles_corner_exclusion() {
        let tx: usize = kani::any();
        let ty: usize = kani::any();
        kani::assume(tx < 15 && ty < 15);
        let idx = ty * 15 + tx;
        assert!(idx < 225);
        assert!(idx / 32 < 8);
        if (tx == 0 || tx == 14) && (ty == 0 || ty == 14) {
            assert_eq!(VISIBLE_TILES_240[idx / 32] & (1 << (idx % 32)), 0);
        }
    }

    #[kani::proof]
    fn prove_tile_and_pixel_indexing_never_overflows() {
        let x: usize = kani::any();
        let y: usize = kani::any();
        kani::assume(x < 240 && y < 240);

        let pixel_idx = y * 240 + x;
        assert!(pixel_idx < 57_600);

        let tx = x / 16;
        let ty = y / 16;
        assert!(tx < 15 && ty < 15);

        let tile_idx = ty * 15 + tx;
        assert!(tile_idx < 225);
        assert!(tile_idx / 32 < 8);
        assert!((tile_idx % 32) < 32);
    }

    #[kani::proof]
    fn prove_rgb565_be_roundtrip() {
        let raw: u16 = kani::any();
        let bytes = rgb565_to_bytes(raw);
        let decoded = u16::from_be_bytes(bytes);
        assert_eq!(decoded, raw);
    }

    #[kani::proof]
    fn prove_inscribed_square_fits_inside_display() {
        let w: u16 = kani::any();
        let h: u16 = kani::any();
        kani::assume(w >= 2 && w <= 1024 && h >= 2 && h <= 1024);

        let config = DisplayConfig::builder().with_size(w, h).build();
        let rect = config.safe_inscribed_square();

        assert!(rect.top_left.x >= 0);
        assert!(rect.top_left.y >= 0);
        assert!((rect.top_left.x as u32) + rect.size.width <= w as u32);
        assert!((rect.top_left.y as u32) + rect.size.height <= h as u32);
    }

    #[kani::proof]
    fn prove_window_offset_checked_arithmetic() {
        let x0: u16 = kani::any();
        let x1: u16 = kani::any();
        let x_off: u16 = kani::any();
        kani::assume(x0 <= x1);
        if let (Some(ax0), Some(ax1)) = (x0.checked_add(x_off), x1.checked_add(x_off)) {
            assert!(ax0 <= ax1);
        }
    }
}
