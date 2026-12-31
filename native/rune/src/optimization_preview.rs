//! Matched first-person VALORANT captures. Both sides use the same camera
//! and viewport. The slider reveals the original screenshots without filters.
use super::{Locale, ReadSurface};
use crate::{
    native_lucide::{Glyph, icon},
    native_ui::WORKSPACE_BODY,
    theme as t,
};
use rune::{
    Cursor, El, ImageFilter, ImageLimits, Phase, Pixels, SurfaceFit, el, row, text, tok::TextStyle,
};
use serde_json::Value;
use std::{
    cell::OnceCell,
    hash::{BuildHasher, RandomState},
};

#[cfg(test)]
const HEIGHT: f32 = t::step(60.);
const RADIUS: f32 = t::step(3.);
const HANDLE: f32 = t::step(9.);
const IMAGE: &str = "optimization-preview";
const SLIDER: &str = "optimization-comparison";

struct Capture {
    quality: u64,
    effects: bool,
    bytes: &'static [u8],
}

impl Capture {
    fn label(&self, l: Locale) -> &'static str {
        match self.quality {
            0 => l.text(["Low", "Faible", "낮음"]),
            1 if self.effects => l.text(["Medium + FX", "Moyen + effets", "중간 + 효과"]),
            1 => l.text(["Medium", "Moyen", "중간"]),
            _ => l.text(["High", "Élevé", "높음"]),
        }
    }

    fn decode(&self) -> Option<Pixels> {
        let (w, h, rgba) =
            rune::raster_rgba_contain(self.bytes, 1920, 1080, ImageLimits::new()).ok()?;
        Some(Pixels::from_rgba(w, h, rgba))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Scene {
    Haven,
    Range,
}

impl Scene {
    pub(super) fn name(self, l: Locale) -> &'static str {
        match self {
            Self::Haven => l.text(["Haven", "Haven", "헤이븐"]),
            Self::Range => l.text(["The Range", "Stand de tir", "훈련장"]),
        }
    }

    pub(super) fn credit(self) -> &'static str {
        match self {
            Self::Haven => "ComputerBase",
            Self::Range => "Gaming PC Builder",
        }
    }

    // These are the original files listed in THIRD_PARTY_NOTICES.md.
    fn captures(self) -> &'static [Capture] {
        match self {
            Self::Haven => &[
                Capture {
                    quality: 0,
                    effects: false,
                    bytes: include_bytes!("../assets/optimization/haven-low.jpg"),
                },
                Capture {
                    quality: 2,
                    effects: true,
                    bytes: include_bytes!("../assets/optimization/haven-high.jpg"),
                },
            ],
            Self::Range => &[
                Capture {
                    quality: 0,
                    effects: false,
                    bytes: include_bytes!("../assets/optimization/range-low.webp"),
                },
                Capture {
                    quality: 1,
                    effects: false,
                    bytes: include_bytes!("../assets/optimization/range-medium.webp"),
                },
                Capture {
                    quality: 1,
                    effects: true,
                    bytes: include_bytes!("../assets/optimization/range-medium-fx.webp"),
                },
                Capture {
                    quality: 2,
                    effects: true,
                    bytes: include_bytes!("../assets/optimization/range-high.webp"),
                },
            ],
        }
    }

    fn closest(self, settings: &Value, fallback: &Value) -> usize {
        let read = |key: &str| {
            settings
                .get(key)
                .or_else(|| fallback.get(key))
                .and_then(Value::as_u64)
        };
        // Detail changes geometry and foliage. Give it as much weight as
        // material and texture together. Visible effects break ties. Missing
        // keys, gameplay controls, timing and UI settings never count as edits.
        let distance = |shot: &Capture| {
            let delta = |key| read(key).map_or(0, |v| v.abs_diff(shot.quality));
            let surfaces = 2 * delta("detail") + delta("material") + delta("texture");
            let effects = ["bloom", "vignette", "clarity"]
                .into_iter()
                .filter(|key| read(key).is_some_and(|v| (v != 0) != shot.effects))
                .count();
            (surfaces, effects, shot.quality.abs_diff(1))
        };
        self.captures()
            .iter()
            .enumerate()
            .min_by_key(|(_, shot)| distance(shot))
            .unwrap()
            .0
    }
}

pub(super) struct Preview {
    split: f32,
    scene: Scene,
    frames: [OnceCell<Option<Pixels>>; 4],
}

impl Default for Preview {
    fn default() -> Self {
        let scene = if RandomState::new().hash_one("valorant") & 1 == 0 {
            Scene::Haven
        } else {
            Scene::Range
        };
        Self {
            split: 0.5,
            scene,
            frames: Default::default(),
        }
    }
}

impl Preview {
    pub(super) fn scene(&self) -> Scene {
        self.scene
    }

    pub(super) fn reset(&mut self) {
        self.split = 0.5;
    }

    pub(super) fn change_scene(&mut self) {
        self.scene = match self.scene {
            Scene::Haven => Scene::Range,
            Scene::Range => Scene::Haven,
        };
        self.frames = Default::default();
    }

    fn picture(&self, index: usize, (width, height): (f32, f32)) -> El {
        let frame = self.frames[index].get_or_init(|| self.scene.captures()[index].decode());
        let Some(pixels) = frame else {
            return el().fill(t::card());
        };
        // Bias the viewport toward the weapon and hands, including in the
        // shallow Advanced view. Preserve each capture's original aspect.
        let (ratio, anchor) = match self.scene {
            Scene::Haven => (9. / 16., 0.83),
            Scene::Range => (3. / 4., 0.72),
        };
        let full_height = (width * ratio).max(height);
        let mut offset = (full_height - height) * anchor;
        if self.scene == Scene::Haven {
            // End above the health and ammo HUD whenever there's room.
            offset = offset.min((full_height * 0.895 - height).max(0.));
        }
        let y = -offset.round();
        el().a11y_hidden().child(
            el().absolute(0., y)
                .w_full()
                .h(full_height)
                .pixels_fit(pixels, SurfaceFit::Fill)
                .image_filter(ImageFilter::Linear)
                .a11y_hidden(),
        )
    }
}

fn caption(label: &str, quality: &str) -> El {
    row()
        .h(t::step(7.))
        .px(t::step(3.))
        .center()
        .radius(t::step(2.))
        .fill(t::body().alpha(0.8))
        .a11y_hidden()
        .child(
            text(format!("{label}  /  {quality}"))
                .font(TextStyle::new(13., 650.).family(WORKSPACE_BODY))
                .color(t::primary()),
        )
}

fn divider(split: f32, height: f32) -> El {
    el().absolute_frac(split, 0.)
        .size(2., height)
        .ml(-1.)
        .fill(t::primary())
        .a11y_hidden()
        .child(
            row()
                .absolute(1. - HANDLE * 0.5, (height - HANDLE) * 0.5)
                .size(HANDLE, HANDLE)
                .radius(HANDLE * 0.5)
                .center()
                .fill(t::primary())
                .border(1., t::body().alpha(0.24))
                .child(icon(Glyph::ChevronLeft, 16., t::body()))
                .child(icon(Glyph::ChevronRight, 16., t::body())),
        )
}

pub(super) fn view(
    s: &ReadSurface,
    before: &Value,
    after: &Value,
    dirty: bool,
    size: (f32, f32),
) -> (El, bool) {
    let l = s.locale;
    let preview = &s.optimization_preview;
    let (width, height) = size;
    let split = preview.split;
    let original = preview.scene.closest(before, &Value::Null);
    let saved = preview.picture(original, size);
    let captures = preview.scene.captures();
    let saved_label = captures[original].label(l);
    let frame = el()
        .key(IMAGE)
        .w_full()
        .h(height)
        .shrink_by(0.)
        .radius(RADIUS)
        .clip_rounded(RADIUS)
        .fill(t::card());
    if !dirty {
        return (
            frame
                .role("img")
                .label(format!("{} / {saved_label}", preview.scene.name(l)))
                .child(saved.absolute(0., 0.).w_full().h_full()),
            false,
        );
    }

    let current = preview.scene.closest(after, before);
    let draft_label = captures[current].label(l);
    let mut scene = frame.child(
        preview
            .picture(current, size)
            .absolute(0., 0.)
            .w_full()
            .h_full(),
    );
    if split > 0. {
        // The clipped child uses the reciprocal width to stay exactly aligned
        // with the background image at any viewport width or divider position.
        scene = scene.child(
            el().absolute(0., 0.)
                .w_frac(split)
                .h_full()
                .clip_x()
                .a11y_hidden()
                .child(saved.absolute(0., 0.).w_frac(1. / split).h_full()),
        );
    }
    let left = l.text(["Before", "Avant", "변경 전"]);
    let right = l.text(["After", "Après", "변경 후"]);
    if split * width >= 176. {
        scene = scene.child(caption(left, saved_label).absolute(RADIUS, RADIUS));
    }
    if (1. - split) * width >= 176. {
        scene =
            scene.child(caption(right, draft_label).pin(None, Some(RADIUS), Some(RADIUS), None));
    }
    let scene = scene.child(divider(split, height)).child(
        el().key(SLIDER)
            .absolute(0., 0.)
            .w_full()
            .h_full()
            .role("slider")
            .label(format!(
                "{left} {saved_label}, {right} {draft_label}, {}",
                l.text([
                    "Before image width (%)",
                    "Largeur de l’image avant (%)",
                    "변경 전 이미지 너비 (%)",
                ])
            ))
            .range_value(f64::from(split * 100.), 0., 100.)
            .range_step(5.)
            .on_step(|s: &mut ReadSurface, n, _| {
                let pos = &mut s.optimization_preview.split;
                *pos = (*pos + n as f32 * 0.05).clamp(0., 1.);
            })
            .on_step_limit(|s: &mut ReadSurface, end, _| {
                s.optimization_preview.split = if end { 1. } else { 0. }
            })
            .on_set_value(|s: &mut ReadSurface, v, _| {
                s.optimization_preview.split = (v as f32 / 100.).clamp(0., 1.)
            })
            .focus_ring(2., -2., t::primary())
            .focus_ring_radius(RADIUS)
            .hit()
            .cursor(Cursor::ResizeEw)
            .claims_drag_axis(true)
            .on_drag(|s: &mut ReadSurface, d, _| {
                let pos = &mut s.optimization_preview.split;
                if d.phase == Phase::Down {
                    d.data = *pos;
                }
                *pos = if d.cancelled() {
                    d.data
                } else {
                    (d.x / d.w.max(1.)).clamp(0., 1.)
                };
            }),
    );
    (scene, original == current)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{product_bridge::ProductGate, product_read_view::Locale, product_reader::Reader};
    use rune::{Cx, Env, Runtime};
    use serde_json::json;

    fn scene<const DIRTY: bool>() -> Runtime<ReadSurface> {
        let state = ReadSurface::new(Reader::new(ProductGate::default()), Locale::En);
        let mut rt = Runtime::new(
            state,
            |s: &ReadSurface, _: &mut Cx<ReadSurface>| {
                view(
                    s,
                    &json!({"texture": 2, "detail": 2}),
                    &json!({"texture": 0, "detail": 0}),
                    DIRTY,
                    (800., HEIGHT),
                )
                .0
            },
            (800., HEIGHT),
            Env::new(true, 1.),
        );
        rt.frame(0.);
        rt
    }

    #[test]
    fn clean_or_unconfigured_shows_only_the_map() {
        let rt = scene::<false>();
        assert!(rt.find(IMAGE).is_some());
        assert!(rt.find(SLIDER).is_none());
        assert!(
            rt.state
                .optimization_preview
                .frames
                .iter()
                .any(|slot| slot.get().is_some_and(Option::is_some))
        );
    }

    #[test]
    fn drag_reveals_more_of_the_same_image_without_rescaling() {
        let mut rt = scene::<true>();
        let (x, y) = rt.find(SLIDER).unwrap();
        let initial = rt.capture_subtree_pixels(IMAGE).unwrap().to_rgba().unwrap();
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_move(600., y);
        rt.frame(0.017);
        rt.pointer_up(600., y);
        rt.frame(0.017);
        assert_eq!(rt.state.optimization_preview.split, 0.75);
        let moved = rt.capture_subtree_pixels(IMAGE).unwrap().to_rgba().unwrap();
        let sample = |frame: &(u32, u32, Vec<u8>), x: usize| {
            let start = (frame.0 as usize * 120 + x) * 4;
            frame.2[start..start + 200].to_vec()
        };
        assert_eq!(sample(&initial, 100), sample(&moved, 100));
        assert_ne!(sample(&initial, 480), sample(&moved, 480));
        assert_eq!(sample(&initial, 660), sample(&moved, 660));
        rt.state.optimization_preview.reset();
        assert_eq!(rt.state.optimization_preview.split, 0.5);
    }

    #[test]
    fn references_follow_actual_capture_levels_and_ignore_nonvisual_edits() {
        use crate::optimization_settings::apply_preset;
        for (map, expected) in [
            (Scene::Haven, [0, 0, 0, 1, 1]),
            (Scene::Range, [0, 0, 1, 2, 3]),
        ] {
            for (i, index) in expected.into_iter().enumerate() {
                let mut saved = json!({});
                apply_preset(&mut saved, i);
                assert_eq!(map.closest(&saved, &Value::Null), index);
                assert_eq!(
                    map.closest(&json!({"maxFps": 240, "ui": 0, "vsync": 1}), &saved),
                    index
                );
            }
        }
    }

    #[test]
    fn each_map_has_aligned_native_resolution_frames() {
        for (map, expected) in [(Scene::Haven, (1920, 1080)), (Scene::Range, (1024, 768))] {
            for shot in map.captures() {
                let frame = shot.decode().unwrap();
                assert_eq!(frame.with_rgba(|w, h, _| (w, h)).unwrap(), expected);
            }
        }
    }
}
