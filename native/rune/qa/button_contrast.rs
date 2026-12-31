//! Actual native raster contrast proof for small controls in fixture tests.
//! Ignore corners, borders and translucent antialias fringe. Use the dominant
//! opaque interior swatch as the background, and verify real label/icon ink
//! with at least 4.5:1 WCAG contrast against it. Not screenshot token guesses.
use std::collections::BTreeMap;

fn luminance(rgb: [u8; 3]) -> f64 {
    let linear = rgb.map(|u| {
        let c = f64::from(u) / 255.;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    });
    0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2]
}

pub fn assert_button<S: 'static>(rt: &mut rune::Runtime<S>, key: &str, dark_ink: bool) {
    let pixels = rt.capture_subtree_pixels(key).expect(key);
    pixels.with_rgba(|w,h,rgba| {
        assert!(w >= 15 && h >= 15, "{key}: empty/too-small button {w}x{h}");
        let mut swatches = BTreeMap::<[u8;3], usize>::new();
        for y in 4..h-4 {
            for x in 4..w-4 {
                let i = ((y*w+x)*4) as usize;
                if rgba[i+3] >= 250 {
                    *swatches.entry([rgba[i],rgba[i+1],rgba[i+2]]).or_default() += 1;
                }
            }
        }
        let (&bg, _) = swatches.iter().max_by_key(|(_,n)| *n).expect("button opaque interior");
        let lb = luminance(bg);
        assert!(if dark_ink {lb > 0.35} else {lb < 0.25}, "{key}: wrong foreground/background polarity {bg:?}");
        let mut best: f64 = 0.;
        let mut count = 0;
        for (ink,n) in swatches {
            let li = luminance(ink);
            let ratio = (lb.max(li)+0.05)/(lb.min(li)+0.05);
            if if dark_ink {li < lb} else {li > lb} {
                best = best.max(ratio);
                if ratio >= 4.5 { count += n; }
            }
        }
        assert!(count >= 3, "{key}: actual raster ink contrast {best:.2}:1 against {bg:?}, only {count} pixels meet 4.5:1");
    }).expect("native RGBA contrast readback");
}
