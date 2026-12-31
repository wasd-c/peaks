//! Wires the one fake match review's explicit three observations. No polling
//! here: a QA press requests one Activity interval using the incumbent JSONL.
use crate::post_match_preview::{Review, Sample, Tracker};
use crate::{AccountPhase, Operation, Route, Shell, action, body, subdued, theme as t};
use rune::{Color, El, Image, SurfaceFit, Tx, col, el, row, text};
use serde_json::Value;
use std::time::Instant;

pub(crate) struct State {
    next: Sample,
    tracker: Tracker,
    start: Option<Instant>,
    done: bool,
    pub review: Option<Review>,
    art: Option<Art>,
    font: rune::tok::Family,
}
impl Default for State {
    fn default() -> Self {
        Self {
            next: Sample::Live,
            tracker: Tracker::default(),
            start: None,
            done: false,
            review: None,
            art: None,
            font: rune::tok::Family::Sans,
        }
    }
}
impl State {
    pub fn clear(&mut self) {
        self.next = Sample::Live;
        self.tracker.privacy_clear();
        self.review = None;
        self.art = None;
    }
    pub fn waiting(&self) -> bool {
        !self.done && self.next == Sample::Recorded
    }
    pub fn accept(&mut self, phase: Sample, state: &Value) -> Option<Review> {
        if self.done || self.next != phase {
            return None;
        }
        let at = self.start.get_or_insert_with(Instant::now).elapsed();
        let reply = self.tracker.observe(state, at);
        self.next = match phase {
            Sample::Live => Sample::AwaitingRecord,
            Sample::AwaitingRecord => Sample::Recorded,
            Sample::Recorded => Sample::Live,
        };
        if reply.is_some() {
            self.done = true;
        }
        reply
    }
}

pub(crate) fn allowed(s: &Shell) -> bool {
    !s.is_locked()
        && !s.accounts.private_mode()
        && s.route == Route::Current
        && s.live_scene == crate::live_preview::Scene::Valorant
}
pub(crate) fn button(s: &Shell) -> Option<El> {
    if !allowed(s) || s.recap.done || (s.live.is_none() && !s.recap.waiting()) {
        return None;
    }
    let lang = s.language;
    let sample = s.recap.next;
    let label = match sample {
        Sample::Live => [
            "Observe demo match",
            "Observer la partie fictive",
            "데모 경기 관찰",
        ][lang],
        Sample::AwaitingRecord => [
            "Simulate match ending",
            "Simuler la fin de partie",
            "경기 종료 추정",
        ][lang],
        Sample::Recorded => [
            "Receive demo result",
            "Recevoir le résultat fictif",
            "데모 결과 받기",
        ][lang],
    };
    if matches!(s.account_phase,AccountPhase::Pending(job) if job.operation==Operation::DemoActivity(sample))
    {
        return Some(
            subdued(
                [
                    "Waiting for the demo bridge",
                    "En attente de la simulation",
                    "데모 연결 대기 중",
                ][lang],
            )
            .role("status"),
        );
    }
    Some(
        action("demo-recap-step", label)
            .child(body(label))
            .on_press(move |s: &mut Shell| {
                if allowed(s) && s.recap.next == sample {
                    s.request_account(Operation::DemoActivity(sample));
                }
            }),
    )
}
struct Art {
    map: Option<Image>,
    agent: Option<Image>,

    rank: Option<Image>,
    mark: Option<Image>,
}
impl Art {
    fn load() -> Self {
        const OMEN: peaks_rune::native_preview_art::PreviewArt =
            peaks_rune::native_preview_art::PreviewArt::ValOmenPosterPortrait;

        const MARK: peaks_rune::native_preview_art::PreviewArt =
            peaks_rune::native_preview_art::PreviewArt::ValGameMark;
        const RANK: peaks_rune::native_rank_art::RankArt =
            peaks_rune::native_rank_art::RankArt::ValAscendant2;

        let cache = rune::ImageCache::new(std::sync::Arc::new(|| {}));
        let map = cache.load_scaled(crate::profile_art::valorant_maps::ABYSS, 1008., 1.);
        let agent = cache.load_scaled(OMEN.bytes(), 385., 1.);
        let loaded = |image: Image| image.wait().is_ok().then_some(image);
        Self {
            map: loaded(map),
            agent: loaded(agent),
            rank: loaded(cache.load_scaled(RANK.bytes(), 40., 1.)),
            mark: loaded(cache.load_scaled(MARK.bytes(), 24., 1.)),
        }
    }
}

pub(crate) fn start_art(s: &Shell) {
    let Some(app) = s.app_handle.clone() else {
        return;
    };
    let epoch = s.vault_epoch;
    let _ = std::thread::Builder::new()
        .name("peaks-demo-recap-art".into())
        .spawn(move || {
            let art = Art::load();
            app.update_if(move |s, tx| {
                if s.is_locked()
                    || s.accounts.private_mode()
                    || s.vault_epoch != epoch
                    || s.route != Route::ValorantProfile
                    || s.recap.review.is_none()
                {
                    return false;
                }
                const FONT: peaks_rune::native_preview_art::PreviewArt =
                    peaks_rune::native_preview_art::PreviewArt::BarlowCondensedExtraBold;
                if let Some(font) = tx.add_static_font(FONT.bytes()).first() {
                    s.recap.font = rune::tok::Family::intern(font);
                }
                s.recap.art = Some(art);
                true
            });
        });
}

fn close(s: &mut Shell, tx: &mut Tx) {
    s.recap.review = None;
    s.recap.art = None;
    tx.focus_when_shown("val-back", true);
}

fn headshot_pct(stats: &Value) -> Option<u64> {
    let head = u128::from(stats["headshots"].as_u64()?);
    let sum =
        head + u128::from(stats["bodyshots"].as_u64()?) + u128::from(stats["legshots"].as_u64()?);
    (sum > 0).then(|| ((head * 100 + sum / 2) / sum) as u64)
}

fn recap_style(size: f32, family: rune::tok::Family) -> rune::tok::TextStyle {
    rune::tok::TextStyle::new(size, 800.)
        .family(family)
        .lh(size * 0.94)
}

fn glyph(path: &str, size: f32, color: Color) -> El {
    el().size(size, size).a11y_hidden().shape(
        rune::Shape::new()
            .stroke_svg(path, 1.4, rune::LineCap::Round, color)
            .view_box(24., 24.),
    )
}

pub(crate) fn overlay(s: &Shell) -> Option<El> {
    let review = s.recap.review.as_ref()?;
    if s.is_locked()
        || s.accounts.private_mode()
        || s.route != Route::ValorantProfile
        || !s.valorant_profile.abyss_selected()
        || review.game != "VALORANT"
        || review.match_id != crate::post_match_preview::MATCH_ID
        || review.account_id != crate::post_match_preview::ACCOUNT_ID
    {
        return None;
    }
    let l = s.language;
    let title = ["Match recap", "Récapitulatif de la partie", "경기 요약"][l];
    let close_label = ["Dismiss recap", "Fermer le récapitulatif", "경기 요약 닫기"][l];
    let full_label = ["Full report", "Rapport complet", "전체 리포트"][l];
    let mode = ["Competitive", "Compétition", "경쟁전"][l];
    let name_fallback = ["Demo account", "Compte fictif", "데모 계정"][l];
    let owner = review.recorded["teams"]
        .as_array()?
        .iter()
        .flat_map(|t| t["players"].as_array().into_iter().flatten())
        .find(|p| p["self"] == true && p["hidden"] != true)?;
    let raw = review.recorded["score"].as_str()?;
    let (a, b) = raw.split_once(['—', '–', '-', ':'])?;
    let (a, b) = (a.trim().parse::<u8>().ok()?, b.trim().parse::<u8>().ok()?);
    let won = review.recorded["result"] == "Win";
    let result = if won {
        ["Victory", "Victoire", "승리"][l]
    } else {
        ["Defeat", "Défaite", "패배"][l]
    };
    let accent = if won {
        Color::srgb(0x9befdf)
    } else {
        Color::srgb(0xe88795)
    };
    let stats = &owner["stats"];
    let per_round = |key: &str| {
        stats[key]
            .as_u64()
            .zip(stats["roundsPlayed"].as_u64())
            .filter(|(_, r)| *r > 0)
            .map(|(x, r)| x.saturating_add(r / 2) / r)
    };
    let mut hero = col()
        .key("demo-recap-hero")
        .w_full()
        .h(283.)
        .clip_rounded(1.)
        .shrink_by(0.)
        .fill(Color::srgb(0x101619))
        .pl(48.)
        .pr(20.)
        .py(20.)
        .gap(8.);
    if let Some(art) = &s.recap.art {
        if let Some(map) = &art.map {
            // Mirror the original scene's object-fit: cover; object-position: 50% 43%.
            // The modal has 16pt outer margins (its border does not consume layout).
            // Explicit texture placement changes the crop without copying the bitmap.
            let hero_width = rune::memo::window_size()
                .map_or(1008., |(w, _)| (w - 32.).min(1008.))
                .max(1.);
            let (w, h) = map.pixels().size();
            let map_view = el().absolute(0., 0.).w_full().h_full().a11y_hidden();
            let map_view = if w > 0 && h > 0 {
                let zoom = (hero_width / w as f32).max(283. / h as f32);
                let (draw_w, draw_h) = (w as f32 * zoom, h as f32 * zoom);
                map_view.pixels_wrap(
                    map.pixels(),
                    [
                        (hero_width - draw_w) * 0.5,
                        (283. - draw_h) * 0.43,
                        draw_w,
                        draw_h,
                    ],
                    rune::PixelsWrap::Extend,
                )
            } else {
                map_view.pixels_fit(map.pixels(), SurfaceFit::Fill)
            };
            hero = hero.child(map_view);
        }
        let scrim = t::body();
        hero = hero
            .child(
                el().absolute(0., 0.)
                    .w_full()
                    .h_full()
                    .linear_gradient(
                        std::f32::consts::FRAC_PI_2,
                        [
                            (0., scrim.alpha(0.90)),
                            (0.43, scrim.alpha(0.48)),
                            (0.80, scrim.alpha(0.0)),
                            (1., scrim.alpha(0.0)),
                        ],
                    )
                    .a11y_hidden(),
            )
            .child(
                el().absolute(0., 0.)
                    .w_full()
                    .h_full()
                    .linear_gradient(
                        0.,
                        [
                            (0., scrim),
                            (0.28, scrim.alpha(0.0)),
                            (0.82, scrim.alpha(0.0)),
                            (1., scrim.alpha(0.55)),
                        ],
                    )
                    .a11y_hidden(),
            );
        if let Some(agent) = &art.agent {
            hero = hero
                .child(
                    el().pin_frac(Some(0.33), Some(0.), Some(-0.11), Some(-0.62))
                        .pixels_fit(agent.pixels(), SurfaceFit::Fit)
                        .surface_anchor(rune::Align::Center, rune::Align::Start)
                        .a11y_hidden(),
                )
                .child(
                    el().absolute(0., 0.)
                        .w_full()
                        .h_full()
                        .linear_gradient(
                            0.,
                            [
                                (0., scrim.alpha(0.60)),
                                (0.32, scrim.alpha(0.0)),
                                (1., scrim.alpha(0.0)),
                            ],
                        )
                        .a11y_hidden(),
                );
        }
    }

    let identity = owner["name"].as_str().unwrap_or(name_fallback);
    let time = review.recorded["duration"].as_str().unwrap_or("—");
    let family = s.recap.font;
    let score_size = rune::memo::window_size()
        .map_or(156., |(w, h)| (w * 0.15).min(h * 0.24).clamp(80.5, 173.0));
    let caption = row().w_full().h(32.).center_y().gap(12.);
    let caption = match s.recap.art.as_ref().and_then(|art| art.mark.as_ref()) {
        Some(mark) => caption.child(
            el().size(24., 24.)
                .pixels_fit(mark.pixels(), SurfaceFit::Fit)
                .a11y_hidden(),
        ),
        None => caption,
    };
    let caption = caption.child(
        text("Abyss")
            .font(rune::tok::TextStyle::new(13.5, 650.))
            .color(t::primary()),
    ).child(row().h(24.).px(8.).center().radius(7.).fill(t::surface())
        .child(subdued(mode)));
    let caption = if (a > b) != won {
        caption.child(subdued(result))
    } else {
        caption
    };
    hero = hero
        .child(
            caption.child(el().grow(1.0)).child(
                action("demo-recap-dismiss", close_label)
                    .size(34., 34.)
                    .px(0.)
                    .radius(17.)
                    .fill(Color::srgba(0x000000b5))
                    .child(glyph("M6 6 18 18 M18 6 6 18", 16., t::primary()))
                    .on_press(close),
            ),
        )
        .child(
            row()
                .key("demo-recap-score")
                .role("group")
                .label(format!("{a} : {b}"))
                .h(170.)
                .gap(12.)
                .center_y()
                .child(
                    text(a.to_string())
                        .font(recap_style(score_size, family).tracking(-score_size * 0.025))
                        .color(accent),
                )
                .child(
                    text(":")
                        .font(recap_style(score_size * 0.44, family))
                        .color(accent.alpha(0.80)),
                )
                .child(
                    text(b.to_string())
                        .font(recap_style(score_size, family).tracking(-score_size * 0.025))
                        .color(t::primary()),
                ),
        )
        .child(
            row()
                .h(24.)
                .gap(12.)
                .center_y()
                .child(
                    text(identity)
                        .font(rune::tok::TextStyle::new(13., 650.))
                        .color(t::primary()),
                )
                .child(
                    row()
                        .gap(4.)
                        .center_y()
                        .child(glyph(
                            "M12 5a7 7 0 1 1-0.01 0 M12 8v4l3 2",
                            14.,
                            t::secondary(),
                        ))
                        .child(
                            text(time)
                                .font(rune::tok::TextStyle::new(13., 430.))
                                .color(t::secondary()),
                        ),
                ),
        );

    let metric = |label: &str, value: String| {
        col()
            .w(if label == "K/D/A" { 94. } else { 35. })
            .gap(4.)
            .role("group")
            .label(format!("{label} {value}"))
            .child(
                text(label)
                    .font(rune::tok::TextStyle::new(12., 500.))
                    .color(t::secondary()),
            )
            .child(
                text(value)
                    .font(recap_style(22., family))
                    .color(t::primary()),
            )
    };
    let metric_num = |key| per_round(key).map(|x| x.to_string()).unwrap_or("—".into());
    let mut metrics = row()
        .w_full()
        .h(78.)
        .shrink_by(0.)
        .px(48.)
        .gap(38.)
        .center_y()
        .child(metric(
            "K/D/A",
            owner["score"].as_str().unwrap_or("—").into(),
        ))
        .child(metric("ACS", metric_num("combatScore")))
        .child(metric("ADR", metric_num("damage")));
    if let Some(percent) = headshot_pct(stats) {
        metrics = metrics.child(metric("HS%", format!("{percent}%")));
    }
    metrics = metrics.child(el().grow(1.0));
    let mut rating = row().gap(12.).center_y();
    let rank = owner["rank"].as_str().filter(|v| *v == "Ascendant 2");
    if let Some((label, icon)) = rank.zip(s.recap.art.as_ref().and_then(|art| art.rank.as_ref())) {
        rating = rating.child(
            el().key("demo-recap-rank")
                .size(42., 42.)
                .role("img")
                .label(label)
                .pixels_fit(icon.pixels(), SurfaceFit::Fit),
        );
    }
    if let Some(rr) = review.recorded["delta"].as_str() {
        // Keep exact accessible value; only style its already existing suffix.
        let mut delta = row().center_y().gap(4.).role("group").label(rr);
        if let Some(points) = rr.strip_suffix(" RR") {
            delta = delta
                .child(text(points).font(recap_style(23., family)).color(accent))
                .child(
                    text("RR")
                        .font(rune::tok::TextStyle::new(10., 600.))
                        .color(accent),
                );
        } else {
            delta = delta.child(text(rr).font(recap_style(23., family)).color(accent));
        }
        rating = rating.child(delta);
    }
    metrics = metrics.child(rating);
    let mut timeline = col()
        .w_full()
        .h(47.)
        .shrink_by(0.)
        .px(48.)
        .justify_center()
        .gap(4.);
    if let Some(rounds) = review.recorded["roundTimeline"]
        .as_array()
        .filter(|r| !r.is_empty() && r.len() <= 48)
    {
        timeline = timeline.child(subdued(
            [
                "Demo round timeline",
                "Chronologie des manches fictive",
                "데모 라운드 기록",
            ][l],
        ));
        let mut strip = row().gap(3.).w_full();
        for (i, round) in rounds.iter().enumerate() {
            let (label, color) = match round["won"].as_bool() {
                Some(true) => (["Win", "Victoire", "승리"][l], Color::srgb(0x356958)),
                Some(false) => (["Loss", "Défaite", "패배"][l], Color::srgb(0x683640)),
                _ => (["Unknown", "Indéterminée", "알 수 없음"][l], t::muted()),
            };
            let marks = round["events"].as_array().map_or(0, Vec::len);
            strip = strip.child(
                col()
                    .grow(1.)
                    .h(23.)
                    .radius(4.)
                    .center()
                    .fill(color)
                    .key(format!("demo-recap-round-{}", i + 1))
                    .label(format!("{}, {label}, {marks}", i + 1))
                    .child(body((i + 1).to_string())),
            );
        }
        timeline = timeline.child(strip);
    } else {
        let (key, status) = if review.recorded["enrichmentPending"] == true {
            (
                "demo-recap-timeline-pending",
                [
                    "Synchronizing match details…",
                    "Synchronisation des détails de la partie…",
                    "경기 정보 동기화 중…",
                ][l],
            )
        } else {
            (
                "demo-recap-timeline-unavailable",
                [
                    "Round timeline unavailable",
                    "Chronologie des manches indisponible",
                    "라운드 기록 없음",
                ][l],
            )
        };
        timeline = timeline.child(subdued(status).key(key).role("status"));
    };
    let rule = || el().w_full().h(1.0).shrink_by(0.).fill(t::edge());
    let modal = col()
        .key("demo-match-recap")
        .role("dialog")
        .label(title)
        .w_full()
        .max_w(1008.)
        .radius(18.)
        .clip_rounded(18.0)
        .border(1., Color::srgba(0xece8e162))
        .fill(t::surface())
        .modal_tx(false, close)
        .child(hero)
        .child(rule())
        .child(metrics)
        .child(rule())
        .child(timeline)
        .child(rule())
        .child(
            row()
                .w_full()
                .h(63.)
                .shrink_by(0.)
                .px(48.)
                .gap(14.)
                .center_y()
                .justify_end()
                .child(crate::preview_poster_flow::button(s))
                .child(
                    peaks_rune::native_ui::selected_action("demo-recap-full-report", full_label, true)
                        .h(34.)
                        .w(150.)
                        .radius(12.)
                        .fill(t::accent())
                        .child(
                            row()
                                .gap(3.)
                                .center_y()
                                .child(
                                    text(full_label)
                                        .font(rune::tok::type_::BODY)
                                        .color(t::body()),
                                )
                                .child(glyph("M7 17 17 7 M8 7h9v9", 12., t::body())),
                        )
                        .on_press(close),
                ),
        );
    Some(
        col()
            .key("preview-recap-overlay")
            .absolute(0., 0.)
            .w_full()
            .h_full()
            .center()
            .px(16.)
            .fill(Color::srgba(0x00000080))
            .child(modal),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn exact_headshot_evidence_is_rounded_and_missing_data_is_not_fabricated() {
        assert_eq!(
            headshot_pct(&json!({"headshots":19,"bodyshots":39,"legshots":3})),
            Some(31)
        );
        assert_eq!(headshot_pct(&json!({"headshots":19,"bodyshots":39})), None);
        assert_eq!(
            headshot_pct(&json!({"headshots":0,"bodyshots":0,"legshots":0})),
            None
        );
        assert_eq!(
            headshot_pct(&json!({"headshots":u64::MAX,"bodyshots":u64::MAX,"legshots":0})),
            Some(50)
        );
    }
}
