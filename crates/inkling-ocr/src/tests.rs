use super::decode::read_size;
use super::*;
use image::DynamicImage;
use image::{ImageBuffer, ImageFormat, Rgba};
use std::io::Cursor;

fn png(image: &DynamicImage) -> Vec<u8> {
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, ImageFormat::Png).expect("png");
    out.into_inner()
}

#[test]
fn decodes_to_colour_with_clear_areas_filled_white() {
    let mut image = ImageBuffer::from_pixel(8, 4, Rgba([0_u8, 0, 0, 0]));
    image.put_pixel(1, 1, Rgba([0, 0, 0, 255]));
    image.put_pixel(2, 2, Rgba([200, 40, 0, 255]));
    let flat = decode_for_ocr(&png(&DynamicImage::ImageRgba8(image))).expect("decode");
    assert_eq!(flat.dimensions(), (8, 4));
    assert_eq!(flat.get_pixel(0, 0).0, [255, 255, 255]);
    assert_eq!(flat.get_pixel(1, 1).0, [0, 0, 0]);
    assert_eq!(flat.get_pixel(2, 2).0, [200, 40, 0]);
}

fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

#[test]
fn refuses_empty_corrupt_and_oversized_pictures_before_decoding_them() {
    assert!(matches!(decode_for_ocr(&[]), Err(OcrError::EmptyImage)));
    assert!(matches!(
        decode_for_ocr(b"corrupt"),
        Err(OcrError::Decode(_))
    ));
    assert!(matches!(
        decode_for_ocr(&vec![0; MAX_OCR_IMAGE_BYTES + 1]),
        Err(OcrError::ImageTooLarge { .. })
    ));
    assert!(matches!(
        validate_image_dimensions(0, 100),
        Err(OcrError::InvalidDimensions)
    ));
    assert!(matches!(
        validate_image_dimensions(MAX_OCR_IMAGE_DIMENSION + 1, 64),
        Err(OcrError::DimensionsTooLarge { .. })
    ));

    // A tiny file whose header claims a huge picture.
    let mut bomb = png(&DynamicImage::new_rgb8(16, 16));
    bomb[16..20].copy_from_slice(&12_000_u32.to_be_bytes());
    bomb[20..24].copy_from_slice(&12_000_u32.to_be_bytes());
    let crc = crc32_ieee(&bomb[12..29]);
    bomb[29..33].copy_from_slice(&crc.to_be_bytes());
    assert!(matches!(
        decode_for_ocr(&bomb),
        Err(OcrError::DimensionsTooLarge { width: 12_000, .. })
    ));
}

#[test]
fn shrinks_large_pictures_but_keeps_long_pages_wide_enough_to_read() {
    assert_eq!(read_size(1_920, 1_080), (1_920, 1_080));
    let (width, height) = read_size(8_000, 6_000);
    assert!(u64::from(width) * u64::from(height) <= MOST_READ_PIXELS);
    // A long page stops shrinking at the narrowest width it can be read at.
    assert_eq!(read_size(1_200, 16_000), (1_000, 13_333));
    assert_eq!(read_size(1_000, 16_000), (1_000, 16_000));
}

#[test]
fn every_pixel_of_a_picture_is_judged_by_one_tile_that_sees_around_it() {
    let (width, height) = (2_000, 3_500);
    let tiles = tiles(width, height);
    assert!(tiles.len() > 1);
    for x in (0..width).step_by(37) {
        for y in (0..height).step_by(41) {
            let owners: Vec<_> = tiles
                .iter()
                .filter(|t| {
                    (t.across.0..t.across.1).contains(&x) && (t.down.0..t.down.1).contains(&y)
                })
                .collect();
            assert_eq!(owners.len(), 1, "{x},{y}");
            let (left, top, tile_width, tile_height) = owners[0].search;
            assert!(tile_width <= CORE + 2 * MARGIN && tile_height <= CORE + 2 * MARGIN);
            assert!(x >= left && x < left + tile_width);
            assert!(y >= top && y < top + tile_height);
        }
    }
}

#[test]
fn enlarges_small_pictures_for_the_finder_within_bounds() {
    assert!((finder_scale(1_920, 1_080) - 1.0).abs() < f32::EPSILON);
    assert!((finder_scale(1_000, 368) - 2.0).abs() < 0.001);
    // A thin strip stops at the largest enlargement.
    assert!((finder_scale(900, 40) - MOST_ENLARGED).abs() < f32::EPSILON);
    // A long narrow page is not enlarged past the pixel budget.
    let scale = finder_scale(400, 16_000);
    assert!(scale * scale * 400.0 * 16_000.0 <= MOST_SEARCHED_PIXELS * 1.001);
}

#[test]
fn finds_sure_lines_and_ignores_blank_paper_and_faint_speckles() {
    let (width, height) = (200, 100);
    let mut scores = vec![0.21_f32; width * height];
    let mut mark = |left: usize, top: usize, score: f32| {
        for y in top..top + 12 {
            for x in left..left + 40 {
                scores[y * width + x] = score;
            }
        }
    };
    mark(10, 10, 0.99);
    mark(100, 60, 0.4);
    let lines = lines_in(&scores, width, height);
    assert_eq!(lines.len(), 1);
    let line = Line::of(&lines[0]);
    assert!((line.center.x - 30.).abs() < 2. && (line.center.y - 16.).abs() < 2.);
    // Read left to right, and grown to take in the whole of the letters.
    assert!(line.along.x > 0.99);
    assert!(line.length > 50. && line.height > 25. && line.height < line.length);
}

#[test]
fn a_box_on_its_side_is_read_downwards() {
    let upright = RotatedRect::new(PointF::from_yx(50., 10.), Vec2::from_xy(0., -1.), 12., 80.);
    let line = Line::of(&upright);
    assert!(line.along.y > 0.99);
    assert!((line.length - 80.).abs() < 0.01 && (line.height - 12.).abs() < 0.01);
}

#[test]
fn spells_repeats_once_and_knows_how_sure_it_was() {
    // Classes: nothing, "a", "é", space.
    let step = |class: usize, sureness: f32| {
        let mut step = [0.0_f32; 4];
        step[class] = sureness;
        step
    };
    let steps = [
        step(1, 0.9),
        step(1, 0.9),
        step(0, 1.0),
        step(1, 0.7),
        step(3, 0.8),
        step(2, 0.6),
    ]
    .concat();
    let (text, sureness) = spell(&steps, &["a", "é"]);
    assert_eq!(text, "aa é");
    assert!((sureness - 0.75).abs() < 0.001);
}

#[test]
fn rows_read_left_to_right_and_top_to_bottom() {
    let line = |x: f32, y: f32| Line {
        center: PointF::from_yx(y, x),
        along: Vec2::from_xy(1., 0.),
        length: 40.,
        height: 20.,
    };
    let text = in_reading_order(vec![
        (line(20., 60.), "second".to_owned()),
        (line(200., 12.), "right".to_owned()),
        (line(20., 16.), "left".to_owned()),
    ]);
    assert_eq!(text, "left right\nsecond");
}
