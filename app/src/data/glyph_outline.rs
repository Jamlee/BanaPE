// Stroked chapter numerals — SPEC section 5.1, option A.
//
// GPUI 0.3.0 exposes no glyph-outline API (`Window::outline` builds a quad, not a
// glyph), so the bundled serif face is parsed with `ttf-parser` and the digit
// contours are stroked through `PathBuilder`. The bytes are the same subset that
// travels inside the binary, which keeps the numeral identical on a clean Windows
// install. Fallback is the solid `CHAPTER_INK` text handled by the caller.
use std::sync::OnceLock;

use gpui::{Path, PathBuilder, Pixels, Point, point, px};
use ttf_parser::{Face, OutlineBuilder};

/// Font units are tracked in `f32`; screen coordinates are produced by `pt()`.
struct Contours {
    builder: PathBuilder,
    scale: f32,
    /// Baseline sits at cap height so the glyph fills the box top-to-bottom.
    cap: f32,
    origin: Point<Pixels>,
}

impl Contours {
    fn pt(&self, x: f32, y: f32) -> Point<Pixels> {
        point(
            self.origin.x + px(x * self.scale),
            self.origin.y + px((self.cap - y) * self.scale),
        )
    }
}

impl OutlineBuilder for Contours {
    fn move_to(&mut self, x: f32, y: f32) {
        let p = self.pt(x, y);
        self.builder.move_to(p);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.pt(x, y);
        self.builder.line_to(p);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let end = self.pt(x, y);
        let ctrl = self.pt(x1, y1);
        self.builder.curve_to(end, ctrl);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let end = self.pt(x, y);
        let c1 = self.pt(x1, y1);
        let c2 = self.pt(x2, y2);
        self.builder.cubic_bezier_to(end, c1, c2);
    }

    fn close(&mut self) {
        self.builder.close();
    }
}

/// Serif face used for chapter numerals, parsed once from the shipped subset.
fn serif_face() -> Option<&'static Face<'static>> {
    static FACE: OnceLock<Option<Face<'static>>> = OnceLock::new();
    FACE.get_or_init(|| {
        let bytes: &'static [u8] = include_bytes!("../../assets/fonts/BanaPE-NotoSerifSC-VF.ttf");
        Face::parse(bytes, 0).ok()
    })
    .as_ref()
}

/// Cap height in font units; digits rest on the baseline and reach this height.
fn cap_units(face: &Face<'static>) -> f32 {
    face.capital_height().unwrap_or(face.ascender()).max(1) as f32
}

/// Build a stroked outline for `ch`, sized so the digit is `height` px tall and
/// drawn with its top-left corner at `origin`.
///
/// Returns `None` when the face is missing or the character has no glyph, which is
/// the caller's cue to fall back to solid text.
pub fn stroked_digit(
    ch: char,
    height: f32,
    stroke: Pixels,
    origin: Point<Pixels>,
) -> Option<(Path, f32)> {
    let face = serif_face()?;
    let glyph = face.glyph_index(ch)?;
    let cap = cap_units(face);
    let scale = height / cap;
    let mut contours = Contours {
        builder: PathBuilder::stroke(stroke),
        scale,
        cap,
        origin,
    };
    face.outline_glyph(glyph, &mut contours)?;
    let path = contours.builder.build().ok()?;
    let advance = face.glyph_hor_advance(glyph)? as f32 * scale;
    Some((path, advance))
}

/// Width a digit occupies at `height` px, used to reserve layout space before paint.
pub fn digit_width(ch: char, height: f32) -> f32 {
    let fallback = height * 0.62;
    let Some(face) = serif_face() else {
        return fallback;
    };
    let Some(glyph) = face.glyph_index(ch) else {
        return fallback;
    };
    match face.glyph_hor_advance(glyph) {
        Some(advance) => advance as f32 * (height / cap_units(face)),
        None => fallback,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::point;

    // Precondition: the serif subset ships with the crate and contains the ten digits.
    // Expected: every digit yields a non-empty stroked path with a plausible advance.
    // On failure the spread header silently loses its hollow numeral, which is the
    // signature element of the design, so the caller would fall back to solid text.
    #[test]
    fn digits_produce_outlines() {
        for ch in '0'..='9' {
            // `stroked_digit` returns `None` when the glyph or face is unusable.
            let (path, advance) = stroked_digit(ch, 132.0, px(2.), point(px(0.), px(0.)))
                .unwrap_or_else(|| panic!("digit {ch} has no outline"));
            let _ = path;
            assert!(
                advance > 40.0 && advance < 120.0,
                "digit {ch} advance {advance}"
            );
            assert!(digit_width(ch, 132.0) > 40.0);
        }
    }
}
