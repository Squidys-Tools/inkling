use image::DynamicImage;
use std::collections::HashMap;

/// Named color family and fraction of pixels (`0.0..=1.0`) matching it.
#[derive(Debug, Clone, PartialEq)]
pub struct ColorCoverage {
    pub family: &'static str,
    pub coverage: f64,
}

/// Extracts dominant hex swatches (up to `max_swatches`) and color-family coverages
/// from a downsampled copy of `img` for color search and card accents.
pub fn analyze_colors(
    img: &DynamicImage,
    max_swatches: usize,
) -> (Vec<String>, Vec<ColorCoverage>) {
    let sample = img.thumbnail(64, 64).to_rgba8();
    let mut total_visible = 0u64;
    let mut family_counts: HashMap<&'static str, u64> = HashMap::new();
    let mut bucket_counts: HashMap<(u8, u8, u8), u64> = HashMap::new();

    for pixel in sample.pixels() {
        let [r, g, b, a] = pixel.0;
        if a < 128 {
            continue;
        }
        total_visible += 1;
        let family = classify_rgb(r, g, b);
        *family_counts.entry(family).or_insert(0) += 1;
        let bucket = (r & 0xE0, g & 0xE0, b & 0xE0);
        *bucket_counts.entry(bucket).or_insert(0) += 1;
    }

    if total_visible == 0 {
        return (Vec::new(), Vec::new());
    }

    let mut buckets: Vec<((u8, u8, u8), u64)> = bucket_counts.into_iter().collect();
    buckets.sort_by_key(|a| std::cmp::Reverse(a.1));
    let swatches: Vec<String> = buckets
        .into_iter()
        .take(max_swatches)
        .map(|((r, g, b), _)| {
            format!(
                "#{:02x}{:02x}{:02x}",
                r.saturating_add(16),
                g.saturating_add(16),
                b.saturating_add(16)
            )
        })
        .collect();

    #[allow(clippy::cast_precision_loss)]
    let denom = total_visible as f64;
    let mut coverages: Vec<ColorCoverage> = family_counts
        .into_iter()
        .map(|(family, count)| {
            #[allow(clippy::cast_precision_loss)]
            let coverage = (count as f64) / denom;
            ColorCoverage { family, coverage }
        })
        .filter(|c| c.coverage >= 0.05)
        .collect();
    coverages.sort_by(|a, b| b.coverage.total_cmp(&a.coverage));

    (swatches, coverages)
}

/// Classifies an RGB pixel into one of the 12 canonical color families.
///
/// Near-neutral pixels (low RGB chroma `delta < 0.08`) are routed directly into
/// `black`, `gray`, or `white` by lightness so HSL saturation amplification near
/// the dark and light extremes never misclassifies off-whites or charcoals as hues.
#[must_use]
pub fn classify_rgb(red: u8, green: u8, blue: u8) -> &'static str {
    let rf = f32::from(red) / 255.0;
    let gf = f32::from(green) / 255.0;
    let bf = f32::from(blue) / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let delta = max - min;
    let lightness = f32::midpoint(max, min);

    if lightness < 0.14 {
        return "black";
    }
    if delta < 0.08 {
        return if lightness < 0.18 {
            "black"
        } else if lightness > 0.86 {
            "white"
        } else {
            "gray"
        };
    }
    if lightness > 0.90 && delta < 0.12 {
        return "white";
    }
    let saturation = delta / (1.0 - (2.0 * lightness - 1.0).abs());
    if saturation < 0.15 {
        return "gray";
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
