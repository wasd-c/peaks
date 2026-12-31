//! CPU-side experiment for a share poster thumbnail, not linked by the app.
//! The export keeps the original 1600x900 PNG. The app can opt into a half-size
//! preview only when the image display area is <= 800x450 physical pixels.
//! Files are touched only by the explicit ignored offline benchmark. No UI or GPU.
/// A guaranteed upper bound, already rounded outwards in physical pixels,
/// for the entire life of this one fixture preview, not today's monitor DPI.
/// Callers that can resize or cross monitors cannot supply this until they
/// can revalidate before presentation and recover the original raster.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FixedPhysicalExtent {
    pub width: usize,
    pub height: usize,
}

pub fn trial_preview(
    rgba: &[u8],
    width: usize,
    height: usize,
    lifetime_extent: Option<FixedPhysicalExtent>,
) -> Option<Thumbnail> {
    let extent = lifetime_extent?;
    if extent.width == 0 || extent.height == 0
        || extent.width > width / 2 || extent.height > height / 2
    {
        return None;
    }
    half_rgba8(rgba, width, height)
}
#[derive(Debug, PartialEq, Eq)]
pub struct Thumbnail {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

pub fn half_rgba8(rgba: &[u8], width: usize, height: usize) -> Option<Thumbnail> {
    // Limit this experiment to the exporter's maximum. An odd-sized or
    // invalid input must leave the existing full-size preview unchanged.
    if width == 0
        || height == 0
        || width > 1600
        || height > 900
        || !width.is_multiple_of(2)
        || !height.is_multiple_of(2)
        || rgba.len() != width * height * 4
    {
        return None;
    }
    let stride = width * 4;
    let mut thumbnail = Vec::new();
    thumbnail.try_reserve_exact(width * height).ok()?;
    for pair in rgba.chunks_exact(stride * 2) {
        let (top, bottom) = pair.split_at(stride);
        for (t, b) in top.chunks_exact(8).zip(bottom.chunks_exact(8)) {
            let block = [&t[..4], &t[4..], &b[..4], &b[4..]];
            let alpha: u32 = block.iter().map(|p| u32::from(p[3])).sum();
            if alpha == 4 * 255 {
                // Real poster rasters are opaque. The area formula simplifies
                // exactly to the rounded arithmetic mean here.
                for c in 0..3 {
                    let sum: u16 = block.iter().map(|p| u16::from(p[c])).sum();
                    thumbnail.push(((sum + 2) / 4) as u8);
                }
                thumbnail.push(255);
                continue;
            }
            if alpha == 0 {
                thumbnail.extend_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            for channel in 0..3 {
                // Area filter in premultiplied sRGB so transparent art doesn't
                // darken adjacent visible samples. Output is straight RGBA.
                let sum: u32 = block
                    .iter()
                    .map(|p| u32::from(p[channel]) * u32::from(p[3]))
                    .sum();
                thumbnail.push(((sum + alpha / 2) / alpha) as u8);
            }
            thumbnail.push(((alpha + 2) / 4) as u8);
        }
    }
    Some(Thumbnail {
        width: width / 2,
        height: height / 2,
        rgba: thumbnail,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unchanged_source_and_quarter_of_preview_bytes() {
        let source = [
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
        ];
        let before = source;
        let half = half_rgba8(&source, 2, 2).unwrap();
        assert_eq!((half.width, half.height), (1, 1));
        assert_eq!(half.rgba, [128, 128, 128, 255]);
        assert_eq!(half.rgba.len(), source.len() / 4);
        assert_eq!(source, before);
        assert_eq!(1600 * 900 * 4 - 800 * 450 * 4, 4_320_000);
    }

    #[test]
    fn alpha_weighting_avoids_transparent_colour_bleed() {
        let source = [255, 0, 0, 0, 255, 0, 0, 0, 0, 255, 0, 0, 0, 0, 255, 255];
        let half = half_rgba8(&source, 2, 2).unwrap();
        assert_eq!(half.rgba, [0, 0, 255, 64]);
        assert_eq!(half_rgba8(&[0; 16], 2, 2).unwrap().rgba, [0; 4]);
    }

    #[test]
    fn unknown_lifetime_or_any_upscale_keeps_full_resolution() {
        let rgba = [77; 8 * 4 * 4];
        let bounds = |width, height| Some(FixedPhysicalExtent { width, height });
        for extent in [None, bounds(0, 2), bounds(4, 0), bounds(5, 2), bounds(4, 3)] {
            assert!(trial_preview(&rgba, 8, 4, extent).is_none());
        }
        let admitted = trial_preview(&rgba, 8, 4, bounds(4, 2)).unwrap();
        assert_eq!((admitted.width, admitted.height), (4, 2));
        assert_eq!(admitted.rgba, [77; 4 * 2 * 4]);
    }

    #[test]
    #[ignore = "explicit offline timing for an already captured synthetic RGBA"]
    fn measure_single_poster_conversion() {
        use std::{hint::black_box, time::Instant};

        let input = std::env::var_os("PEAKS_QA_FIXED_POSTER_RGBA")
            .expect("pinned offline synthetic poster only");
        let source = std::fs::read(input).unwrap();
        assert_eq!(source.len(), 1600 * 900 * 4);
        assert!(source.chunks_exact(4).all(|p| p[3] == 255));
        let convert = || {
            trial_preview(black_box(&source), 1600, 900, Some(FixedPhysicalExtent {
                width: 796,
                height: 448,
            })).unwrap()
        };
        let warm = convert();
        assert_eq!((warm.width, warm.height, warm.rgba.len()), (800, 450, 1_440_000));
        drop(warm);
        let mut ms = [0.0; 7];
        for sample in &mut ms {
            let start = Instant::now();
            let image = black_box(convert());
            *sample = start.elapsed().as_secs_f64() * 1_000.0;
            drop(image);
        }
        ms.sort_by(f64::total_cmp);
        println!("half_preview_ms_sorted={ms:?}; median={:.3}", ms[3]);
    }

    #[test]
    fn malformed_or_unsupported_layout_does_not_replace_original() {
        assert_eq!(half_rgba8(&[0; 15], 2, 2), None);
        assert_eq!(half_rgba8(&[0; 8], 1, 2), None);
        assert_eq!(half_rgba8(&[], 0, 0), None);
        assert_eq!(half_rgba8(&[], usize::MAX, usize::MAX), None);
    }
}
