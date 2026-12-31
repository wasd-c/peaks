//! The original Lucide Radar on Electron's empty Current Match screen.
//! Exact artwork from lucide-react 1.47.0 (`icons/radar.mjs`), ISC license.
//! Copyright (c) 2026 Lucide Icons and Contributors.
//! See THIRD_PARTY_NOTICES.md. No dependency or image allocation required.
use crate::theme as t;
use rune::{Beat, Easing, El, Icon, Sequence, icon};

pub const KEY: &str = "live-standby-radar";
const SIDE: f32 = 56.0;
static RADAR: Icon = Icon {
    name: "peaks-live-standby-lucide-radar",
    view: 24.,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
        <path d="M19.07 4.93A10 10 0 0 0 6.99 3.34"/>
        <path d="M4 6h.01"/>
        <path d="M2.29 9.62A10 10 0 1 0 21.31 8.35"/>
        <path d="M16.24 7.76A6 6 0 1 0 8.23 16.67"/>
        <path d="M12 18h.01"/>
        <path d="M17.99 11.66A6 6 0 0 1 15.77 16.67"/>
        <circle cx="12" cy="12" r="2"/>
        <path d="m13.41 10.59 5.66-5.66"/>
    </g>"#,
};

// Electron screens.css: pd-standby-pulse 2.4s --ease-standard infinite.
// A renderer-owned 20Hz opacity-only track avoids a view/layout timer and
// becomes still under Reduce Motion or when the standby view is not visible.
const STANDARD: Easing = Easing::cubic(0.22, 1.0, 0.36, 1.0);
const PULSE: &[Beat] = &[
    Beat::new(0.0),
    Beat::new(1.2).opacity(0.45).easing(STANDARD),
    Beat::new(2.4).easing(STANDARD),
];

pub fn standby_radar() -> El {
    icon(&RADAR, SIDE)
        .key(KEY)
        .color(t::secondary())
        .a11y_hidden()
        .sequence(Sequence::new(PULSE).repeating().fps(20.0))
}

#[cfg(test)]
#[path = "../qa/shared_watchlist_capture.rs"]
mod capture;

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Color, Cx, Env, Runtime, el};

    #[test]
    fn original_standby_radar_has_56px_bounds_and_complete_lucide_geometry() {
        let mut rt = Runtime::new(
            (),
            |_: &(), _: &mut Cx<()>| {
                el().size(56., 56.)
                    .fill(Color::srgb(0x121314))
                    .child(standby_radar())
            },
            (56., 56.),
            Env::new(true, 1.),
        );
        rt.set_system_reduced_motion(true);
        rt.frame(0.);
        assert_eq!(rt.presented(KEY).unwrap().0, [0., 0., 56., 56.]);
        assert_eq!(RADAR.view_box(), Some([0., 0., 24., 24.]));
        assert_eq!(RADAR.body.matches("<path ").count(), 7);
        assert!(RADAR.body.contains("<circle cx=\"12\" cy=\"12\" r=\"2\"/>"));
        assert_eq!(rt.wake_deadline(), None);
        let pixels = rt.capture_subtree_pixels(KEY).unwrap();
        assert_eq!(pixels.size(), (56, 56));
        let ink = pixels
            .with_rgba(|_, _, rgba| {
                rgba.chunks_exact(4)
                    .filter(|p| p[0] > 80 && p[1] > 80 && p[2] > 80 && p[3] > 0)
                    .count()
            })
            .unwrap();
        assert!(
            ink > 300 && ink < 1800,
            "expected complete radar ink, got {ink}"
        );
        capture::capture_in(&mut rt, KEY, "standby-radar.rgba", "PEAKS_QA_RADAR_DIR");
    }
}
