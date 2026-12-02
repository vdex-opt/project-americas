//! Native output sizes, for a title profile's `native_output` group
//! (`docs/title-profile-format.md`): the display mode (`output_width` x
//! `output_height`), the scanout reservation for it (`scanout_bytes`), and
//! the scene's scale of the output (`scene_scale`). The numbers here are the
//! console's: what a 1440p-tall output is, and how its tiled scanout
//! surfaces lay out.
//!
//! The native-output idea and its sizes come from DexNom's fork
//! (DexNom/VIctory, GPL-3.0-or-later).

use anyhow::Result;
use victory_formats::texture::{Dimension, Swizzle, Texture, TextureDesc};

pub(super) const WIDTH: u32 = 2560;
pub(super) const HEIGHT: u32 = 1440;
/// The 3440x1440 ultrawide output, the same height a step wider.
pub(super) const ULTRAWIDE_WIDTH: u32 = 3440;

/// The scene's scale of an output wider than [`WIDTH`] when no upscaler draws
/// the scene: whole on both sides of the ultrawide output and inside the
/// [`WIDTH`] x [`HEIGHT`] scene the console profile is built for; the title's
/// own temporal pass scales it up. Drawn at the full ultrawide size without an
/// upscaler, starts ended a few seconds in; with an upscaler the output ran
/// (PR #422, by retroiffy).
pub(super) const WIDE_SCENE_SCALE: f32 = 0.7;

/// The scene drawn for an output `width` x [`HEIGHT`] when no upscaler sets
/// it (with one, the upscaler's mode sets the scale instead): 1920x1080 with
/// `render_1080p`; an output wider than [`WIDTH`] at [`WIDE_SCENE_SCALE`], so
/// the scene is kept inside the console profile's budget; otherwise the full
/// output. Returns the scene's size and its scale of the output.
pub(super) fn scene_for(width: u32, render_1080p: bool) -> (u32, u32, f32) {
    if render_1080p {
        (1920, 1080, 1920.0 / width as f32)
    } else if width > WIDTH {
        let s = WIDE_SCENE_SCALE;
        ((width as f32 * s).round() as u32, (HEIGHT as f32 * s).round() as u32, s)
    } else {
        (width, HEIGHT, 1.0)
    }
}

/// The scanout reservation for a `width` x [`HEIGHT`] mode: two 64 KiB-aligned,
/// tiled RGBA8 surfaces, rounded to 2 MiB. `width` need not be a multiple of
/// 64: the tiled layout rounds the pitch up to the 64 KiB block's 128-texel
/// width (3440 lays out as 3456). A surface the layout refuses is an error,
/// not a guess.
pub(super) fn scanout_bytes(width: u32) -> Result<u32> {
    let texture = Texture::new(&TextureDesc {
        dimension: Dimension::Tex2d,
        width,
        height: HEIGHT,
        depth_or_array: 1,
        mips: 1,
        format: 28,
        samples: 1,
        swizzle: Swizzle::SW_64KB_D_X,
    })
    .map_err(|error| anyhow::anyhow!("scanout layout for a {width}x{HEIGHT} output: {error:?}"))?;
    Ok(u32::try_from((texture.size.next_multiple_of(64 * 1024) * 2).next_multiple_of(2 << 20))?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_and_scale_follow_the_width() {
        assert_eq!(scene_for(WIDTH, false), (2560, 1440, 1.0));
        assert_eq!(scene_for(WIDTH, true), (1920, 1080, 0.75));
        assert_eq!(scene_for(ULTRAWIDE_WIDTH, false), (2408, 1008, WIDE_SCENE_SCALE));
        let (w, h, scale) = scene_for(ULTRAWIDE_WIDTH, true);
        assert_eq!((w, h), (1920, 1080));
        assert!((scale - 1920.0 / 3440.0).abs() < 1e-6, "scale {scale}");
    }

    #[test]
    fn a_wide_scene_without_an_upscaler_stays_inside_the_profile_budget() {
        let (w, h, scale) = scene_for(ULTRAWIDE_WIDTH, false);
        assert!(w <= WIDTH && h <= HEIGHT, "{w}x{h}");
        // Whole on both sides: the scale gives the size exactly.
        assert_eq!(ULTRAWIDE_WIDTH as f32 * scale, w as f32);
        assert_eq!(HEIGHT as f32 * scale, h as f32);
        // The 2560-wide output is not touched.
        assert_eq!(scene_for(WIDTH, false), (WIDTH, HEIGHT, 1.0));
    }

    #[test]
    fn scanouts_are_whole_2_mib() {
        for width in [WIDTH, ULTRAWIDE_WIDTH] {
            let bytes = scanout_bytes(width).unwrap();
            assert_eq!(bytes % (2 << 20), 0);
            assert!(u64::from(bytes) >= 2 * u64::from(width) * u64::from(HEIGHT) * 4);
        }
    }
}
