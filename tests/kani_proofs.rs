//! Formal bounded model checking proofs for `GC9A01` invariants (run via `cargo kani`).

#[cfg(kani)]
mod proofs {
    use GC9A01::circle::{CIRCLE_SPANS_240, VISIBLE_TILES_240, is_in_circle_240};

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
        // Corner tiles (0,0), (14,0), (0,14), (14,14) must be excluded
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
}
