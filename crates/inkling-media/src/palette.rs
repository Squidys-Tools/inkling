use crate::thumbnail::validate_dimensions;
use image::{DynamicImage, GenericImageView};

const COLOR_FAMILIES: [&str; 12] = [
    "black", "white", "gray", "red", "brown", "orange", "yellow", "green", "teal", "blue",
    "purple", "pink",
];
const BUCKET_COUNT: usize = 8 * 8 * 8;
const BUCKET_CENTERS: [u8; 8] = [0x10, 0x30, 0x50, 0x70, 0x90, 0xB0, 0xD0, 0xF0];
const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

/// Named color family and fraction of pixels (`0.0..=1.0`) matching it.
#[derive(Debug, Clone, PartialEq)]
pub struct ColorCoverage {
    pub family: &'static str,
    pub coverage: f64,
}

/// Extracts dominant hex swatches (up to `max_swatches`) and color-family coverages
/// from a downsampled sample grid of `img` for color search and card accents.
#[must_use]
pub fn analyze_colors(
    img: &DynamicImage,
    max_swatches: usize,
) -> (Vec<String>, Vec<ColorCoverage>) {
    let (w, h) = img.dimensions();
    if validate_dimensions(w, h).is_err() {
        return (Vec::new(), Vec::new());
    }

    let mut total_visible = 0u64;
    let mut family_counts = [0u64; COLOR_FAMILIES.len()];
    let mut bucket_counts = [0u64; BUCKET_COUNT];

    if w <= 64 && h <= 64 {
        accumulate_pixels(
            img,
            &mut total_visible,
            &mut family_counts,
            &mut bucket_counts,
        );
    } else {
        accumulate_pixels_strided(
            img,
            w,
            h,
            &mut total_visible,
            &mut family_counts,
            &mut bucket_counts,
        );
    }

    if total_visible == 0 {
        return (Vec::new(), Vec::new());
    }

    let swatches = build_swatches(&bucket_counts, max_swatches);
    let coverages = build_coverages(&family_counts, total_visible);
    (swatches, coverages)
}

#[inline]
const fn classify_luma_index(v: u8) -> usize {
    if v <= 45 {
        0 // black
    } else if v >= 220 {
        1 // white
    } else {
        2 // gray
    }
}

#[inline]
const fn luma_bucket_index(v: u8) -> usize {
    let q = (v >> 5) as usize;
    (q << 6) | (q << 3) | q
}

#[inline]
fn sample_grid_dims(w: u32, h: u32) -> (usize, usize) {
    let max_dim = w.max(h);
    let sw = ((u64::from(w) * 64) / u64::from(max_dim)).max(1);
    let sh = ((u64::from(h) * 64) / u64::from(max_dim)).max(1);
    #[allow(clippy::cast_possible_truncation)]
    (sw as usize, sh as usize)
}

fn accumulate_pixels_strided(
    img: &DynamicImage,
    width: u32,
    height: u32,
    total_visible: &mut u64,
    family_counts: &mut [u64; COLOR_FAMILIES.len()],
    bucket_counts: &mut [u64; BUCKET_COUNT],
) {
    let (sw, sh) = sample_grid_dims(width, height);
    let wu = width as usize;
    let hu = height as usize;
    let mut xs = [0usize; 64];
    for (i, slot) in xs.iter_mut().take(sw).enumerate() {
        *slot = (i * wu) / sw;
    }
    match img {
        DynamicImage::ImageRgba8(rgba) => {
            let raw = rgba.as_raw();
            let row_stride = wu * 4;
            for sy in 0..sh {
                let row_off = ((sy * hu) / sh) * row_stride;
                for &px_x in &xs[..sw] {
                    let off = row_off + px_x * 4;
                    let alpha = raw[off + 3];
                    if alpha < 128 {
                        continue;
                    }
                    let red = raw[off];
                    let green = raw[off + 1];
                    let blue = raw[off + 2];
                    *total_visible += 1;
                    family_counts[classify_rgb_index(red, green, blue)] += 1;
                    bucket_counts[rgb_bucket_index(red, green, blue)] += 1;
                }
            }
        }
        DynamicImage::ImageRgb8(rgb) => {
            let raw = rgb.as_raw();
            let row_stride = wu * 3;
            *total_visible += (sw * sh) as u64;
            for sy in 0..sh {
                let row_off = ((sy * hu) / sh) * row_stride;
                for &px_x in &xs[..sw] {
                    let off = row_off + px_x * 3;
                    let red = raw[off];
                    let green = raw[off + 1];
                    let blue = raw[off + 2];
                    family_counts[classify_rgb_index(red, green, blue)] += 1;
                    bucket_counts[rgb_bucket_index(red, green, blue)] += 1;
                }
            }
        }
        DynamicImage::ImageLuma8(luma) => {
            let raw = luma.as_raw();
            *total_visible += (sw * sh) as u64;
            for sy in 0..sh {
                let row_off = ((sy * hu) / sh) * wu;
                for &px_x in &xs[..sw] {
                    let val = raw[row_off + px_x];
                    family_counts[classify_luma_index(val)] += 1;
                    bucket_counts[luma_bucket_index(val)] += 1;
                }
            }
        }
        other => {
            let thumb = other.thumbnail(64, 64);
            accumulate_pixels(&thumb, total_visible, family_counts, bucket_counts);
        }
    }
}

fn accumulate_pixels(
    img: &DynamicImage,
    total_visible: &mut u64,
    family_counts: &mut [u64; COLOR_FAMILIES.len()],
    bucket_counts: &mut [u64; BUCKET_COUNT],
) {
    match img {
        DynamicImage::ImageRgba8(rgba) => {
            let (pixels, _) = rgba.as_raw().as_chunks::<4>();
            for &[r, g, b, a] in pixels {
                if a < 128 {
                    continue;
                }
                *total_visible += 1;
                family_counts[classify_rgb_index(r, g, b)] += 1;
                bucket_counts[rgb_bucket_index(r, g, b)] += 1;
            }
        }
        DynamicImage::ImageRgb8(rgb) => {
            let (pixels, _) = rgb.as_raw().as_chunks::<3>();
            *total_visible += pixels.len() as u64;
            for &[r, g, b] in pixels {
                family_counts[classify_rgb_index(r, g, b)] += 1;
                bucket_counts[rgb_bucket_index(r, g, b)] += 1;
            }
        }
        DynamicImage::ImageLuma8(luma) => {
            let raw = luma.as_raw();
            *total_visible += raw.len() as u64;
            for &v in raw {
                family_counts[classify_luma_index(v)] += 1;
                bucket_counts[luma_bucket_index(v)] += 1;
            }
        }
        other => {
            let rgba = other.to_rgba8();
            let (pixels, _) = rgba.as_raw().as_chunks::<4>();
            for &[r, g, b, a] in pixels {
                if a < 128 {
                    continue;
                }
                *total_visible += 1;
                family_counts[classify_rgb_index(r, g, b)] += 1;
                bucket_counts[rgb_bucket_index(r, g, b)] += 1;
            }
        }
    }
}

#[must_use]
fn build_swatches(bucket_counts: &[u64; BUCKET_COUNT], max_swatches: usize) -> Vec<String> {
    if max_swatches == 0 {
        return Vec::new();
    }
    let capped_swatches = max_swatches.min(BUCKET_COUNT);
    let mut buckets = Vec::with_capacity(capped_swatches.max(16));
    for (idx, &count) in bucket_counts.iter().enumerate() {
        if count > 0 {
            buckets.push((idx, count));
        }
    }
    let cmp_bucket = |&(a_idx, a_cnt): &(usize, u64), &(b_idx, b_cnt): &(usize, u64)| {
        b_cnt.cmp(&a_cnt).then_with(|| a_idx.cmp(&b_idx))
    };
    let take_count = capped_swatches.min(buckets.len());
    if take_count < buckets.len() {
        buckets.select_nth_unstable_by(take_count, cmp_bucket);
        buckets.truncate(take_count);
    }
    buckets.sort_unstable_by(cmp_bucket);

    let mut swatches = Vec::with_capacity(take_count);
    for &(idx, _) in &buckets[..take_count] {
        let (r, g, b) = bucket_center_rgb(idx);
        swatches.push(format_hex_rgb(r, g, b));
    }
    swatches
}

#[must_use]
fn build_coverages(
    family_counts: &[u64; COLOR_FAMILIES.len()],
    total_visible: u64,
) -> Vec<ColorCoverage> {
    #[allow(clippy::cast_precision_loss)]
    let denom = total_visible as f64;
    let mut coverages = Vec::with_capacity(COLOR_FAMILIES.len());
    for (idx, &count) in family_counts.iter().enumerate() {
        if count == 0 {
            continue;
        }
        #[allow(clippy::cast_precision_loss)]
        let coverage = (count as f64) / denom;
        if coverage >= 0.05 {
            coverages.push(ColorCoverage {
                family: COLOR_FAMILIES[idx],
                coverage,
            });
        }
    }
    coverages.sort_by(|a, b| b.coverage.total_cmp(&a.coverage));
    coverages
}

#[must_use]
fn format_hex_rgb(r: u8, g: u8, b: u8) -> String {
    let bytes = [
        b'#',
        HEX_DIGITS[usize::from(r >> 4)],
        HEX_DIGITS[usize::from(r & 0x0F)],
        HEX_DIGITS[usize::from(g >> 4)],
        HEX_DIGITS[usize::from(g & 0x0F)],
        HEX_DIGITS[usize::from(b >> 4)],
        HEX_DIGITS[usize::from(b & 0x0F)],
    ];
    std::str::from_utf8(&bytes)
        .expect("hex rgb bytes are valid ASCII")
        .to_owned()
}

#[must_use]
const fn rgb_bucket_index(r: u8, g: u8, b: u8) -> usize {
    (((r >> 5) as usize) << 6) | (((g >> 5) as usize) << 3) | ((b >> 5) as usize)
}

#[must_use]
const fn bucket_center_rgb(idx: usize) -> (u8, u8, u8) {
    (
        BUCKET_CENTERS[(idx >> 6) & 0x07],
        BUCKET_CENTERS[(idx >> 3) & 0x07],
        BUCKET_CENTERS[idx & 0x07],
    )
}

/// Classifies an RGB pixel into one of the 12 canonical color families.
///
/// Near-neutral pixels (low RGB chroma `delta < 0.08`) are routed directly into
/// `black`, `gray`, or `white` by lightness so HSL saturation amplification near
/// the dark and light extremes never misclassifies off-whites or charcoals as hues.
#[inline]
#[must_use]
pub const fn classify_rgb(red: u8, green: u8, blue: u8) -> &'static str {
    COLOR_FAMILIES[classify_rgb_index(red, green, blue)]
}

#[inline]
#[must_use]
const fn classify_rgb_index(red: u8, green: u8, blue: u8) -> usize {
    let max_rg = if red >= green { red } else { green };
    let min_rg = if red <= green { red } else { green };
    let max_c = if max_rg >= blue { max_rg } else { blue };
    let min_c = if min_rg <= blue { min_rg } else { blue };
    let delta = (max_c - min_c) as i32;
    let sum = (max_c as u16) + (min_c as u16);

    // lightness = sum / 510: < 0.14 <=> sum <= 71
    if sum <= 71 {
        return 0; // black
    }
    // delta / 255 < 0.08 <=> delta <= 20
    if delta <= 20 {
        return if sum <= 91 {
            0 // black (lightness < 0.18)
        } else if sum >= 439 {
            1 // white (lightness > 0.86)
        } else {
            2 // gray
        };
    }
    // lightness > 0.90 && delta < 0.12 <=> sum >= 460 && delta <= 30
    if sum >= 460 && delta <= 30 {
        return 1; // white
    }
    // saturation = delta / (255 - |sum - 255|) < 0.15 <=> 20 * delta < 3 * sat_denom
    let sat_denom = (255 - sum.abs_diff(255)) as i32;
    if delta * 20 < 3 * sat_denom {
        return 2; // gray
    }

    // Dispatch directly by dominant channel sector (at most 2 integer comparisons per sector).
    if max_c == red {
        let diff = (green as i32) - (blue as i32);
        if diff >= 0 {
            if diff * 4 < delta {
                3 // red (hue < 15)
            } else if diff * 10 < 7 * delta {
                if sum <= 178 { 4 } else { 5 } // brown / orange (15 <= hue < 42)
            } else {
                6 // yellow (42 <= hue <= 60)
            }
        } else {
            let nd = -diff;
            if nd * 4 <= delta {
                3 // red (hue >= 345)
            } else if nd * 12 <= 11 * delta {
                11 // pink (305 <= hue < 345)
            } else {
                10 // purple (300 <= hue < 305)
            }
        }
    } else if max_c == green {
        let diff = (blue as i32) - (red as i32);
        if diff * 15 < -13 * delta {
            6 // yellow (60 <= hue < 68)
        } else if diff * 3 < 2 * delta {
            7 // green (68 <= hue < 160)
        } else {
            8 // teal (160 <= hue <= 180)
        }
    } else {
        let diff = (red as i32) - (green as i32);
        if diff * 3 < -2 * delta {
            8 // teal (180 <= hue < 200)
        } else if diff * 4 < delta {
            9 // blue (200 <= hue < 255)
        } else {
            10 // purple (255 <= hue <= 300)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{GrayImage, Luma, Rgb, RgbImage, Rgba, RgbaImage};

    fn reference_classify_rgb_f64(red: u8, green: u8, blue: u8) -> &'static str {
        let rf = f64::from(red);
        let gf = f64::from(green);
        let bf = f64::from(blue);
        let max = rf.max(gf).max(bf);
        let min = rf.min(gf).min(bf);
        let delta = max - min;
        let lightness = (max + min) / 510.0;

        if lightness < 0.14 {
            return "black";
        }
        if delta / 255.0 < 0.08 {
            return if lightness < 0.18 {
                "black"
            } else if lightness > 0.86 {
                "white"
            } else {
                "gray"
            };
        }
        if lightness > 0.90 && delta / 255.0 < 0.12 {
            return "white";
        }
        let saturation = (delta / 255.0) / (1.0 - (2.0 * lightness - 1.0).abs());
        if saturation < 0.15 {
            return "gray";
        }

        let mut hue = if red == green.max(blue).max(red) {
            60.0 * ((gf - bf) / delta)
        } else if green >= blue {
            60.0 * (((bf - rf) / delta) + 2.0)
        } else {
            60.0 * (((rf - gf) / delta) + 4.0)
        };
        if hue < 0.0 {
            hue += 360.0;
        }

        match hue {
            hue if !(15.0..345.0).contains(&hue) => "red",
            hue if hue < 42.0 => {
                if lightness < 0.35 {
                    "brown"
                } else {
                    "orange"
                }
            }
            hue if hue < 68.0 => "yellow",
            hue if hue < 160.0 => "green",
            hue if hue < 200.0 => "teal",
            hue if hue < 255.0 => "blue",
            hue if hue < 305.0 => "purple",
            _ => "pink",
        }
    }

    #[test]
    fn stack_histogram_ranks_multi_color_swatches_and_handles_fully_transparent_images() {
        let mut img = RgbaImage::new(40, 20);
        for (x, _, px) in img.enumerate_pixels_mut() {
            *px = if x < 28 {
                Rgba([220, 30, 30, 255]) // 70% red
            } else if x < 39 {
                Rgba([30, 190, 60, 255]) // 27.5% green
            } else {
                Rgba([20, 60, 230, 255]) // 2.5% blue (< 5% threshold)
            };
        }

        let (swatches, coverages) = analyze_colors(&DynamicImage::ImageRgba8(img), 2);
        assert_eq!(swatches.len(), 2);
        assert_eq!(swatches[0], "#d01010");
        assert_eq!(swatches[1], "#10b030");
        assert_eq!(coverages.len(), 2);
        assert_eq!(coverages[0].family, "red");
        assert_eq!(coverages[1].family, "green");

        let transparent =
            DynamicImage::ImageRgba8(RgbaImage::from_pixel(16, 16, Rgba([255, 0, 0, 0])));
        let (empty_swatches, empty_coverages) = analyze_colors(&transparent, 4);
        assert_eq!(empty_swatches.len(), 0);
        assert_eq!(empty_coverages.len(), 0);
    }

    #[test]
    fn integer_classify_rgb_matches_f64_reference_across_rgb_cube() {
        for r in (0..=255u8).step_by(9) {
            for g in (0..=255u8).step_by(9) {
                for b in (0..=255u8).step_by(9) {
                    assert_eq!(
                        classify_rgb(r, g, b),
                        reference_classify_rgb_f64(r, g, b),
                        "rgb=({r}, {g}, {b})"
                    );
                }
            }
        }
    }

    #[test]
    fn skips_transparent_pixels_early_and_handles_rgb_luma_and_zero_max_swatches() {
        let mut mixed = RgbaImage::new(20, 10);
        for (x, _, px) in mixed.enumerate_pixels_mut() {
            *px = if x < 15 {
                Rgba([240, 20, 20, 127]) // semi-transparent (< 128), must be ignored
            } else {
                Rgba([20, 80, 230, 128]) // visible (>= 128), blue
            };
        }
        let (swatches, coverages) = analyze_colors(&DynamicImage::ImageRgba8(mixed), 4);
        assert_eq!(swatches, vec!["#1050f0"]);
        assert_eq!(coverages.len(), 1);
        assert_eq!(coverages[0].family, "blue");

        let rgb = DynamicImage::ImageRgb8(RgbImage::from_pixel(32, 32, Rgb([20, 80, 230])));
        let (rgb_swatches, rgb_cov) = analyze_colors(&rgb, 0);
        assert_eq!(rgb_swatches.len(), 0);
        assert_eq!(rgb_cov[0].family, "blue");

        let gray = DynamicImage::ImageLuma8(GrayImage::from_pixel(32, 32, Luma([128])));
        let (gray_swatches, gray_cov) = analyze_colors(&gray, 2);
        assert_eq!(gray_swatches, vec!["#909090"]);
        assert_eq!(gray_cov[0].family, "gray");
    }

    #[test]
    fn rejects_zero_dimension_images_and_caps_extreme_swatch_requests() {
        let zero = DynamicImage::ImageRgba8(RgbaImage::new(0, 0));
        let (swatches, coverages) = analyze_colors(&zero, 4);
        assert_eq!(swatches.len(), 0);
        assert_eq!(coverages.len(), 0);

        let tiny = DynamicImage::ImageRgb8(RgbImage::from_pixel(4, 4, Rgb([20, 80, 230])));
        let (capped_swatches, capped_coverages) = analyze_colors(&tiny, usize::MAX);
        assert_eq!(capped_swatches, vec!["#1050f0"]);
        assert_eq!(capped_coverages.len(), 1);
    }
}
