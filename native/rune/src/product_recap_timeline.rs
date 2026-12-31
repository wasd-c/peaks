//! VALORANT recap track. Geometry and icons follow ValorantRoundTimeline.tsx.
use super::{Locale, copy, known, label};
use crate::{
    product_bridge::{MatchDetail, MatchField, MatchGame, RoundEvent, ValorantRound},
    theme as t,
};
use rune::{Color, El, Pixels, SurfaceFit, col, el, row};
use std::sync::OnceLock;

const COLUMN: f32 = t::step(9.);
const RESULT: f32 = t::step(3.);
const NUMBER: f32 = t::step(4.);
const GAP: f32 = t::step(1.);
const EVENT: f32 = t::step(5.);
const STROKE: f32 = t::step(0.5);

#[derive(Clone, Copy)]
enum Mark {
    Kill,
    Headshot,
    Spike,
    Switch,
}

impl Mark {
    fn image(self) -> El {
        static KILL: OnceLock<Pixels> = OnceLock::new();
        static HEADSHOT: OnceLock<Pixels> = OnceLock::new();
        static SPIKE: OnceLock<Pixels> = OnceLock::new();
        static SWITCH: OnceLock<Pixels> = OnceLock::new();
        let (slot, bytes): (_, &[u8]) = match self {
            Self::Kill => (
                &KILL,
                include_bytes!("../../../src/renderer/assets/valorant-timeline/tx_icon_kill.png"),
            ),
            Self::Headshot => (
                &HEADSHOT,
                include_bytes!(
                    "../../../src/renderer/assets/valorant-timeline/tx_kilfeed_headshot.png"
                ),
            ),
            Self::Spike => (
                &SPIKE,
                include_bytes!(
                    "../../../src/renderer/assets/valorant-timeline/tx_icon_bomb_v2.png"
                ),
            ),
            Self::Switch => (
                &SWITCH,
                include_bytes!(
                    "../../../src/renderer/assets/valorant-timeline/tx_ui_replay_switchsides.png"
                ),
            ),
        };
        let pixels = slot.get_or_init(|| {
            rune::image::png_rgba_bytes(bytes)
                .map(|(w, h, rgba)| Pixels::from_rgba(w, h, rgba))
                .unwrap_or_else(Pixels::new)
        });
        el().size(t::step(4.), t::step(4.))
            .pixels_fit(pixels, SurfaceFit::Fit)
            .a11y_hidden()
    }
}

fn action(l: Locale, event: RoundEvent) -> (Mark, &'static str) {
    match event {
        RoundEvent::Kill => (Mark::Kill, l.text(["Kill", "Élimination", "처치"])),
        RoundEvent::Headshot => (
            Mark::Headshot,
            l.text(["Headshot", "Tir à la tête", "헤드샷"]),
        ),
        RoundEvent::Plant => (
            Mark::Spike,
            l.text(["Spike planted", "Spike posé", "스파이크 설치"]),
        ),
        RoundEvent::Defuse => (
            Mark::Spike,
            l.text(["Spike defused", "Spike désamorcé", "스파이크 해체"]),
        ),
    }
}

// Use the recorded queue, before translating it for the recap header.
fn switch_before(l: Locale, queue: &str, played: usize) -> Option<&'static str> {
    let (half, alternating) = match queue {
        "competitive" | "premier" => (12, true),
        "unrated" => (12, false),
        "swiftplay" => (4, false),
        "spikerush" => (3, false),
        _ => return None,
    };
    if played == half {
        Some(l.text(["Sides switched", "Changement de côté", "공수 교대"]))
    } else if played == half * 2 {
        Some(l.text(["Overtime begins", "Début de la prolongation", "연장전 시작"]))
    } else if alternating && played > half * 2 {
        Some(l.text([
            "Sides switched in overtime",
            "Changement de côté en prolongation",
            "연장전 공수 교대",
        ]))
    } else {
        None
    }
}

fn track(l: Locale, mode: &str, rounds: &[ValorantRound]) -> El {
    let queue = mode
        .split_whitespace()
        .collect::<String>()
        .to_ascii_lowercase();
    let depth = rounds.iter().map(|r| r.events.len()).max().unwrap_or(0);
    let baseline = depth as f32 * (EVENT + GAP) + RESULT / 2.;
    let height = baseline + RESULT / 2. + GAP + NUMBER;
    let width = COLUMN * rounds.len() as f32;
    let mut strip = row().size(width, height).shrink_by(0.);
    if rounds.len() > 1 {
        strip = strip.child(
            el().absolute(COLUMN / 2., baseline - STROKE / 2.)
                .size(width - COLUMN, STROKE)
                .fill(Color::WHITE)
                .a11y_hidden(),
        );
    }
    for (index, round) in rounds.iter().enumerate() {
        let n = index + 1;
        let (ink, outcome) = match known(round.won) {
            Some(true) => (t::icon_green(), l.text(["Win", "Victoire", "승리"])),
            Some(false) => (t::error(), l.text(["Loss", "Défaite", "패배"])),
            None => (
                t::secondary(),
                l.text([
                    "Result unavailable",
                    "Résultat indisponible",
                    "결과를 확인할 수 없음",
                ]),
            ),
        };
        let title = match l {
            Locale::En => format!("Round {n}, {outcome}"),
            Locale::Fr => format!("Manche {n}, {outcome}"),
            Locale::Ko => format!("{n}라운드, {outcome}"),
        };
        let mut description = title.clone();
        let mut column = col()
            .key(format!("product-recap-round-{n}"))
            .role("group")
            .size(COLUMN, height)
            .shrink_by(0.);
        if let Some(switch) = switch_before(l, &queue, index) {
            description = format!("{switch}, {title}");
            column = column.child(
                el().key(format!("recap-switch-{n}"))
                    .absolute(-EVENT / 2., baseline - EVENT / 2.)
                    .size(EVENT, EVENT)
                    .center()
                    .fill(t::surface())
                    .help(switch)
                    .a11y_hidden()
                    .child(Mark::Switch.image()),
            );
        }
        let count = round.events.len();
        if count > 0 {
            let start = (depth - count) as f32 * (EVENT + GAP) + EVENT / 2.;
            column = column.child(
                el().absolute((COLUMN - STROKE) / 2., start)
                    .size(STROKE, baseline - start)
                    .fill(Color::WHITE)
                    .a11y_hidden(),
            );
        }
        // The earliest event sits closest to the round. Keep reading order chronological.
        for (i, event) in round.events.iter().enumerate() {
            let (mark, name) = action(l, *event);
            description.push_str(", ");
            description.push_str(name);
            let top = (depth - i - 1) as f32 * (EVENT + GAP);
            column = column.child(
                el().key(format!("recap-event-{n}-{i}"))
                    .absolute((COLUMN - EVENT) / 2., top)
                    .size(EVENT, EVENT)
                    .center()
                    .radius(EVENT / 2.)
                    .border(1., t::edge_emphasized())
                    .fill(t::surface())
                    .help(name)
                    .a11y_hidden()
                    .child(mark.image()),
            );
        }
        strip = strip.child(
            column
                .label(description)
                .child(
                    el().key(format!("recap-result-{n}"))
                        .absolute((COLUMN - RESULT) / 2., baseline - RESULT / 2.)
                        .size(RESULT, RESULT)
                        .radius(RESULT / 2.)
                        .fill(t::surface())
                        .border(STROKE, ink)
                        .help(title)
                        .a11y_hidden(),
                )
                .child(
                    el().absolute(0., height - NUMBER)
                        .size(COLUMN, NUMBER)
                        .center()
                        .a11y_hidden()
                        .child(
                            copy(n.to_string(), 14., 400., true).font(
                                rune::tok::TextStyle::new(14., 400.)
                                    .family(crate::native_ui::WORKSPACE_BODY)
                                    .lh(NUMBER),
                            ),
                        ),
                ),
        );
    }
    col()
        .key("product-recap-rounds")
        .role("region")
        .label(l.text([
            "Round timeline",
            "Chronologie des manches",
            "라운드 타임라인",
        ]))
        .w_full()
        .h(height)
        .shrink_by(0.)
        .focusable(true)
        .scroll_x()
        .scroll_edge_fade(t::step(3.))
        .scroll_x_wheel(true)
        .child(strip)
}

pub(super) fn view(l: Locale, detail: &MatchDetail, pad: f32) -> Option<El> {
    if known(detail.game) != Some(MatchGame::Valorant) || known(detail.free_for_all) == Some(true) {
        return None;
    }
    let body = match &detail.details.timeline {
        MatchField::Value(rounds) if !rounds.is_empty() => {
            track(l, label(&detail.mode).unwrap_or_default(), rounds)
        }
        _ => copy(
            if known(detail.enrichment_pending) == Some(true) {
                l.text([
                    "Synchronizing match details…",
                    "Chargement des détails des matchs…",
                    "경기 상세 정보 동기화 중…",
                ])
            } else {
                l.text([
                    "Round timeline unavailable",
                    "Chronologie des manches indisponible",
                    "라운드 타임라인을 확인할 수 없음",
                ])
            },
            14.,
            400.,
            true,
        ),
    };
    Some(
        col()
            .w_full()
            .shrink_by(0.)
            .child(el().w_full().h(1.).fill(t::edge()))
            .child(
                col()
                    .w_full()
                    .px(pad)
                    .pt(t::step(3.))
                    .pb(t::step(4.))
                    .child(body),
            ),
    )
}
