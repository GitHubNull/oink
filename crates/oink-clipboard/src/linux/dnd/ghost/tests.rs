use super::*;

fn png_with(width: u32, height: u32, pixels: &[[u8; 4]]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        let data: Vec<u8> = pixels.iter().flat_map(|p| p.to_vec()).collect();
        writer.write_image_data(&data).unwrap();
    }
    out
}

fn image(png: Vec<u8>, width: f64, height: f64, hx: f64, hy: f64) -> DragImage {
    DragImage {
        png: std::sync::Arc::new(png),
        width,
        height,
        hotspot_x: hx,
        hotspot_y: hy,
    }
}

#[test]
fn opaque_pixel_passes_through_unchanged() {
    let png = png_with(1, 1, &[[255, 255, 255, 255]]);
    let prepared = prepare(&image(png, 1.0, 1.0, 0.0, 0.0)).unwrap();
    assert_eq!((prepared.width, prepared.height), (1, 1));
    assert_eq!(prepared.pixels, vec![0xFFFF_FFFF]);
    assert_eq!(prepared.hotspot, (0.0, 0.0));
}

#[test]
fn translucent_channels_premultiply_with_rounding() {
    let png = png_with(3, 1, &[[255, 0, 0, 128], [1, 1, 1, 128], [9, 200, 30, 0]]);
    let prepared = prepare(&image(png, 3.0, 1.0, 1.0, 0.0)).unwrap();
    assert_eq!(
        prepared.pixels,
        vec![0x8080_0000, 0x8001_0101, 0x0000_0000]
    );
}

#[test]
fn logical_size_scales_with_nearest_neighbor() {
    let png = png_with(2, 2, &[[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255], [9, 9, 9, 255]]);
    let prepared = prepare(&image(png, 4.0, 4.0, 2.0, 2.0)).unwrap();
    assert_eq!((prepared.width, prepared.height), (4, 4));
    let at = |x: usize, y: usize| prepared.pixels[y * 4 + x];
    assert_eq!(at(0, 0), 0xFFFF_0000);
    assert_eq!(at(1, 1), 0xFFFF_0000);
    assert_eq!(at(2, 0), 0xFF00_FF00);
    assert_eq!(at(0, 2), 0xFF00_00FF);
    assert_eq!(at(3, 3), 0xFF09_0909);
}

#[test]
fn fractional_logical_size_rounds_and_clamps_the_hotspot() {
    let png = png_with(2, 2, &[[1, 2, 3, 255]; 4]);
    let prepared = prepare(&image(png.clone(), 1.6, 0.4, 1.6, 0.4)).unwrap();
    assert_eq!((prepared.width, prepared.height), (2, 1));
    assert_eq!(prepared.hotspot, (1.6, 0.4));
    // A hotspot inside the declared size can exceed the rounded pixel size.
    let prepared = prepare(&image(png, 8.4, 8.4, 8.4, 8.4)).unwrap();
    assert_eq!((prepared.width, prepared.height), (8, 8));
    assert_eq!(prepared.hotspot, (8.0, 8.0));
}

#[test]
fn invalid_envelope_and_broken_png_are_rejected() {
    let png = png_with(1, 1, &[[255, 255, 255, 255]]);
    assert!(prepare(&image(png.clone(), 1.0, 1.0, 2.0, 0.0)).is_none());
    assert!(prepare(&image(png, 1.0, f64::NAN, 0.0, 0.0)).is_none());
    assert!(prepare(&image(b"not a png at all".to_vec(), 8.0, 8.0, 0.0, 0.0)).is_none());
    let truncated = png_with(4, 4, &[[7, 7, 7, 255]; 16]);
    assert!(prepare(&image(truncated[..40].to_vec(), 4.0, 4.0, 0.0, 0.0)).is_none());
}

#[test]
fn grayscale_and_rgb_expand_to_rgba() {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, 2, 1);
        encoder.set_color(png::ColorType::Grayscale);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[10, 200]).unwrap();
    }
    let prepared = prepare(&image(out, 2.0, 1.0, 0.0, 0.0)).unwrap();
    assert_eq!(prepared.pixels, vec![0xFF0A_0A0A, 0xFFC8_C8C8]);
}

#[test]
fn origin_offsets_the_window_by_the_hotspot() {
    assert_eq!(origin((100, 100), (4.0, 4.0)), (96, 96));
    assert_eq!(origin((0, 0), (8.0, 8.0)), (-8, -8));
    assert_eq!(origin((10, 10), (4.5, 4.4)), (6, 6));
}