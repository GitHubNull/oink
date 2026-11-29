//! Text drag artwork: an opaque white bar with one rendered excerpt line.
//! Fonts load from the system at runtime (never bundled); when no usable font
//! exists the excerpt degrades to generic strokes on the same opaque bar.
use std::sync::OnceLock;

use ab_glyph::{Font, FontVec, GlyphId, PxScale, ScaleFont};

use super::preview::Canvas;

const BAR_W: u32 = 160;
const BAR_H: u32 = 32;
const FONT_PX: f32 = 16.;
const PAD: i32 = 4;
/// Windows preview parity: 80 flattened characters at most.
const MAX_CHARS: usize = 80;

/// Latin-first candidates; the CJK list joins them when the excerpt needs it.
const LATIN_FONTS: &[&str] = &[
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    "/usr/share/fonts/truetype/freefont/FreeSans.ttf",
    "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf",
];
/// Collections load the first face covering common Han ideographs; regional
/// variant differences are indistinguishable at preview size.
const CJK_FONTS: &[&str] = &[
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
    "/usr/share/fonts/truetype/arphic/uming.ttc",
    "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
];

/// The opaque excerpt bar; also the fallback when the text is empty.
pub(super) fn render(text: &str) -> Canvas {
    let mut canvas = Canvas::new(BAR_W, BAR_H);
    canvas.fill([255, 255, 255, 255]);
    let line = text_line(text);
    if line.is_empty() {
        return canvas;
    }
    match font(needs_cjk(&line)) {
        Some(font) => draw_line(&mut canvas, font, &line),
        None => strokes(&mut canvas),
    }
    canvas
}

/// The Windows text_preview transform: flatten whitespace, bound the length.
fn text_line(text: &str) -> String {
    text.chars()
        .take(MAX_CHARS)
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .collect()
}

/// Han ideographs, kana and CJK punctuation need a CJK-capable face.
fn needs_cjk(line: &str) -> bool {
    line.chars().any(|c| {
        ('\u{2E80}'..='\u{9FFF}').contains(&c)
            || ('\u{F900}'..='\u{FAFF}').contains(&c)
            || ('\u{3000}'..='\u{30FF}').contains(&c)
    })
}

fn font(needs_cjk: bool) -> Option<&'static FontVec> {
    static LATIN: OnceLock<Option<FontVec>> = OnceLock::new();
    static CJK: OnceLock<Option<FontVec>> = OnceLock::new();
    let slot = if needs_cjk { &CJK } else { &LATIN };
    slot.get_or_init(|| load_font(needs_cjk)).as_ref()
}

fn load_font(needs_cjk: bool) -> Option<FontVec> {
    let paths: Vec<&str> = if needs_cjk {
        CJK_FONTS.iter().chain(LATIN_FONTS).copied().collect()
    } else {
        LATIN_FONTS.iter().chain(CJK_FONTS).copied().collect()
    };
    paths.into_iter().find_map(|path| {
        let data = std::fs::read(path).ok()?;
        // Collections: probe face indices until the parser runs out of faces.
        (0..8).find_map(|index| {
            FontVec::try_from_vec_and_index(data.clone(), index)
                .ok()
                .filter(|font| !needs_cjk || font.glyph_id('中') != GlyphId(0))
        })
    })
}

/// One line, vertically centered, clipped with an ellipsis at the right pad.
fn draw_line(canvas: &mut Canvas, font: &FontVec, line: &str) {
    let scale = PxScale::from(FONT_PX);
    let scaled = font.as_scaled(scale);
    let limit = BAR_W as f32 - 2. * PAD as f32;
    let mut glyphs: Vec<(GlyphId, f32)> = Vec::new();
    let mut width = 0f32;
    for ch in line.chars() {
        let id = font.glyph_id(ch);
        glyphs.push((id, width));
        width += scaled.h_advance(id);
    }
    if width > limit {
        let ellipsis = font.glyph_id('…');
        let keep = limit - scaled.h_advance(ellipsis);
        let mut used = 0f32;
        let mut cut = glyphs.len();
        for (n, (id, _)) in glyphs.iter().enumerate() {
            let next = used + scaled.h_advance(*id);
            if next > keep {
                cut = n;
                break;
            }
            used = next;
        }
        glyphs.truncate(cut);
        glyphs.push((ellipsis, used));
    }
    let baseline = ((BAR_H as f32 - (scaled.ascent() - scaled.descent())) / 2. + scaled.ascent()).round();
    for (id, x) in glyphs {
        let glyph = id.with_scale_and_position(scale, ab_glyph::point(PAD as f32 + x, baseline));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            outlined.draw(|gx, gy, coverage| {
                canvas.blend_dark(bounds.min.x as i32 + gx as i32, bounds.min.y as i32 + gy as i32, coverage);
            });
        }
    }
}

/// Fontless degradation: the same opaque bar with generic excerpt strokes.
fn strokes(canvas: &mut Canvas) {
    for (n, width) in [120i32, 132, 96].iter().enumerate() {
        canvas.rect(PAD, 8 + n as i32 * 7, *width, 3, [0xC9, 0xCD, 0xD3, 255]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_excerpt_flattens_whitespace_and_bounds_the_length() {
        assert_eq!(text_line("a\tb\nc"), "a b c");
        let long: String = std::iter::repeat_n('x', 200).collect();
        assert_eq!(text_line(&long).chars().count(), MAX_CHARS);
        assert_eq!(text_line(""), "");
    }

    #[test]
    fn cjk_detection_covers_ideographs_and_kana_only() {
        assert!(needs_cjk("中文"));
        assert!(needs_cjk("かな"));
        assert!(needs_cjk("、"));
        assert!(!needs_cjk("plain ascii é ü"));
    }

    #[test]
    fn every_render_is_an_opaque_bar_with_visible_marks() {
        // Deterministic with or without system fonts: glyphs or the strokes
        // fallback both leave non-white pixels inside the opaque bar.
        for text in ["hello drag", "拖拽预览", ""] {
            let canvas = render(text);
            assert_eq!((canvas.width, canvas.height), (BAR_W, BAR_H));
            let pixels: Vec<[u8; 4]> = canvas.rgba.as_chunks::<4>().0.to_vec();
            assert!(pixels.iter().all(|px| px[3] == 255), "{text:?} not opaque");
            if !text.is_empty() {
                assert!(pixels.iter().any(|px| px[0] != 255), "{text:?} left no marks");
            }
        }
    }

    #[test]
    fn a_long_line_stays_inside_the_bar() {
        let long: String = std::iter::repeat_n('界', MAX_CHARS).collect();
        for text in [long, "x".repeat(400)] {
            let canvas = render(&text);
            // The right pad column stays white: nothing bleeds past the clip.
            for y in 0..BAR_H {
                let at = ((y * BAR_W + BAR_W - 1) * 4) as usize;
                assert_eq!(&canvas.rgba[at..at + 3], [255, 255, 255], "y={y}");
            }
        }
    }
}
