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
        // Corner tiles (0,0), (14,0), (0,14), (14,14) must be 0
        for &(tx, ty) in &[(0usize, 0usize), (14, 0), (0, 14), (14, 14)] {
            let idx = ty * 15 + tx;
            assert_eq!(VISIBLE_TILES_240[idx / 32] & (1 << (idx % 32)), 0);
        }
    }

    #[cfg(feature = "framebuffer")]
    #[kani::proof]
    fn prove_framebuffer_set_pixel_bounds() {
        let mut slot = core::mem::MaybeUninit::<GC9A01::TileFramebuffer>::uninit();
        let fb = GC9A01::TileFramebuffer::init_in_place(&mut slot);
        let x: usize = kani::any();
        let y: usize = kani::any();
        fb.set_pixel(
            x,
            y,
            embedded_graphics_core::pixelcolor::Rgb565::new(31, 63, 31),
        );
        if x < 240 && y < 240 {
            assert_eq!(fb.as_slice()[y * 240 + x], 0xFFFF);
        }
    }
}
