//! A note's shade by its volume, in the clip's own hue (PR1, d-2026-12-13b-5).
//!
//! Live shows velocity as the saturation of the note's color (manual
//! 10.5.12), and grays a note only when it is deactivated (10.5.7). So a
//! quiet note here keeps its clip's hue exactly and never turns gray: the
//! shade is made in OKLCh, where the hue is held fixed while the chroma and
//! the lightness fall with the volume.

use crate::notes::MAX_VOLUME;
use crate::theme::palette::oklab;
use crate::theme::tokens::Rgba;

/// At volume 0, the share of the clip color's chroma (OKLCh) a note keeps.
pub const QUIET_CHROMA: f32 = 0.5;
/// At volume 0, the share of the clip color's lightness (OKLab L) it keeps.
pub const QUIET_LIGHT: f32 = 0.7;

/// The note's body color at volume `v` (0..=15): at 15 the clip color
/// itself; each step down loses chroma and light by equal parts, to half
/// the chroma and 70 % of the lightness at 0, the hue unchanged.
pub fn shade(color: Rgba, v: u8) -> Rgba {
    let t = 1.0 - v.min(MAX_VOLUME) as f32 / MAX_VOLUME as f32;
    if t == 0.0 {
        return color;
    }
    let [l, a, b] = oklab(color);
    let (kl, kc) = (1.0 - (1.0 - QUIET_LIGHT) * t, 1.0 - (1.0 - QUIET_CHROMA) * t);
    from_oklab([l * kl, a * kc, b * kc], color.a)
}

/// sRGB from OKLab (the inverse of `palette::oklab`), clamped to the gamut.
pub fn from_oklab([l, a, b]: [f32; 3], alpha: f32) -> Rgba {
    let l_ = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m_ = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s_ = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    let r = 4.076_741_7 * l_ - 3.307_711_6 * m_ + 0.230_969_94 * s_;
    let g = -1.268_438 * l_ + 2.609_757_4 * m_ - 0.341_319_38 * s_;
    let bb = -0.004_196_086_3 * l_ - 0.703_418_6 * m_ + 1.707_614_7 * s_;
    let enc = |x: f32| {
        let x = x.clamp(0.0, 1.0);
        if x <= 0.003_130_8 { 12.92 * x } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 }
    };
    Rgba::new(enc(r), enc(g), enc(bb), alpha)
}
