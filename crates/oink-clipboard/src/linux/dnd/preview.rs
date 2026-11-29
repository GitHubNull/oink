//! Synthesized source-side drag artwork: X11 has no DragImageBits, so the
//! captured content itself becomes the peer's thumbnail. Shapes mirror the
//! Windows Shell preview (file cascade > image thumbnail > text bar). Runs on
//! the capture worker or the agent's preview path, never on the drag thread.
use oink_foundation::clipboard::{ClipData, FileEntry};
use oink_foundation::dnd::DragImage;

#[cfg(test)]
use super::ghost;
use super::preview_text;

/// Thumbnail box of the Windows `size()` helper.
const THUMB_W: f64 = 160.;
const THUMB_H: f64 = 80.;
/// Tile geometry of the Windows file cascade.
const TILE: i32 = 48;
const CASCADE: i32 = 4;
const MAX_TILES: usize = 9;

/// Straight-alpha RGBA pixels; encoded into the bounded PNG at the end.
pub(super) struct Canvas {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) rgba: Vec<u8>,
}

impl Canvas {
    pub(super) fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            rgba: vec![0; (width * height * 4) as usize],
        }
    }

    pub(super) fn fill(&mut self, color: [u8; 4]) {
        for px in self.rgba.as_chunks_mut::<4>().0 {
            *px = color;
        }
    }

    pub(super) fn put(&mut self, x: i32, y: i32, color: [u8; 4]) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let at = ((y as u32 * self.width + x as u32) * 4) as usize;
        self.rgba[at..at + 4].copy_from_slice(&color);
    }

    pub(super) fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: [u8; 4]) {
        for yy in y..y + h {
            for xx in x..x + w {
                self.put(xx, yy, color);
            }
        }
    }

    /// Darken one pixel by glyph coverage; overlapping edges never lighten.
    pub(super) fn blend_dark(&mut self, x: i32, y: i32, coverage: f32) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let at = ((y as u32 * self.width + x as u32) * 4) as usize;
        let shade = (255. * (1. - coverage.clamp(0., 1.))) as u8;
        for c in 0..3 {
            self.rgba[at + c] = self.rgba[at + c].min(shade);
        }
        self.rgba[at + 3] = 255;
    }
}

/// Artwork for one captured drag; None when nothing visual applies. The
/// branch order matches the Windows preview: files win over images over text.
pub(super) fn synthesize(items: &[ClipData]) -> Option<DragImage> {
    let canvas = files_artwork(items)
        .or_else(|| png_artwork(items))
        .or_else(|| text_artwork(items))?;
    encode(canvas)
}

fn files_artwork(items: &[ClipData]) -> Option<Canvas> {
    let entries = items
        .iter()
        .find_map(|item| match item {
            ClipData::Files(entries) => Some(entries.clone()),
            _ => None,
        })
        .or_else(|| crate::dnd::preview::metadata(items))?;
    let tops: Vec<&FileEntry> = entries.iter().filter(|e| !e.path.contains('/')).take(MAX_TILES).collect();
    if tops.is_empty() {
        return None;
    }
    let side = TILE + (tops.len() as i32 - 1) * CASCADE;
    let mut canvas = Canvas::new(side as u32, side as u32);
    for (n, entry) in tops.iter().enumerate().rev() {
        let at = n as i32 * CASCADE;
        if entry.is_dir {
            draw_folder(&mut canvas, at, at);
        } else {
            draw_document(&mut canvas, at, at);
        }
    }
    Some(canvas)
}

/// Flat document glyph: gray-bordered white page, folded corner, text lines.
fn draw_document(canvas: &mut Canvas, x: i32, y: i32) {
    const BORDER: [u8; 4] = [0x9A, 0xA0, 0xA6, 255];
    const FILL: [u8; 4] = [255, 255, 255, 255];
    const FOLD: [u8; 4] = [0xE0, 0xE3, 0xE8, 255];
    const LINE: [u8; 4] = [0xC9, 0xCD, 0xD3, 255];
    canvas.rect(x + 10, y + 4, 28, 40, BORDER);
    canvas.rect(x + 11, y + 5, 26, 38, FILL);
    // Fold: a filled top-right triangle with its diagonal edge.
    for dy in 0..8 {
        for dx in 0..8 - dy {
            canvas.put(x + 36 - dx, y + 5 + dy, FOLD);
        }
        canvas.put(x + 36 - (7 - dy), y + 5 + dy, BORDER);
    }
    for (n, width) in [20, 20, 20, 14].iter().enumerate() {
        canvas.rect(x + 14, y + 16 + n as i32 * 6, *width, 2, LINE);
    }
}

/// Flat folder glyph: amber tab behind a lighter front flap.
fn draw_folder(canvas: &mut Canvas, x: i32, y: i32) {
    const OUTLINE: [u8; 4] = [0xB0, 0x7E, 0x28, 255];
    const BACK: [u8; 4] = [0xE0, 0xA9, 0x40, 255];
    const FRONT: [u8; 4] = [0xF2, 0xC4, 0x5F, 255];
    canvas.rect(x + 4, y + 6, 16, 6, OUTLINE);
    canvas.rect(x + 5, y + 7, 14, 5, BACK);
    canvas.rect(x + 4, y + 10, 40, 32, OUTLINE);
    canvas.rect(x + 5, y + 11, 38, 30, BACK);
    canvas.rect(x + 4, y + 14, 40, 28, OUTLINE);
    canvas.rect(x + 5, y + 15, 38, 26, FRONT);
}

/// The dragged image scaled into the shared thumbnail box, nearest neighbor.
fn png_artwork(items: &[ClipData]) -> Option<Canvas> {
    let png = items.iter().find_map(|item| match item {
        ClipData::Png(bytes) => Some(bytes),
        _ => None,
    })?;
    let (width, height, rgba) = decode_source(png)?;
    let scale = (THUMB_W / f64::from(width.max(1)))
        .min(THUMB_H / f64::from(height.max(1)))
        .min(1.);
    let out_w = (f64::from(width) * scale).round().max(1.) as u32;
    let out_h = (f64::from(height) * scale).round().max(1.) as u32;
    let mut canvas = Canvas::new(out_w, out_h);
    for oy in 0..out_h {
        let sy = u64::from(oy) * u64::from(height) / u64::from(out_h);
        for ox in 0..out_w {
            let sx = u64::from(ox) * u64::from(width) / u64::from(out_w);
            let at = ((sy as u32 * width + sx as u32) * 4) as usize;
            canvas.put(
                ox as i32,
                oy as i32,
                [rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3]],
            );
        }
    }
    Some(canvas)
}

/// Source artwork accepts larger images than a DragImage may carry (the
/// output is what gets bounded). Mirrors the Windows source cap: 8192 per
/// side, 32M pixels; the header check gates the pixel buffer allocation.
const SOURCE_SIDE: u64 = 8192;
const SOURCE_PIXELS: u64 = 32 * 1024 * 1024;

fn decode_source(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let header = decoder.read_header_info().ok()?;
    if u64::from(header.width) > SOURCE_SIDE
        || u64::from(header.height) > SOURCE_SIDE
        || u64::from(header.width) * u64::from(header.height) > SOURCE_PIXELS
    {
        return None;
    }
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    let count = info.width as usize * info.height as usize;
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => buf
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => buf
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Grayscale => buf.iter().flat_map(|&v| [v, v, v, 255]).collect(),
        png::ColorType::Indexed => return None,
    };
    (rgba.len() == count * 4).then_some((info.width, info.height, rgba))
}

fn text_artwork(items: &[ClipData]) -> Option<Canvas> {
    let text = items.iter().find_map(|item| match item {
        ClipData::Text(text) => Some(text),
        _ => None,
    })?;
    Some(preview_text::render(text))
}

/// Bounded PNG with the logical size equal to the pixel size at hotspot 0,0
/// (the cursor sits on the artwork's top-left corner, Shell-style).
fn encode(canvas: Canvas) -> Option<DragImage> {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, canvas.width, canvas.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(&canvas.rgba).ok()?;
    }
    let image = DragImage {
        png: std::sync::Arc::new(bytes),
        width: f64::from(canvas.width),
        height: f64::from(canvas.height),
        hotspot_x: 0.,
        hotspot_y: 0.,
    };
    image.valid().then_some(image)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decoded(image: &DragImage) -> (u32, u32) {
        let (width, height, _) = ghost::decode(&image.png).expect("synthesized PNG decodes");
        (width, height)
    }

    fn file(path: &str, is_dir: bool) -> FileEntry {
        FileEntry {
            path: path.into(),
            is_dir,
            size: 0,
            modified_ms: None,
            local_path: None,
        }
    }

    #[test]
    fn file_lists_become_a_cascade_of_top_level_tiles() {
        let items = vec![ClipData::Files(vec![
            file("a.txt", false),
            file("b", true),
            file("b/nested.txt", false),
        ])];
        let image = synthesize(&items).expect("file artwork");
        assert!(image.valid());
        // Two top-level entries: one 48px tile plus one 4px cascade step.
        assert_eq!(decoded(&image), (52, 52));
        assert_eq!((image.width, image.height), (52., 52.));
        assert_eq!((image.hotspot_x, image.hotspot_y), (0., 0.));
    }

    #[test]
    fn nested_only_file_lists_have_no_artwork() {
        let items = vec![ClipData::Files(vec![file("b/nested.txt", false)])];
        assert!(synthesize(&items).is_none());
    }

    #[test]
    fn a_small_png_stays_unscaled_and_a_large_one_fits_the_box() {
        let small = vec![ClipData::Png(crate::dnd::preview::asymmetric_png())];
        let image = synthesize(&small).expect("png artwork");
        assert_eq!(decoded(&image), (3, 2));
        let mut big = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut big, 640, 320);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&vec![0xAB; 640 * 320 * 4]).unwrap();
        }
        let image = synthesize(&[ClipData::Png(big)]).expect("scaled png artwork");
        assert_eq!(decoded(&image), (160, 80));
        assert!(image.valid());
    }

    #[test]
    fn text_becomes_an_opaque_bar_even_without_content() {
        for text in ["hello drag", ""] {
            let image = synthesize(&[ClipData::Text(text.into())]).expect("text artwork");
            assert_eq!(decoded(&image), (160, 32));
            let (_, _, rgba) = ghost::decode(&image.png).unwrap();
            assert!(rgba.as_chunks::<4>().0.iter().all(|px| px[3] == 255), "{text:?}");
        }
    }

    #[test]
    fn files_win_over_images_and_images_over_text() {
        let files = ClipData::Files(vec![file("a.txt", false)]);
        let png = ClipData::Png(crate::dnd::preview::asymmetric_png());
        let text = ClipData::Text("hello".into());
        let image = synthesize(&[png.clone(), text.clone(), files]).unwrap();
        assert_eq!(decoded(&image), (48, 48));
        let image = synthesize(&[text, png]).unwrap();
        assert_eq!(decoded(&image), (3, 2));
    }
}
