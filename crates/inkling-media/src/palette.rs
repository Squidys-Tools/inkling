use image::DynamicImage;

const COLOR_FAMILIES: [&str; 12] = [
    "black", "white", "gray", "red", "brown", "orange", "yellow", "green", "teal", "blue",
    "purple", "pink",
];
const BUCKET_COUNT: usize = 8 * 8 * 8;
const BUCKET_CENTERS: [u8; 8] = [0x10, 0x30, 0x50, 0x70, 0x90, 0xB0, 0xD0, 0xF0];

/// Named color family and fraction of pixels (`0.0..=1.0`) matching it.
#[derive(Debug, Clone, PartialEq)]
pub struct ColorCoverage {
    pub family: &'static str,
    pub coverage: f64,
}

/// Extracts dominant hex swatches (up to `max_swatches`) and color-family coverages
/// from a downsampled copy of `img` for color search and card accents.
#[must_use]
pub fn analyze_colors(
    img: &DynamicImage,
    max_swatches: usize,
) -> (Vec<String>, Vec<ColorCoverage>) {
    let sample = img.thumbnail(64, 64).to_rgba8();
    let mut total_visible = 0u64;
    let mut family_counts = [0u64; COLOR_FAMILIES.len()];
    let mut bucket_counts = [0u64; BUCKET_COUNT];

    for pixel in sample.pixels() {
        let [r, g, b, a] = pixel.0;
        if a < 128 {
            continue;
        }
        total_visible += 1;
        family_counts[classify_rgb_index(r, g, b)] += 1;
        bucket_counts[rgb_bucket_index(r, g, b)] += 1;
    }

    if total_visible == 0 {
        return (Vec::new(), Vec::new());
    }

    let mut buckets: Vec<(usize, u64)> = bucket_counts
        .into_iter()
        .enumerate()
        .filter(|&(_, count)| count > 0)
        .collect();
    buckets.sort_by_key(|&(idx, count)| (std::cmp::Reverse(count), idx));
    let swatches: Vec<String> = buckets
        .into_iter()
        .take(max_swatches)
        .map(|(idx, _)| {
            let (r, g, b) = bucket_center_rgb(idx);
            format!("#{r:02x}{g:02x}{b:02x}")
        })
        .collect();

    #[allow(clippy::cast_precision_loss)]
    let denom = total_visible as f64;
    let mut coverages: Vec<ColorCoverage> = family_counts
        .into_iter()
        .enumerate()
        .filter(|&(_, count)| count > 0)
        .map(|(idx, count)| {
            #[allow(clippy::cast_precision_loss)]
            let coverage = (count as f64) / denom;
            ColorCoverage {
                family: COLOR_FAMILIES[idx],
                coverage,
            }
        })
        .filter(|c| c.coverage >= 0.05)
        .collect();
    coverages.sort_by(|a, b| b.coverage.total_cmp(&a.coverage));

    (swatches, coverages)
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
#[must_use]
pub fn classify_rgb(red: u8, green: u8, blue: u8) -> &'static str {
    COLOR_FAMILIES[classify_rgb_index(red, green, blue)]
}

#[must_use]
fn classify_rgb_index(red: u8, green: u8, blue: u8) -> usize {
    let rf = f32::from(red) / 255.0;
    let gf = f32::from(green) / 255.0;
    let bf = f32::from(blue) / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let delta = max - min;
    let lightness = f32::midpoint(max, min);

    if lightness < 0.14 {
        return 0; // black
    }
    if delta < 0.08 {
        return if lightness < 0.18 {
            0 // black
        } else if lightness > 0.86 {
            1 // white
        } else {
            2 // gray
        };
    }
    if lightness > 0.90 && delta < 0.12 {
        return 1; // white
    }
    let saturation = delta / (1.0 - (2.0 * lightness - 1.0).abs());
    if saturation < 0.15 {
        return 2; // gray
    }

    let mut hue = if (max - rf).abs() < f32::EPSILON {
        60.0 * (((gf - bf) / delta) % 6.0)
    } else if (max - gf).abs() < f32::EPSILON {
        60.0 * (((bf - rf) / delta) + 2.0)
    } else {
        60.0 * (((rf - gf) / delta) + 4.0)
    };
    if hue < 0.0 {
        hue += 360.0;
    }

    match hue {
        hue if !(15.0..345.0).contains(&hue) => 3, // red
        hue if hue < 42.0 => {
            if lightness < 0.35 {
                4 // brown
            } else {
                5 // orange
            }
        }
        hue if hue < 68.0 => 6,   // yellow
        hue if hue < 160.0 => 7,  // green
        hue if hue < 200.0 => 8,  // teal
        hue if hue < 255.0 => 9,  // blue
        hue if hue < 305.0 => 10, // purple
        _ => 11,                  // pink
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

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
}
