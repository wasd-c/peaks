//! Explicit first-run preview. This module has no storage, IPC, launcher,
//! or free-form input. Its artificial PIN flow accepts only named fixtures.

use crate::{Shell, theme as t};
use rune::tok::TextStyle;
use rune::{Color, El, Image, ImageCache, SurfaceFit, Tx, col, el, row, text};
use peaks_rune::native_lucide::{Glyph,icon};
use std::sync::Arc;

type Lang = [&'static str; 3];
const TITLE: Lang = [
    "Welcome to Peaks",
    "Bienvenue sur Peaks",
    "Peaks에 오신 것을 환영해요",
];
const INTRO: Lang = [
    "Add your Riot accounts to get started.",
    "Ajoute tes comptes Riot pour commencer.",
    "Riot 계정을 추가해 시작하세요.",
];
const MANAGE: Lang = [
    "Manage your Riot accounts.",
    "Gère tes comptes Riot.",
    "Riot 계정을 관리하세요.",
];
const RANKS: Lang = [
    "View ranks and recent matches.",
    "Consulte tes rangs et tes dernières parties.",
    "랭크와 최근 경기를 확인하세요.",
];
const START: Lang = ["Get started", "Commencer", "시작하기"];
const LANGUAGES: Lang = ["English", "Français", "한국어"];
const LANGUAGE: Lang = ["Language", "Langue", "언어"];
const CREATE: Lang = [
    "Create a demo passcode",
    "Créer un code fictif",
    "데모 암호 만들기",
];
const CONFIRM: Lang = [
    "Confirm the demo passcode",
    "Confirmer le code fictif",
    "데모 암호 확인",
];
const DONE: Lang = ["Demo complete", "Démo terminée", "데모 완료"];
const PUBLIC_ONLY: Lang = [
    "Demo only. Choose a fixed example. Never enter your actual code.",
    "Démo uniquement. Choisis un exemple prédéfini. Ne saisis pas ton vrai code.",
    "데모 전용입니다. 정해진 예시를 고르세요. 실제 암호는 입력하지 마세요.",
];
const NOTHING_SAVED: Lang = [
    "No account or vault was created. Nothing was saved.",
    "Aucun compte ni coffre créé. Rien n’a été enregistré.",
    "계정이나 금고를 만들지 않았습니다. 아무것도 저장하지 않았습니다.",
];
const RETRY: Lang = [
    "The examples differ. Choose the same example.",
    "Les exemples ne correspondent pas. Choisis le même exemple.",
    "예시가 일치하지 않습니다. 같은 예시를 선택하세요.",
];
const FIXTURE_I: Lang = [
    "Public example A (0427)",
    "Exemple public A (0427)",
    "공개 예시 A (0427)",
];
const FIXTURE_II: Lang = [
    "Public example B (1358)",
    "Exemple public B (1358)",
    "공개 예시 B (1358)",
];
const SUBMIT: Lang = ["Continue", "Continuer", "계속"];
const BACK: Lang = ["Back", "Retour", "뒤로"];
const REPLAY: Lang = ["Replay demo", "Revoir la démo", "데모 다시 보기"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Stage {
    #[default]
    Welcome,
    Create,
    Confirm,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Example {
    A,
    B,
}

// Store a fixture identity, not text or a numeric PIN.
#[derive(Debug, Default, PartialEq, Eq)]
struct Progress {
    stage: Stage,
    selected: Option<Example>,
    created: Option<Example>,
    mismatch: bool,
}

impl Progress {
    fn start(&mut self) {
        if self.stage == Stage::Welcome {
            self.stage = Stage::Create;
        }
    }

    fn select(&mut self, choice: Example) {
        if matches!(self.stage, Stage::Create | Stage::Confirm) {
            self.selected = Some(choice);
            self.mismatch = false;
        }
    }

    fn advance(&mut self) -> bool {
        if !matches!(self.stage, Stage::Create | Stage::Confirm) {
            return false;
        }
        let Some(example) = self.selected.take() else {
            return false;
        };
        match self.stage {
            Stage::Create => {
                self.created = Some(example);
                self.stage = Stage::Confirm;
                true
            }
            Stage::Confirm if self.created == Some(example) => {
                *self = Self {
                    stage: Stage::Done,
                    ..Self::default()
                };
                true
            }
            Stage::Confirm => {
                self.mismatch = true;
                false
            }
            Stage::Welcome | Stage::Done => false,
        }
    }

    fn back(&mut self) {
        *self = Self {
            stage: if self.stage == Stage::Confirm {
                Stage::Create
            } else {
                Stage::Welcome
            },
            ..Self::default()
        };
    }

    fn masked_count(&self) -> usize {
        if self.selected.is_some() { 4 } else { 0 }
    }
}

#[derive(Default)]
pub(crate) struct State {
    progress: Progress,
    languages_open: bool,
    ascent: Option<Image>,
}

impl State {
    /// Called only by the explicit preview's art worker; embedded bytes only.
    pub(crate) fn load_art() -> Option<Image> {
        let cache = ImageCache::new(Arc::new(|| {}));
        let image = cache.load_scaled(crate::profile_art::valorant_maps::ASCENT, 1280.0, 1.0);
        image.wait().ok()?;
        let (width, height, rgba) = image.with_mip(0, |w, h, rgba| stylize(w, h, rgba))?;
        let art = cache.rgba(width, height, rgba);
        art.wait().ok()?;
        Some(art)
    }

    pub(crate) fn install_art(&mut self, art: Option<Image>) {
        self.ascent = art;
    }
}

fn stylize(w: u32, h: u32, rgba: &[u8]) -> (u32, u32, Vec<u8>) {
    // Match object-position:60% when the 624x688 art is centre-filled. Keep
    // extra width for resizing and avoid reprocessing the pixels in view().
    let trim_left = ((w as f32 - h as f32 * (624.0 / 688.0)).max(0.0) * 0.20).round() as u32;
    let width = w - trim_left;
    let mut result = Vec::with_capacity(width as usize * h as usize * 4);
    for (y, line) in rgba.chunks_exact(w as usize * 4).enumerate() {
        let p = y as f32 / (h - 1).max(1) as f32;
        let tint = if p < 0.55 {
            0.10 + 0.20 * (p / 0.55)
        } else {
            0.30 + 0.70 * ((p - 0.55) / 0.45)
        };
        for source in line[trim_left as usize * 4..].chunks_exact(4) {
            let muted =
                0.213 * source[0] as f32 + 0.715 * source[1] as f32 + 0.072 * source[2] as f32;
            for (i, clear) in [8.0, 9.0, 11.0].into_iter().enumerate() {
                let v = 0.8 * (0.3 * source[i] as f32 + 0.7 * muted);
                result.push((v * (1.0 - tint) + clear * tint).round() as u8);
            }
            result.push(255);
        }
    }
    (width, h, result)
}

fn caption(value: &'static str, size: f32, weight: f32, color: Color) -> El {
    text(value).font(TextStyle::new(size, weight)).color(color)
}

fn button(key: &'static str, title: &'static str, primary: bool) -> El {
    row()
        .key(key)
        .role("button")
        .label(title)
        .focusable(true)
        .press_on_return()
        .focus_border(t::accent())
        .radius(12.0)
        .center_y()
        .px(16.0)
        .h(40.0)
        .fill(if primary {
            Color::srgb(0xccc8c2)
        } else {
            t::card()
        })
        .hover_fill(if primary { t::accent() } else { t::muted() })
}

fn brand() -> El {
    row()
        .key("onboarding-brand")
        .absolute(40.0, 40.0)
        .gap(9.0)
        .center_y()
        .child(icon(Glyph::Mountain, 20.0, t::primary()))
        .child(caption("P E A K S", 12.0, 670.0, t::primary()).label("PEAKS"))
}

fn languages(s: &Shell, l: usize) -> El {
    let open = s.onboarding.languages_open;
    let mut picker = col()
        .key("onboarding-language-picker")
        .w(120.0)
        .gap(4.0)
        .child(
            button("onboarding-language", LANGUAGE[l], false)
                .h(26.0)
                .radius(9.0)
                .px(8.0)
                .w_full()
                .justify_between()
                .child(caption(LANGUAGES[l], 12.0, 440.0, t::primary()))
                .child(icon(Glyph::ChevronDown, 12.0, t::secondary()))
                .on_press(|s: &mut Shell, tx: &mut Tx| {
                    s.onboarding.languages_open = !s.onboarding.languages_open;
                    tx.instant();
                    if s.onboarding.languages_open {
                        tx.focus(
                            [
                                "onboarding-language-en",
                                "onboarding-language-fr",
                                "onboarding-language-ko",
                            ][s.language.min(2)],
                            true,
                        );
                    }
                }),
        );
    if open {
        let mut menu = col()
            .key("onboarding-language-options")
            .w_full()
            .fill(t::card())
            .radius(9.0)
            .gap(2.0)
            .on_escape(|s: &mut Shell, tx: &mut Tx| {
                s.onboarding.languages_open = false;
                tx.focus("onboarding-language", true);
            });
        for (i, label) in LANGUAGES.into_iter().enumerate() {
            menu = menu.child(
                button(
                    [
                        "onboarding-language-en",
                        "onboarding-language-fr",
                        "onboarding-language-ko",
                    ][i],
                    label,
                    false,
                )
                .w_full()
                .h(28.0)
                .radius(7.0)
                .px(8.0)
                .child(caption(label, 12.0, 430.0, t::primary()))
                .on_press(move |s: &mut Shell, tx: &mut Tx| {
                    s.language = i; // In this isolated root there is no persistence.
                    s.onboarding.languages_open = false;
                    tx.instant();
                    tx.focus("onboarding-language", true);
                }),
            );
        }
        picker = picker.child(menu);
    }
    row()
        .key("onboarding-language-layer")
        .absolute(0.0, 24.0)
        .w_full()
        .pr(32.0)
        .justify_end()
        .child(picker)
}

fn world(s: &Shell) -> El {
    let mut art = col()
        .key("onboarding-ascent")
        .w_full()
        .h_full()
        .min_h(0.0)
        .clip_rounded(18.0)
        .fill(t::surface())
        .justify_end()
        .pl(40.0)
        .pb(60.0);
    if let Some(image) = &s.onboarding.ascent {
        art = art.pixels_fit(image.pixels(), SurfaceFit::Fill);
    }
    col()
        .key("onboarding-world")
        .flex_basis(0.0)
        .min_w(0.0)
        .grow(1.0)
        .h_full()
        .child(
            col()
                .key("onboarding-world-inset")
                .w_full()
                .h_full()
                .py(16.0)
                .pr(16.0)
                .child(art.child(caption(
                    "VALORANT    /    LEAGUE    /    TFT",
                    10.0,
                    470.0,
                    t::primary(),
                ))),
        )
}

fn benefit(label: &'static str, symbol: El) -> El {
    row()
        .gap(12.0)
        .h(18.0)
        .center_y()
        .child(symbol)
        .child(caption(label, 12.0, 430.0, t::primary()).wrap())
}

fn welcome(s: &Shell, l: usize) -> El {
    let stack = col()
        .key("onboarding-copy")
        .w_full()
        .h_full()
        .px(60.0)
        .justify_center()
        .gap(32.0)
        .child(
            col()
                .key("onboarding-welcome-title")
                .gap(16.0)
                .child(
                    text(TITLE[l])
                        .font(TextStyle::new(33.0, 600.0).tracking(-1.0))
                        .color(t::primary())
                        .role("heading")
                        .wrap(),
                )
                .child(caption(INTRO[l], 11.5, 430.0, t::secondary()).wrap()),
        )
        .child(
            col()
                .key("onboarding-benefits")
                .gap(16.0)
                .child(benefit(
                    MANAGE[l],
                    icon(Glyph::Layers3, 16.0, t::secondary()),
                ))
                .child(benefit(
                    RANKS[l],
                    icon(Glyph::ChartNoAxesCombined, 16.0, t::secondary()),
                )),
        )
        .child(
            button("onboarding-start", START[l], true)
                .w(200.0)
                .h(52.0)
                .radius(18.0)
                .px(20.0)
                .gap(4.0)
                .child(caption(START[l], 15.0, 450.0, t::body()))
                .child(icon(Glyph::ArrowUpRight, 12.0, t::body()))
                .on_press(|s: &mut Shell, tx: &mut Tx| {
                    s.onboarding.progress.start();
                    s.onboarding.languages_open = false;
                    tx.instant();
                    tx.focus("onboarding-example-a", true);
                }),
        );
    row()
        .key("onboarding-welcome")
        .w_full()
        .h_full()
        .child(
            col()
                .key("onboarding-copy-column")
                .flex_basis(0.0)
                .min_w(0.0)
                .grow(1.0)
                .h_full()
                .child(stack),
        )
        .child(world(s))
}

fn masked_dots(count: usize, l: usize) -> El {
    let label = match (count, l) {
        (4, 1) => "4 sur 4 points masqués",
        (4, 2) => "가린 점 4개 중 4개",
        (4, _) => "4 of 4 masked dots",
        (_, 1) => "0 sur 4 points masqués",
        (_, 2) => "가린 점 4개 중 0개",
        _ => "0 of 4 masked dots",
    };
    (0..4).fold(
        row()
            .key("onboarding-mask")
            .role("group")
            .label(label)
            .gap(18.0),
        |dots, i| {
            dots.child(
                el().key(["mask-dot-1", "mask-dot-2", "mask-dot-3", "mask-dot-4"][i])
                    .size(12.0, 12.0)
                    .radius(6.0)
                    .border(1.0, t::secondary())
                    .fill(if i < count { t::primary() } else { t::card() })
                    .a11y_hidden(),
            )
        },
    )
}

fn controls(s: &Shell, l: usize, confirmation: bool) -> El {
    let mut variants = col()
        .key("onboarding-options")
        .w_full()
        .max_w(340.0)
        .gap(8.0);
    for (example, key, label) in [
        (Example::A, "onboarding-example-a", FIXTURE_I[l]),
        (Example::B, "onboarding-example-b", FIXTURE_II[l]),
    ] {
        let selected = s.onboarding.progress.selected == Some(example);
        variants = variants.child(
            button(key, label, false)
                .w_full()
                .border(1.0, if selected { t::accent() } else { t::edge() })
                .child(caption(label, 14.0, 490.0, t::primary()))
                .on_press(move |s: &mut Shell, _tx: &mut Tx| s.onboarding.progress.select(example)),
        );
    }
    let heading = if confirmation { CONFIRM[l] } else { CREATE[l] };
    let ready = s.onboarding.progress.selected.is_some();
    let mut panel = col()
        .key(if confirmation {
            "onboarding-confirm"
        } else {
            "onboarding-create"
        })
        .w_full()
        .max_w(480.0)
        .px(20.0)
        .items_center()
        .gap(18.0)
        .child(
            caption(heading, 30.0, 660.0, t::primary())
                .role("heading")
                .wrap(),
        )
        .child(caption(PUBLIC_ONLY[l], 13.0, 470.0, t::secondary()).wrap())
        .child(masked_dots(s.onboarding.progress.masked_count(), l))
        .child(variants);
    if s.onboarding.progress.mismatch {
        panel = panel.child(
            caption(RETRY[l], 13.0, 600.0, Color::srgb(0xff8894))
                .key("onboarding-mismatch")
                .role("alert")
                .wrap(),
        );
    }
    panel.child(
        row()
            .key("onboarding-actions")
            .gap(10.0)
            .child(
                button("onboarding-back", BACK[l], false)
                    .child(caption(BACK[l], 14.0, 500.0, t::primary()))
                    .on_press(|s: &mut Shell, tx: &mut Tx| {
                        s.onboarding.progress.back();
                        tx.instant();
                        tx.focus(
                            if s.onboarding.progress.stage == Stage::Create {
                                "onboarding-example-a"
                            } else {
                                "onboarding-start"
                            },
                            true,
                        );
                    }),
            )
            .child(
                button("onboarding-submit", SUBMIT[l], ready)
                    .disabled(!ready)
                    .child(caption(
                        SUBMIT[l],
                        14.0,
                        510.0,
                        if ready { t::body() } else { t::secondary() },
                    ))
                    .on_press(|s: &mut Shell, tx: &mut Tx| {
                        s.onboarding.progress.advance();
                        tx.instant();
                        tx.focus(
                            if s.onboarding.progress.stage == Stage::Done {
                                "onboarding-replay"
                            } else {
                                "onboarding-example-a"
                            },
                            true,
                        );
                    }),
            ),
    )
}

fn done(l: usize) -> El {
    col()
        .key("onboarding-done")
        .items_center()
        .gap(18.0)
        .w_full()
        .px(20.0)
        .child(caption(DONE[l], 30.0, 660.0, t::primary()).role("heading"))
        .child(
            caption(NOTHING_SAVED[l], 14.0, 500.0, t::secondary())
                .role("status")
                .wrap(),
        )
        .child(
            button("onboarding-replay", REPLAY[l], true)
                .child(caption(REPLAY[l], 14.0, 550.0, t::body()))
                .on_press(|s: &mut Shell, tx: &mut Tx| {
                    s.onboarding.progress.back();
                    tx.instant();
                    tx.focus("onboarding-start", true);
                }),
        )
}

pub(crate) fn view(s: &Shell) -> El {
    let l = s.language.min(2);
    let stage = s.onboarding.progress.stage;
    let content = match stage {
        Stage::Welcome => welcome(s, l),
        Stage::Create | Stage::Confirm => col()
            .key("onboarding-setup")
            .w_full()
            .h_full()
            .center()
            .child(controls(s, l, stage == Stage::Confirm)),
        Stage::Done => col()
            .key("onboarding-finished")
            .w_full()
            .h_full()
            .center()
            .child(done(l)),
    };
    col()
        .key("preview-first-run")
        .role("main")
        .w_full()
        .h_full()
        .fill(t::body())
        .child(content)
        .child(brand())
        .child(languages(s, l))
}

#[cfg(test)]
mod tests {
    use super::{Example, Progress, Stage, stylize};

    #[test]
    fn only_a_chosen_public_example_advances_create() {
        let mut p = Progress::default();
        p.select(Example::A);
        assert_eq!(p.masked_count(), 0);
        assert!(!p.advance());
        p.start();
        assert!(!p.advance());
        p.select(Example::B);
        assert_eq!(p.masked_count(), 4);
        assert!(p.advance());
        assert_eq!(
            (p.stage, p.masked_count(), p.created),
            (Stage::Confirm, 0, Some(Example::B))
        );
    }

    #[test]
    fn mismatch_clears_mask_and_retry_requires_same_example() {
        let mut p = Progress::default();
        p.start();
        p.select(Example::A);
        assert!(p.advance());
        p.select(Example::B);
        assert!(!p.advance());
        assert!(p.mismatch);
        assert_eq!((p.stage, p.masked_count()), (Stage::Confirm, 0));
        p.select(Example::A);
        assert!(!p.mismatch);
        assert!(p.advance());
        assert_eq!(p.stage, Stage::Done);
        assert_eq!((p.selected, p.created, p.masked_count()), (None, None, 0));
        assert!(!p.advance());
        p.back();
        assert_eq!(p, Progress::default());
    }

    #[test]
    fn going_back_discards_previous_fixture_selection() {
        let mut p = Progress::default();
        p.start();
        p.select(Example::A);
        p.advance();
        p.select(Example::B);
        p.back();
        assert_eq!(
            p,
            Progress {
                stage: Stage::Create,
                ..Progress::default()
            }
        );
        p.back();
        assert_eq!(p, Progress::default());
    }

    #[test]
    fn source_image_only_darkens_to_theme_at_bottom() {
        let (w, h, px) = stylize(2, 2, &[255; 16]);
        assert_eq!((w, h, px.len()), (2, 2, 16));
        assert!(px[0] > px[8]);
        assert_eq!(&px[8..12], &[8, 9, 11, 255]);
    }
}
