use image::DynamicImage;
use image::imageops::FilterType;

/// 64-bit perceptual difference hash (`dHash`) for fast duplicate image detection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ImageHash(pub u64);

impl ImageHash {
    /// Computes an 8x8 horizontal-gradient `dHash` over a 9x8 luma thumbnail.
    pub fn compute(img: &DynamicImage) -> Self {
        let gray = img.resize_exact(9, 8, FilterType::Triangle).to_luma8();
        let mut bits = 0u64;
        let mut bit_idx = 0u32;
        for y in 0..8 {
            for x in 0..8 {
                let left = gray.get_pixel(x, y).0[0];
                let right = gray.get_pixel(x + 1, y).0[0];
                if left > right {
                    bits |= 1u64 << bit_idx;
                }
                bit_idx += 1;
            }
        }
        Self(bits)
    }

    /// Returns the Hamming distance (`0..=64`) between two perceptual hashes.
    pub const fn hamming_distance(self, other: Self) -> u32 {
        (self.0 ^ other.0).count_ones()
    }

    pub const fn to_le_bytes(self) -> [u8; 8] {
        self.0.to_le_bytes()
    }

    pub const fn from_le_bytes(bytes: [u8; 8]) -> Self {
        Self(u64::from_le_bytes(bytes))
    }
}
