//! Colour levels for the player's "clear water" view: per-channel black and white points of
//! each filmstrip tile, so the desktop can stretch the colours underwater footage loses (red
//! first) without touching the video. Only these numbers cross IPC.

use serde::Serialize;

/// Share of pixels clipped at each end when finding a channel's black and white points.
const CLIP: f64 = 0.005;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ColorLevels {
    /// Time of the tile's frame in the video.
    pub t_s: f64,
    /// Per-channel (R, G, B) black point, 0..1.
    pub lo: [f32; 3],
    /// Per-channel (R, G, B) white point, 0..1.
    pub hi: [f32; 3],
}

/// Levels of each of `tiles` equal-width tiles laid side by side in an RGB24 image (the
/// filmstrip), tile `i` showing the video at `i * interval_s`.
pub fn tile_levels(
    rgb: &[u8],
    width: usize,
    height: usize,
    tiles: usize,
    interval_s: f64,
) -> Vec<ColorLevels> {
    if tiles == 0 || width < tiles || height == 0 || rgb.len() < width * height * 3 {
        return Vec::new();
    }
    let tile_w = width / tiles;
    (0..tiles)
        .map(|i| {
            let mut hist = [[0u32; 256]; 3];
            for y in 0..height {
                let row = &rgb[(y * width + i * tile_w) * 3..(y * width + (i + 1) * tile_w) * 3];
                for px in row.as_chunks::<3>().0 {
                    for (c, &v) in px.iter().enumerate() {
                        hist[c][v as usize] += 1;
                    }
                }
            }
            let n = (tile_w * height) as f64;
            let mut lo = [0f32; 3];
            let mut hi = [1f32; 3];
            for c in 0..3 {
                lo[c] = percentile(&hist[c], n * CLIP);
                hi[c] = percentile(&hist[c], n * (1.0 - CLIP));
            }
            ColorLevels {
                t_s: i as f64 * interval_s,
                lo,
                hi,
            }
        })
        .collect()
}

fn percentile(hist: &[u32; 256], rank: f64) -> f32 {
    let mut seen = 0f64;
    for (v, &count) in hist.iter().enumerate() {
        seen += count as f64;
        if seen > rank {
            return v as f32 / 255.0;
        }
    }
    1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_each_tiles_channel_range() {
        // Two 4x2 tiles: a blue-green one with little red, and a neutral one.
        let (w, h) = (8, 2);
        let mut rgb = Vec::new();
        for _y in 0..h {
            for x in 0..w {
                let ramp = (x % 4) as u8 * 40;
                if x < 4 {
                    rgb.extend([10 + ramp / 4, 60 + ramp, 90 + ramp]);
                } else {
                    rgb.extend([ramp, ramp, ramp]);
                }
            }
        }
        let levels = tile_levels(&rgb, w, h, 2, 1.5);
        assert_eq!(levels.len(), 2);
        assert_eq!(levels[1].t_s, 1.5);
        let px = |v: u8| v as f32 / 255.0;
        assert_eq!(levels[0].lo, [px(10), px(60), px(90)]);
        assert_eq!(levels[0].hi, [px(40), px(180), px(210)]);
        assert_eq!(levels[1].lo, [0.0; 3]);
        assert_eq!(levels[1].hi, [px(120); 3]);
    }

    #[test]
    fn malformed_input_gives_no_levels() {
        assert!(tile_levels(&[0; 5], 4, 4, 2, 1.0).is_empty());
        assert!(tile_levels(&[0; 48], 4, 4, 0, 1.0).is_empty());
    }
}
