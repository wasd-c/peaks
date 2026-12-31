//! The connected-account mask is a native, paint-only motion track. Match the
//! Electron account-smoke-drift CSS (16 s ease-in-out alternate) without a
//! state timer, extra textures, asset decoding, or view/layout updates per tick.
use rune::{Beat, El, Image, Sequence, SurfaceFit, el};

pub const KEY: &str = "account-active-smoke";
const HALF_PERIOD_SECONDS: f64 = 16.0;
// The mask moves only 12 logical points in 16 seconds; 20 Hz is ample for
// smooth sub-pixel drift and does not tie the desktop to display refresh.
const CADENCE: f32 = 20.0;
const RADIANS_PER_DEGREE: f32 = std::f32::consts::PI / 180.0;
const DRIFT: &[Beat] = &[
    Beat::new(0.0)
        .translate(-4.0, 4.0)
        .rotate(-5.0 * RADIANS_PER_DEGREE),
    Beat::new(HALF_PERIOD_SECONDS)
        .translate(8.0, -8.0)
        .rotate(6.0 * RADIANS_PER_DEGREE),
    Beat::new(2.0 * HALF_PERIOD_SECONDS)
        .translate(-4.0, 4.0)
        .rotate(-5.0 * RADIANS_PER_DEGREE),
];

/// The image already carries the reference tint and alpha. Rune's non-essential
/// sequence holds its calm first pose under OS/app Reduce Motion. Its renderer
/// schedules fixed-rate wakes only for a visible, mounted loop. Modal backdrops
/// can explicitly omit the loop while retaining the same decorative artwork.
pub fn layer(image: &Image, animate: bool) -> El {
    let mask = el()
        .key(KEY)
        .absolute(-48., -48.)
        .size(228., 228.)
        .pixels_fit(image.pixels(), SurfaceFit::Fit)
        .a11y_hidden();
    if animate {
        mask.sequence(Sequence::new(DRIFT).repeating().fps(CADENCE))
    } else {
        mask
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Cx, Env, ImageCache, Runtime};
    use std::{cell::Cell, sync::Arc};

    struct State {
        mask: Image,
        commits: Cell<usize>,
        visible: bool,
        animate: bool,
        offscreen: bool,
    }

    #[test]
    fn active_smoke_uses_paced_motion_and_sleeps_when_hidden_or_reduced() {
        let cache = ImageCache::new(Arc::new(|| {}));
        let mask = cache.load_scaled(&include_bytes!("../assets/account-smoke.png")[..], 228., 1.);
        assert!(mask.wait().is_ok());
        let mut rt = Runtime::new(
            State {
                mask,
                commits: Cell::new(0),
                visible: true,
                animate: true,
                offscreen: false,
            },
            |s: &State, _: &mut Cx<State>| {
                s.commits.set(s.commits.get() + 1);
                let root = el().size(400., 400.).clip_soft(0.);
                if s.visible {
                    root.child(
                        el().absolute(100., if s.offscreen { 1000. } else { 100. })
                            .size(132., 132.)
                            .child(layer(&s.mask, s.animate)),
                    )
                } else {
                    root
                }
            },
            (400., 400.),
            Env::new(true, 1.),
        );
        rt.frame(0.);
        let first = rt.presented_pose(KEY).unwrap().rotation();
        assert!((first + 5. * RADIANS_PER_DEGREE).abs() < 0.001);
        let wake = rt
            .wake_deadline()
            .expect("visible smoke requests paced wake");
        assert!((wake - rt.clock() - 1.0 / f64::from(CADENCE)).abs() < 0.002);
        let view_count = rt.state.commits.get();
        for _ in 0..64 {
            rt.frame(0.25);
        }
        let apex = rt.presented_pose(KEY).unwrap().rotation();
        assert!(
            (apex - 6. * RADIANS_PER_DEGREE).abs() < 0.002,
            "apex={apex}"
        );
        for _ in 0..64 {
            rt.frame(0.25);
        }
        assert!((rt.presented_pose(KEY).unwrap().rotation() - first).abs() < 0.002);
        assert_eq!(
            rt.state.commits.get(),
            view_count,
            "drift should not rebuild the app view"
        );
        rt.set_system_reduced_motion(true);
        rt.frame(0.);
        let calm = rt.presented_pose(KEY).unwrap().rotation();
        rt.frame(0.25);
        assert_eq!(rt.presented_pose(KEY).unwrap().rotation(), calm);
        assert_eq!(rt.wake_deadline(), None, "reduced motion is idle");
        rt.update(|s, _| s.visible = false);
        // Rune retains exiting nodes for its finite presence transition even
        // when reduced motion disables the smoke loop. Let that finish, then
        // require zero loop wakes rather than assuming a zero-dt prune.
        for _ in 0..8 {
            rt.frame(0.25);
        }
        assert!(rt.presented_pose(KEY).is_none());
        assert_eq!(rt.wake_deadline(), None);
        rt.set_system_reduced_motion(false);
        rt.update(|s, _| {
            s.visible = true;
            s.animate = false;
        });
        for _ in 0..8 {
            rt.frame(0.25);
        }
        assert_eq!(rt.presented_pose(KEY).unwrap().rotation(), 0.);
        assert_eq!(rt.wake_deadline(), None, "static modal backdrop is idle");
        rt.update(|s, _| {
            s.animate = true;
            s.offscreen = true;
        });
        rt.frame(0.);
        // Layout transitions can settle before the final visible-only check.
        for _ in 0..12 {
            rt.frame(0.25);
        }
        assert_eq!(rt.wake_deadline(), None, "offscreen smoke is idle");
    }
}
