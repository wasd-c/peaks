//! Native VALORANT profile, based on the incumbent rank / form / history layout.
//! Every identity and match is synthetic; artwork is loaded from bundled assets.
use crate::profile_art::{Batch, decode};
use crate::{Shell, action, body, subdued, theme as t};
use rune::{
    Color, El, Image, ScrollSpec, Shape, ShapeGradient, SurfaceFit, canvas_with, col, el, row,
    text, tok::type_,
};
use serde_json::Value;
use peaks_rune::native_profile_visuals::{Glyph, glyph, icon_text};
use std::sync::OnceLock;

type Lang = [&'static str; 3];
const RANK: Lang = ["Ascendant 2", "Ascendant 2", "초월자 2"];
const TOP: Lang = ["Most played", "Le plus joué", "가장 많이 플레이"];
const EVOLUTION: Lang = ["Rank progression", "Évolution du classement", "랭크 변화"];
const HISTORY: Lang = ["Match history", "Historique des parties", "경기 기록"];
const ALL_MODES: Lang = ["All modes", "Tous les modes", "모든 모드"];
const COMPETITIVE: Lang = ["Competitive", "Compétition", "경쟁전"];
const MODES: [Lang; 2] = [ALL_MODES, COMPETITIVE];
const ALL_ACTS: Lang = ["All acts", "Tous les actes", "모든 액트"];
const ALL_AGENTS: Lang = ["All agents", "Tous les agents", "모든 요원"];
const ALL_MAPS: Lang = ["All maps", "Toutes les cartes", "모든 맵"];
const FILTER_LABELS: [Lang; 3] = [
    ["Act", "Acte", "액트"],
    ["Agent", "Agent", "요원"],
    ["Map", "Carte", "맵"],
];
const ACTS: [&str; 1] = [""];
const AGENTS: [&str; 2] = ["", "Omen"];
const MAPS: [&str; 4] = ["", "Abyss", "Ascent", "Lotus"];
const OPTIONS: [&[&str]; 3] = [&ACTS, &AGENTS, &MAPS];
const FILTER_KEYS: [&str; 3] = ["val-act-filter", "val-agent-filter", "val-map-filter"];
const MODE_KEYS: [&str; 2] = ["val-mode-all", "val-mode-comp"];
const MATCH_KEYS: [&str; 3] = ["val-match-abyss", "val-match-ascent", "val-match-lotus"];
const RESET: Lang = ["Clear filters", "Effacer les filtres", "필터 지우기"];
const EMPTY: Lang = [
    "No matches in this selection",
    "Aucune partie avec cette sélection",
    "선택한 조건에 맞는 경기가 없습니다",
];
const BACK: Lang = [
    "Back to match history",
    "Retour à l’historique",
    "경기 기록으로 돌아가기",
];
const STAT_LABELS: [Lang; 6] = [
    ["Win rate", "Taux de victoire", "승률"],
    ["K/D", "K/D", "K/D"],
    ["Damage / round", "Dégâts / round", "라운드당 피해"],
    ["Headshot %", "Tirs à la tête", "헤드샷 비율"],
    ["ACS", "ACS", "ACS"],
    ["Recent form", "Derniers résultats", "최근 전적"],
];
const WON: Lang = ["Victory", "Victoire", "승리"];
const LOST: Lang = ["Defeat", "Défaite", "패배"];
const DRAW: Lang = ["Draw", "Nul", "무승부"];
const WIN_SHORT: Lang = ["W", "V", "승"];
const LOSS_SHORT: Lang = ["L", "D", "패"];
const DRAW_SHORT: Lang = ["D", "N", "무"];
const DEMO: Lang = [
    "Offline preview with synthetic matches.",
    "Aperçu hors ligne avec des parties fictives.",
    "오프라인 예시 경기 미리보기",
];
const ADVANCED: Lang = ["Advanced statistics", "Statistiques avancées", "고급 통계"];

fn positive() -> Color {
    Color::srgb(0x56e5bd)
}
fn negative() -> Color {
    Color::srgb(0xfc7185)
}
fn val_accent() -> Color {
    Color::srgb(0xff5d73)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ResultKind {
    Win,
    Loss,
    Draw,
}
impl ResultKind {
    fn label(self, l: usize) -> &'static str {
        match self {
            Self::Win => WON[l],
            Self::Loss => LOST[l],
            Self::Draw => DRAW[l],
        }
    }
    fn color(self) -> Color {
        match self {
            Self::Win => positive(),
            Self::Loss => negative(),
            Self::Draw => t::secondary(),
        }
    }
}

#[derive(Clone, Copy)]
struct Match {
    mode: usize,
    act: usize,
    agent: usize,
    map: usize,
    score: [u8; 2],
    verdict: ResultKind,
    roster_verdict: ResultKind,
    fixture_day: u8,
    rr: Option<i16>,
    kda: [u8; 3],
    acs: u16,
    damage_per_round: f32,
    hs: f32,
    time: Lang,
}

fn matches() -> &'static [Match] {
    static DATA: OnceLock<Option<[Match; 3]>> = OnceLock::new();
    DATA.get_or_init(project_reference)
        .as_ref()
        .map(<[_; 3]>::as_slice)
        .unwrap_or_default()
}
fn project_reference() -> Option<[Match; 3]> {
    let v: Value =
        serde_json::from_str(include_str!("../fixtures/valorant-profile-reference.json")).ok()?;
    if v["id"] != "own-aureline" || v["riotId"] != "Aurélïne#EUW" || v["rank"]["rating"] != 74 {
        return None;
    }
    let rows: &[Value; 3] = v["rows"].as_array()?.as_slice().try_into().ok()?;
    let make = |i: usize, item: &Value| {
        let map_dir = MAPS[i + 1];
        if item["id"] != ["v-1", "v-2", "v-3"][i]
            || item["map"] != map_dir
            || item["agent"] != "Omen"
            || item["mode"] != "Competitive"
        {
            return None;
        }
        let s = &item["stats"];
        let counts = |key: &str| s[key].as_u64().and_then(|n| u16::try_from(n).ok());
        let kda = [
            counts("kills")?.try_into().ok()?,
            counts("deaths")?.try_into().ok()?,
            counts("assists")?.try_into().ok()?,
        ];
        let rounds = counts("roundsPlayed")?.max(1);
        let shots = [
            counts("headshots")?,
            counts("bodyshots")?,
            counts("legshots")?,
        ];
        let total = shots.iter().copied().map(u32::from).sum::<u32>();
        if total == 0 || counts("roundsPlayed")? == 0 {
            return None;
        }
        let n = |x: usize| item["score"][x].as_u64().and_then(|n| u8::try_from(n).ok());
        Some(Match {
            mode: 1,
            act: 0,
            agent: 1,
            map: i + 1,
            score: [n(0)?, n(1)?],
            verdict: match item["summaryResult"].as_str()? {
                "Win" => ResultKind::Win,
                "Loss" => ResultKind::Loss,
                "Draw" => ResultKind::Draw,
                _ => return None,
            },
            roster_verdict: if item["rosterWon"].as_bool()? {
                ResultKind::Win
            } else {
                ResultKind::Loss
            },
            fixture_day: u8::try_from(item["day"].as_u64()?).ok()?,
            rr: Some(i16::try_from(item["delta"].as_i64()?).ok()?),
            kda,
            acs: ((u32::from(counts("combatScore")?) + u32::from(rounds) / 2) / u32::from(rounds))
                .try_into()
                .ok()?,
            damage_per_round: f32::from(counts("damage")?) / f32::from(rounds),
            hs: 100.0 * f32::from(shots[0]) / total as f32,
            time: [
                ["42 min ago", "il y a 42 minutes", "42분 전"],
                ["3h ago", "il y a 3 heures", "3시간 전"],
                ["Yesterday", "Hier", "어제"],
            ][i],
        })
    };
    Some([make(0, &rows[0])?, make(1, &rows[1])?, make(2, &rows[2])?])
}

#[derive(Default)]
struct Artwork {
    rank: Option<Image>,
    portrait: Option<Image>,
    omen: Option<Image>,
    scene: Option<Image>,
    maps: [Option<Image>; 3],
}
pub(crate) fn start_art(s: &mut Shell) {
    Batch::request(
        s,
        |s| &mut s.valorant_profile.art,
        || {
            let [rank, portrait, omen, scene, abyss, ascent, lotus] = decode([
                (
                    peaks_rune::native_rank_art::RankArt::ValAscendant2.bytes(),
                    64.0,
                ),
                (
                    peaks_rune::native_preview_art::PreviewArt::ValOmenPosterPortrait.bytes(),
                    310.0,
                ),
                (
                    peaks_rune::native_portrait_catalog::square_agent_bytes("8e253930-4c05-31dd-1b6c-968525494517").expect("bundled Omen icon"),
                    36.0,
                ),
                (
                    crate::profile_art::valorant_maps::ASCENT,
                    345.0,
                ),
                (
                    crate::profile_art::valorant_maps::ABYSS,
                    200.0,
                ),
                (
                    crate::profile_art::valorant_maps::ASCENT,
                    200.0,
                ),
                (
                    crate::profile_art::valorant_maps::LOTUS,
                    200.0,
                ),
            ]);
            Artwork {
                rank,
                portrait,
                omen,
                scene,
                maps: [abyss, ascent, lotus],
            }
        },
    );
}

pub(crate) struct State {
    mode: usize,
    criteria: [usize; 3],
    selected: Option<usize>,
    show_performance: bool,
    rank_cursor: Option<usize>,
    art: Batch<Artwork>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            mode: 1,
            criteria: [0; 3],
            selected: None,
            show_performance: false,
            rank_cursor: None,
            art: Batch::default(),
        }
    }
}

impl State {
    fn reset_filters(&mut self) {
        self.mode = 0;
        self.criteria = [0; 3];
        self.selected = None;
    }
    fn set_mode(&mut self, mode: usize) {
        self.mode = mode;
        self.selected = None;
    }
    fn cycle(&mut self, filter: usize) {
        self.criteria[filter] = (self.criteria[filter] + 1) % OPTIONS[filter].len();
        self.selected = None;
    }
    fn visible(&self) -> impl Iterator<Item = (usize, &'static Match)> + '_ {
        matches().iter().enumerate().filter(|(_, item)| {
            (self.mode == 0 || self.mode == item.mode)
                && self
                    .criteria
                    .into_iter()
                    .zip([item.act, item.agent, item.map])
                    .all(|(f, value)| f == 0 || f == value)
        })
    }
    pub(crate) fn has_detail(&self) -> bool {
        self.selected.is_some()
    }
    pub(crate) fn abyss_selected(&self) -> bool {
        self.selected == Some(0)
    }
    pub(crate) fn open_abyss_report(&mut self) {
        self.selected = Some(0);
        self.show_performance = false;
    }
    pub(crate) fn performance(&self) -> bool {
        self.show_performance
    }
    pub(crate) fn show_report_performance(&mut self, value: bool) {
        self.show_performance = value;
    }
    pub(crate) fn reset_detail(&mut self) {
        self.selected = None;
    }
}

fn section(label: &str) -> El {
    text(label.to_owned())
        .role("heading")
        .level(2)
        .font(rune::tok::TextStyle::new(14.,600.))
        .color(t::primary())
}
fn frame() -> El {
    col()
        .gap(t::step(3.0))
        .px(t::step(4.0))
        .py(t::step(4.0))
        .radius(t::step(3.0))
        .fill(profile_card())
}
fn profile_card() -> Color {
    Color::srgb(0x1a2230)
}
fn image(img: Option<&Image>, width: f32, height: f32) -> El {
    let node = el().size(width, height);
    if let Some(img) = img {
        node.pixels_fit(img.pixels(), SurfaceFit::Fit)
    } else {
        node
    }
}
fn number(value: f32, places: usize, l: usize) -> String {
    let value = format!("{value:.places$}");
    if l == 1 {
        value.replace('.', ",")
    } else {
        value
    }
}
fn score(score: [u8; 2]) -> String {
    format!("{} : {}", score[0], score[1])
}
fn delta(rr: i16) -> String {
    format!("{rr:+} RR")
}
#[cfg(test)]
fn needs_verdict(item: &Match) -> bool {
    use std::cmp::Ordering::*;
    let inferred = match item.score[0].cmp(&item.score[1]) {
        Greater => ResultKind::Win,
        Less => ResultKind::Loss,
        Equal => ResultKind::Draw,
    };
    item.verdict != inferred
}

fn hero(state: &State, l: usize, wide: f32) -> El {
    let h = 182. + 34. * wide;
    let art = &state.art.images;
    let mut tile = col()
        .key("valorant-current-rating")
        .role("group")
        .w_full()
        .h(h)
        .grow(1.0)
        .flex_basis(0.)
        .min_w(0.)
        .clip_rounded(12.)
        .fill(profile_card());
    if let Some(scene) = &art.scene {
        tile = tile.child(
            el().absolute(0., 0.)
                .w_full()
                .h_full()
                .pixels_fit(scene.pixels(), SurfaceFit::Fill)
                .a11y_hidden(),
        ).child(
            // Source CSS mask-image: a nearly horizontal transparent-to-opaque
            // mask on the scene only, not on the foreground agent art.
            el().absolute(0.,0.).w_full().h_full().linear_gradient(
                100_f32.to_radians(), [(0.,profile_card()), (0.92,profile_card().alpha(0.0))]
            ).a11y_hidden(),
        );
    }
    if let Some(portrait) = &art.portrait {
        tile = tile.child(
            el().pin_frac(Some(0.76), Some(0.), None, None)
                .size(0., 0.)
                .child(
                    el().absolute(-0.5 * (2.72 * 1024. / 930.) * h, -0.25 * h)
                        .size(h * 2.72 * 1024. / 930., h * 2.72)
                        .pixels_fit(portrait.pixels(), SurfaceFit::Fill),
                )
                .a11y_hidden(),
        );
    }
    tile = tile
        .child(
            el().absolute(0.,0.).w_full().h_full().linear_gradient(0.,[
                (0.,Color::srgb(0x08090b)),(0.17,Color::srgba(0x08090bb8)),
                (0.42,Color::srgba(0x08090b00)),(1.,Color::TRANSPARENT),
            ]).a11y_hidden(),
        ).child(
            el().absolute(0.,0.).w_full().h_full().linear_gradient(std::f32::consts::FRAC_PI_2,[
                (0.,profile_card()),(0.41,profile_card().alpha(0.72)),(0.73,profile_card().alpha(0.0)),
                (1.,profile_card().alpha(0.0)),
            ]).a11y_hidden(),
        );
    let region = [
        "Region not detected",
        "Région non détectée",
        "지역을 확인하지 못함",
    ][l];
    let em = 72. + 24. * wide;
    tile.child(
        col()
            .w_full()
            .h_full()
            .px(24.)
            .py(12. + 8. * wide)
            .gap(8. + 4. * wide)
            .child(
                row()
                    .w_full()
                    .h(17.)
                    .gap(14.)
                    .center_y()
                    .child(icon_text(Glyph::Region,13.,region,12.5,650.,t::primary()))
                    .child(icon_text(Glyph::Star,13.,"284",12.,600.,t::secondary()))
                    .child(icon_text(Glyph::Swords,13.,matches().len().to_string(),12.,600.,t::secondary())),
            )
            .child(
                row()
                    .w_full()
                    .grow(1.)
                    .center_y()
                    .gap(8.+4.*wide)
                    .child(image(art.rank.as_ref(), em, em).a11y_hidden())
                    .child(
                        col()
                            .gap(5.)
                            .child(
                                text(RANK[l])
                                    .role("heading")
                                    .level(2)
                                    .font(rune::tok::TextStyle::new(26. + 5. * wide,700.).tracking(-0.45))
                                    .color(t::primary()),
                            )
                            .child(
                                row().gap(12.).center_y().child(text("74 RR").font(rune::tok::TextStyle::new(14.,700.)).color(t::primary())).child(
                                    row()
                                        .size(96. + 32. * wide, 3.0)
                                        .radius(1.5)
                                        .fill(Color::srgba(0xffffff1a))
                                        .child(
                                            el().w_frac(0.74).h_full().radius(1.5).fill(positive()),
                                        ),
                                ),
                            ),
                    ),
            )
            .child(
                row().w_full().justify_end().child(
                    col().gap(2.).items_end().child(text(TOP[l]).font(rune::tok::TextStyle::new(12.,500.)).color(t::primary())).child(
                        text(format!("Omen × {}", matches().len()))
                            .font(rune::tok::TextStyle::new(14., 680.))
                            .color(t::primary()),
                    ),
                ),
            ),
    )
}

fn chart(s: &Shell, l: usize, wide: f32) -> El {
    let data = matches();
    let mut deltas = [0i16; 3];
    let mut points = [0i16; 3];
    let mut cumulative = 0i16;
    for (i, m) in data.iter().rev().take(3).enumerate() {
        deltas[i] = m.rr.unwrap_or(0);
        cumulative += deltas[i];
        points[i] = cumulative;
    }
    let gained: i16 = deltas.iter().copied().filter(|n| *n > 0).sum();
    let lost: i16 = deltas.iter().copied().filter(|n| *n < 0).sum();
    let selected = s.valorant_profile.rank_cursor.unwrap_or(2).min(2);
    let chart_height = 98. + 29. * wide;
    let width_growth = 0.998+0.01*wide;
    let graph = canvas_with(move |[w, h], _| {
        let w = w.max(1.);
        let h = h.max(1.);
        let xy = |x: f32, y: f32| [w * x / 600., h * y / 120.];
        let norm_x = |i: usize| 10. + i as f32 * 290.;
        let hi = f32::from((*points.iter().max().unwrap_or(&0)).max(0));
        let lo = f32::from((*points.iter().min().unwrap_or(&0)).min(0));
        let ys = |p: i16| 6. + (hi - f32::from(p)) * 68. / (hi - lo).max(1.);
        let mut shape = Shape::new();
        for y in [6., 40., 74., 100.] {
            shape = shape.stroke(vec![xy(0., y), xy(600., y)], 1., Color::srgba(0xb7c5e019));
        }
        let coords: Vec<_> = points
            .into_iter()
            .enumerate()
            .map(|(i, p)| xy(norm_x(i), ys(p)))
            .collect();
        let base = xy(0., 82.)[1];
        let mut area = coords.clone();
        area.extend([[coords[2][0], base], [coords[0][0], base]]);
        shape = shape.fill_gradient(
            area,
            ShapeGradient::linear(
                [0., coords[2][1]],
                [0., base],
                [
                    (0., Color::srgba(0xff677632)),
                    (1., Color::srgba(0xff677604)),
                ],
            ),
        );
        shape = shape.stroke(coords.clone(), 2.25, val_accent());
        let tallest = deltas.iter().map(|n| n.abs()).max().unwrap_or(1).max(1);
        for (i, n) in deltas.into_iter().enumerate() {
            let height = 17. * f32::from(n.abs()) / f32::from(tallest);
            let xy0 = xy(norm_x(i) - 5., if n > 0 { 100. - height } else { 100. });
            shape = shape.rounded_rect(
                [xy0[0], xy0[1], w * 10. / 600., h * height / 120.],
                1.2,
                if n >= 0 {
                    positive().alpha(if i == selected { 1.0 } else { 0.72 })
                } else {
                    negative().alpha(0.72)
                },
            );
        }
        let [x, y] = coords[selected];
        shape
            .rounded_rect([x - 4.5, y - 4.5, 9., 9.], 4.5, t::primary())
            .rounded_rect([x - 3., y - 3., 6., 6.], 3., val_accent())
    })
    .h_full()
    .w_full()
    .a11y_hidden();
    let n = data.len();
    let mut chart = col()
        .key("valorant-rank-progression")
        .role("group")
        .label(EVOLUTION[l])
        .h(182. + 34. * wide)
        .grow(width_growth)
        .flex_basis(0.)
        .min_w(0.)
        .radius(12.)
        .px(20.)
        .py(14. + wide * 2.)
        .gap(9.)
        .fill(profile_card())
        .child(
            row()
                .w_full()
                .h(22.)
                .center_y()
                .gap(10.)
                .child(
                    text(EVOLUTION[l])
                        .font(rune::tok::TextStyle::new(14., 660.))
                        .color(t::primary()),
                )
                .child(subdued(format!(
                    "{n} {}",
                    ["matches", "parties", "경기"][l]
                )))
                .child(el().grow(1.0))
                .child(
                    text(delta(cumulative))
                        .font(rune::tok::TextStyle::new(18., 720.))
                        .color(positive()),
                ),
        );
    if n != 3 {
        return chart.child(subdued(
            [
                "No RR changes yet.",
                "Aucun changement de RR.",
                "RR 변화 없음",
            ][l],
        ));
    }
    let date = |day| {
        [
            format!("Dec {day}"),
            format!("{day} déc."),
            format!("12월 {day}일"),
        ][l]
            .clone()
    };
    let times = [
        data[2].fixture_day,
        data[1].fixture_day,
        data[0].fixture_day,
    ];
    let mut hit = row().absolute(0., 0.).w_full().h_full().gap(0.);
    for (i, m) in data.iter().rev().enumerate() {
        let name = format!(
            "{} · {} · {}",
            date(m.fixture_day),
            MAPS[m.map],
            delta(deltas[i])
        );
        hit = hit.child(
            el().key(format!("valorant-rank-point-{i}"))
                .role("button")
                .label(&name)
                .help(format!("{}, {}: {}", date(m.fixture_day), MAPS[m.map], delta(deltas[i])))
                .h_full()
                .grow(1.0)
                .flex_basis(0.)
                .min_w(0.)
                .focusable(true)
                .press_on_return()
                .on_press(move |s: &mut Shell| {
                    s.valorant_profile.rank_cursor = Some(i);
                }),
        );
    }
    chart = chart.child(col().w_full().h(chart_height).child(graph).child(hit));
    let footer = if let Some(active) = s.valorant_profile.rank_cursor {
        let j = active.min(2);
        let map = MAPS[data[2 - j].map];
        row().w_full().h(19.).center_y().gap(8.)
            .child(subdued(date(times[j])))
            .child(glyph(Glyph::Map,12.,t::secondary()))
            .child(subdued(map))
            .child(el().grow(1.))
            .child(text(delta(deltas[j])).font(rune::tok::TextStyle::new(12.,600.))
                .color(if deltas[j] < 0 {negative()} else {positive()}))
    } else {
        row()
            .w_full()
            .h(19.)
            .center_y()
            .gap(12.)
            .child(subdued(date(times[0])))
            .child(el().grow(1.0))
            .child(
                text(format!("↗ +{gained} RR"))
                    .font(rune::tok::TextStyle::new(12., 600.))
                    .color(positive()),
            )
            .child(
                text(format!("↘ {lost} RR"))
                    .font(rune::tok::TextStyle::new(12., 600.))
                    .color(negative()),
            )
            .child(el().grow(1.0))
            .child(subdued(date(times[2])))
    };
    chart.child(footer)
}

fn filters(model: &State, l: usize, wide:f32) -> El {
    let height=44.-4.*wide;
    let mut bar = row().w_full().h(height).gap(16.).center_y();
    for (mode, key) in MODE_KEYS.into_iter().enumerate() {
        let title = MODES[mode][l];
        let selected=model.mode==mode;
        let mut content=row().center_y().gap(6.);
        if mode==1 { content=content.child(glyph(Glyph::Rank,14.,val_accent())); }
        content=content.child(text(title).font(rune::tok::TextStyle::new(13.5,650.))
            .color(if selected {t::primary()} else {t::secondary()}));
        bar=bar.child(col().h_full().gap(0.)
            .child(action(key,title).h(height-2.).px(0.).radius(0.).fill(Color::TRANSPARENT)
                .checked(selected).child(content)
                .on_press(move |s:&mut Shell|s.valorant_profile.set_mode(mode)))
            .child(el().w_full().h(2.).fill(if selected {val_accent()} else {Color::TRANSPARENT})));
    }
    bar=bar.child(el().grow(1.));
    for (filter,key) in FILTER_KEYS.into_iter().enumerate() {
        let empty=[ALL_ACTS,ALL_AGENTS,ALL_MAPS][filter][l];
        let value=OPTIONS[filter][model.criteria[filter]];
        let chosen=if value.is_empty(){empty}else{value};
        let semantic=format!("{}: {chosen} · {}",FILTER_LABELS[filter][l], ["Next value","Valeur suivante","\u{B2E4}\u{C74C} \u{AC12}"][l]);
        let ink=if value.is_empty(){t::secondary()}else{val_accent()};
        let mut ctrl=row().key(key).role("button").label(semantic.clone()).help(semantic.replace('\u{00b7}', ":"))
            .focusable(true).press_on_return().h(32.).gap(5.).center_y().center().radius(8.)
            .px(3.).hover_fill(t::muted())
            .child(glyph([Glyph::CalendarRange,Glyph::User,Glyph::Map][filter],13.,ink));
        // Selection remains visibly explicit; the unchanged cycle action is
        // shown as a small icon plus current value, never a fake dropdown.
        if !value.is_empty() || wide>0.5 { ctrl=ctrl.child(text(chosen).font(rune::tok::TextStyle::new(12.,450.)).color(ink)); }
        bar=bar.child(ctrl.child(glyph(Glyph::ChevronDown,12.,ink))
            .on_press(move |s:&mut Shell|s.valorant_profile.cycle(filter)));
    }
    bar
}

fn performance(matches: &[(usize, &Match)], l: usize, wide: f32) -> El {
    let n = matches.len().max(1) as f32;
    let (mut wins, mut kills, mut deaths, mut adr, mut acs, mut hs) =
        (0, 0_u16, 0_u16, 0.0, 0.0, 0.0);
    for (_, m) in matches {
        wins += usize::from(m.verdict == ResultKind::Win);
        kills += u16::from(m.kda[0]);
        deaths += u16::from(m.kda[1]);
        adr += m.damage_per_round;
        acs += f32::from(m.acs);
        hs += m.hs;
    }
    let values = [
        format!("{}%", number(wins as f32 * 100. / n, 1, l)),
        number(kills as f32 / deaths.max(1) as f32, 2, l),
        number(adr / n, 1, l),
        format!("{}%", number(hs / n, 1, l)),
        number(acs / n, 0, l),
    ];
    let mut area = row()
        .key("valorant-profile-metrics")
        .w_full()
        .h(73. + 8. * wide)
        .px(20.)
        .gap(10.)
        .center_y()
        .radius(12.)
        .fill(profile_card());
    for (i,value) in values.into_iter().enumerate() {
        let ink=Color::srgb(0xb6c4d5);
        let icon= [Glyph::Trophy,Glyph::Swords,Glyph::Lightning,Glyph::Target,Glyph::Chart][i];
        area=area.child(col().grow(if wide>0.5 {[1.37,1.12,1.71,1.50,0.76][i]}else{[1.49,0.91,1.47,1.30,0.54][i]}).flex_basis(0.).min_w(0.).gap(5.)
            .child(row().center_y().gap(6.).min_w(0.).child(glyph(icon,14.,ink)).child(
                text(STAT_LABELS[i][l]).font(rune::tok::TextStyle::new(12.,450.)).color(ink).truncate()))
            .child(text(value).font(rune::tok::TextStyle::new(22.,750.)).color(t::primary())));
    }
    let mut form = row().gap(4.);
    let mut record = [0; 3];
    for (_, m) in matches.iter().take(10) {
        let (index, label) = match m.roster_verdict {
            ResultKind::Win => (0, WIN_SHORT[l]),
            ResultKind::Loss => (1, LOSS_SHORT[l]),
            ResultKind::Draw => (2, DRAW_SHORT[l]),
        };
        record[index] += 1;
        form = form.child(
            row()
                .size(20., 24.)
                .radius(6.)
                .fill(m.roster_verdict.color().alpha(0.15))
                .center()
                .child(
                    text(label)
                        .label(m.roster_verdict.label(l))
                        .font(rune::tok::TextStyle::new(10., 700.))
                        .color(m.roster_verdict.color()),
                ),
        );
    }
    area.child(el().size(1., 48.).fill(t::edge())).child(
        col()
            .key("valorant-recent-form")
            .grow(if wide>0.5 {1.8}else{1.84})
            .flex_basis(0.)
            .min_w(0.)
            .gap(8.)
            .px(10.)
            .child(
                row()
                    .w_full()
                    .gap(3.)
                    .center_y()
                    .child(text(STAT_LABELS[5][l]).font(rune::tok::TextStyle::new(12.,450.)).color(Color::srgb(0xb6c4d5)).grow(1.0).min_w(0.).truncate())
                    .child(row().gap(6.).center_y()
                        .child(text(format!("{} {}",record[0], WIN_SHORT[l])).font(rune::tok::TextStyle::new(11.,700.)).color(t::primary()))
                        .child(text(format!("{} {}",record[1], LOSS_SHORT[l])).font(rune::tok::TextStyle::new(11.,700.)).color(t::primary()))
                        .child(text(format!("{} {}",record[2], DRAW_SHORT[l])).font(rune::tok::TextStyle::new(11.,700.)).color(t::primary()))),
            )
            .child(form),
    )
}
fn metric_label() -> [Lang; 5] {
    [
        ["Score", "Score", "점수"],
        ["Rank / RR", "Rang / RR", "랭크 / RR"],
        ["K/D/A", "K/D/A", "K/D/A"],
        ["ACS", "ACS", "ACS"],
        ["HS%", "HS%", "HS%"],
    ]
}
fn history(state: &State, matches: &[(usize, &Match)], l: usize, wide: f32) -> El {
    let widths = [
        110. + 28. * wide,
        144. + 21. * wide,
        124. + 25. * wide,
        91. + 23. * wide,
        100. + 13. * wide,
    ];
    let mut header = row()
        .w_full()
        .h(40. + 8. * wide)
        .px(15.)
        .gap(8.)
        .center_y()
        .child(col().grow(1.).min_w(0.).child(row().center_y().gap(8.)
            .child(glyph(Glyph::History,16.,Color::srgb(0xb6c4d5))).child(section(HISTORY[l]))));
    for (i, label) in metric_label().iter().enumerate() {
        header = header.child(row().w(widths[i]).center().child(text(label[l]).font(rune::tok::TextStyle::new(12.,500.)).color(Color::srgb(0xacb9cc))));
    }
    header = header.child(el().w(14.));
    let mut group = col()
        .key("valorant-match-history")
        .role("list")
        .label(HISTORY[l])
        .w_full()
        .radius(12.)
        .clip_rounded(12.)
        .fill(profile_card())
        .child(header);
    for (id, m) in matches {
        let id = *id;
        let rating = m.rr.map_or_else(|| "—".into(), delta);
        let kda = format!("{} / {} / {}", m.kda[0], m.kda[1], m.kda[2]);
        let hs = format!("{}%", number(m.hs, 1, l));
        let label = m.roster_verdict.label(l);
        let valid_score = match m.score[0].cmp(&m.score[1]) {
            std::cmp::Ordering::Greater => ResultKind::Win,
            std::cmp::Ordering::Less => ResultKind::Loss,
            std::cmp::Ordering::Equal => ResultKind::Draw,
        };
        let mut result = col().w(widths[0]).center().child(
            row()
                .center()
                .gap(4.)
                .child(
                    text(m.score[0].to_string())
                        .font(rune::tok::TextStyle::new(16., 740.))
                        .color(m.roster_verdict.color()),
                )
                .child(subdued(":"))
                .child(
                    text(m.score[1].to_string())
                        .font(rune::tok::TextStyle::new(16., 600.))
                        .color(Color::srgb(0xb6c4d5)),
                ),
        );
        if valid_score != m.roster_verdict {
            result = result.child(subdued(label));
        }
        let row_ink = m.roster_verdict.color();
        let mut map = row().min_w(0.).grow(1.0).h_full().gap(13.).center_y();
        let map_widths:[f32;2]=[0.325,0.35];
        let map_width=map_widths[0]+(map_widths[1]-map_widths[0])*wide;
        let mut backdrop=el().absolute(0.,0.).h_full().w_frac(map_width).a11y_hidden();
        if let Some(art)=state.art.images.maps.get(id).and_then(Option::as_ref) {
            backdrop=backdrop.pixels_fit(art.pixels(),SurfaceFit::Fill).layer_opacity(0.48)
                .child(el().absolute(0.,0.).h_full().w_full().linear_gradient(std::f32::consts::FRAC_PI_2,[
                    (0.,Color::srgba(0x1b263500)), (0.5,Color::srgba(0x1c2a3790)),
                    (1.,Color::srgb(0x1d2d38)),
                ]).a11y_hidden());
        }
        let mut context=row().gap(6.).center_y().min_w(0.);
        if state.mode == 0 {
            context=context.child(text(COMPETITIVE[l]).font(rune::tok::TextStyle::new(12.,400.)).color(Color::srgb(0xacb9cc)));
        }
        let context=context.child(text(m.time[l]).font(rune::tok::TextStyle::new(12.,400.)).color(Color::srgb(0xacb9cc)).min_w(0.).truncate());
        map = map
            .child(
                image(state.art.images.omen.as_ref(), 48., 48.)
                    .radius(7.).fill(Color::srgb(0x1a3740))
                    .a11y_hidden(),
            )
            .child(
                col()
                    .min_w(0.)
                    .gap(2.)
                    .child(text(MAPS[m.map]).font(rune::tok::TextStyle::new(14.,680.)).color(t::primary()))
                    .child(context),
            );
        let row = row()
            .key(MATCH_KEYS[id])
            .role("button")
            .label(format!(
                "{} · {label} · {} · {kda}",
                MAPS[m.map],
                score(m.score)
            ))
            .w_full()
            .h(60. + 8. * wide)
            .px(15.)
            .gap(8.)
            .center_y()
            .fill(profile_card())
            .child(el().absolute(0.,0.).w_full().h_full().linear_gradient(std::f32::consts::FRAC_PI_2,[
                (0.,row_ink.alpha(0.)),(0.33,row_ink.alpha(0.06)),(0.85,row_ink.alpha(0.)),(1.,row_ink.alpha(0.)),
            ]).a11y_hidden())
            .child(backdrop)
            .hover_fill(Color::srgb(0x243040))
            .focusable(true)
            .press_on_return()
            .child(map)
            .child(result)
            .child(
                row()
                    .w(widths[1])
                    .gap(10.)
                    .center()
                    .child(image(state.art.images.rank.as_ref(), 28., 28.).a11y_hidden())
                    .child(
                        text(rating)
                            .font(rune::tok::TextStyle::new(12., 740.))
                            .color(if m.rr.unwrap_or(0) < 0 {
                                negative()
                            } else {
                                positive()
                            }),
                    ),
            )
            .child(row().w(widths[2]).center().child(text(kda).font(rune::tok::TextStyle::new(13.,600.)).color(t::primary())))
            .child(
                row()
                    .w(widths[3])
                    .center()
                    .child(text(m.acs.to_string()).font(rune::tok::TextStyle::new(13.,500.)).color(Color::srgb(0xacb9cc))),
            )
            .child(row().w(widths[4]).center().child(text(hs).font(rune::tok::TextStyle::new(13.,500.)).color(Color::srgb(0xacb9cc))))
            .child(row().w(14.).center().child(glyph(Glyph::ChevronRight,14.,t::secondary())))
            .on_press(move |s: &mut Shell, tx: &mut rune::Tx| {
                s.valorant_profile.show_performance = false;
                s.valorant_profile.selected = Some(id);
                if id == 0 {
                    crate::preview_abyss_report::start_art(s);
                }
                tx.focus_when_shown("val-back", true);
            });
        group = group.child(el().w_full().h(1.0).fill(t::edge())).child(row);
    }
    group
}

fn breakdown(state: &State,matches: &[(usize,&Match)], labels:&[&str], by_agent:bool,l:usize,wide:f32)->El {
    let title=if by_agent {["Agents","Agents","\u{C694}\u{C6D0}"][l]}else{["Maps","Cartes","\u{B9F5}"][l]};
    let mut panel=col().grow(1.).min_w(0.).radius(12.).px(16.).pb(8.).fill(profile_card())
        .child(row().w_full().h(40.+8.*wide).center_y().gap(8.)
            .child(glyph(if by_agent{Glyph::Users}else{Glyph::Map},16.,t::secondary()))
            .child(section(title)).child(el().grow(1.)).child(text(STAT_LABELS[0][l]).font(rune::tok::TextStyle::new(12.,500.)).color(Color::srgb(0xacb9cc))));
    for (id,label) in labels.iter().enumerate().skip(1) {
        let (wins,total)=matches.iter().filter(|(_,m)|if by_agent{m.agent==id}else{m.map==id})
            .fold((0,0),|(w,n),(_,m)|(w+usize::from(m.verdict==ResultKind::Win),n+1));
        if total==0 {continue;}
        let art=if by_agent{state.art.images.omen.as_ref()}else{state.art.images.maps.get(id-1).and_then(Option::as_ref)};
        let pct=wins as f32/total as f32;
        let portrait=el().size(40.,40.).radius(8.).fill(t::card());
        let portrait=if let Some(source)=art{portrait.pixels_fit(source.pixels(),SurfaceFit::Fill).a11y_hidden()}else{portrait};
        panel=panel.child(el().w_full().h(1.).fill(t::edge())).child(row().w_full().py(8.).center_y().gap(12.)
            .child(portrait).child(col().grow(1.).min_w(0.).gap(2.)
                .child(text(*label).font(rune::tok::TextStyle::new(13.,600.)).color(t::primary()))
                .child(text(format!("{total} {}",["matches","parties","\u{ACBD}\u{AE30}"][l])).font(rune::tok::TextStyle::new(12.,400.)).color(t::secondary())))
            .child(col().items_end().gap(6.)
                .child(text(format!("{} %",number(pct*100.,0,l))).font(rune::tok::TextStyle::new(13.,650.)).color(t::primary()))
                .child(row().size(64.,4.).radius(2.).fill(t::muted()).child(el().w_frac(pct).h_full().radius(2.).fill(positive())))));
    }
    panel
}

pub(crate) fn return_from_abyss(s: &mut Shell, tx: &mut rune::Tx) {
    s.valorant_profile.reset_detail();
    s.abyss_report.tag_dialog = None;
    s.recap.review = None;
    s.poster.close();
    if crate::account_view::return_to_owned_history(s,tx) { return; }
    tx.focus_when_shown(MATCH_KEYS[0], true);
}

fn details(id: usize, m: &Match, s: &Shell) -> El {
    if id == 0 {
        return crate::preview_abyss_report::content(s);
    }
    let l = s.language;
    let content = col()
        .gap(t::step(4.0))
        .child(
            row().child(action("val-back", BACK[l]).child(body(BACK[l])).on_press(
                move |s: &mut Shell, tx: &mut rune::Tx| {
                    s.valorant_profile.reset_detail();
                    s.recap.review = None;
                    s.poster.close();
                    tx.focus(MATCH_KEYS[id], true);
                },
            )),
        )
        .child(
            frame()
                .child(section(MAPS[m.map]))
                .child(row().gap(12.).center_y()
                    .child(subdued(MODES[m.mode][l]))
                    .child(glyph(Glyph::User,14.,t::secondary()))
                    .child(subdued(AGENTS[m.agent]))
                    .child(glyph(Glyph::History,14.,t::secondary()))
                    .child(subdued(m.time[l])))
                .child(
                    row().gap(12.).center_y()
                        .child(text(score(m.score)).font(type_::TITLE).color(m.verdict.color()))
                        .child(body(m.verdict.label(l)).color(m.verdict.color())),
                )
                .child(body(m.rr.map_or_else(|| "—".into(), delta)))
                .child(row().gap(16.).center_y()
                    .child(subdued(format!("K/D/A {} / {} / {}", m.kda[0], m.kda[1], m.kda[2])))
                    .child(subdued(format!("ACS {}", m.acs)))
                    .child(subdued(format!("HS {} %", number(m.hs, 1, l)))))
                .child(subdued(DEMO[l])),
        );
    col()
        .key("valorant-match-report-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(content)
}

pub(crate) fn view(s: &Shell, window_width: f32) -> El {
    let l = s.language;
    let state = &s.valorant_profile;
    if let Some((id, m)) = state
        .selected
        .and_then(|id| matches().get(id).map(|m| (id, m)))
    {
        return details(id, m, s);
    }
    let matches: Vec<_> = state.visible().collect();
    let wide = ((window_width - 1280.0) / 160.0).clamp(0.0, 1.0);
    let mut content = col()
        .key("valorant-profile-content")
        .w_full()
        .gap(t::step(3.0)+4.*wide)
        .child(
            row()
                .w_full()
                .gap(t::step(4.0))
                .child(hero(state, l, wide))
                .child(chart(s, l, wide)),
        )
        .child(
            col()
                .w_full()
                .h(45. - 4. * wide)
                .justify_end()
                .child(filters(state, l, wide))
                .child(el().w_full().h(1.0).fill(t::edge())),
        );
    if matches.is_empty() {
        content = content.child(
            frame().child(section(EMPTY[l])).child(
                row().child(
                    action("val-reset-empty", RESET[l])
                        .child(body(RESET[l]))
                        .on_press(|s: &mut Shell| s.valorant_profile.reset_filters()),
                ),
            ),
        );
    } else {
        content = content
            .child(performance(&matches, l, wide))
            .child(history(state, &matches, l, wide))
            .child(
                row()
                    .w_full()
                    .gap(t::step(4.0))
                    .child(breakdown(state,&matches,&AGENTS,true,l,wide))
                    .child(breakdown(state,&matches,&MAPS,false,l,wide)),
            )
            .child(frame().child(section(ADVANCED[l])).child(subdued(
                [
                    "Round- and weapon-level stats are unavailable in this sample.",
                    "Les données par round et par arme sont absentes de cet échantillon.",
                    "이 예시에는 라운드 및 무기 통계가 없습니다.",
                ][l],
            )));
    }
    if state.criteria != [0; 3] {
        content = content.child(
            row()
                .gap(t::step(3.0))
                .center_y()
                .child(
                    action("val-clear", RESET[l])
                        .child(body(RESET[l]))
                        .on_press(|s: &mut Shell| s.valorant_profile.reset_filters()),
                )
                .child(subdued(DEMO[l])),
        );
    } else {
        content = content.child(subdued(DEMO[l]));
    }
    col()
        .key("valorant-profile")
        .role("region")
        .label("VALORANT")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(content)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valorant_profile_modes_and_filter_labels_keep_contrast() {
        let app=rune::App::new(rune::AppSpec::new("Valorant contrast",(1100.,360.),
            Shell::default, |s,_| {
                col().w_full().h_full().fill(Color::srgb(0x0e141e))
                    .child(filters(&s.valorant_profile,s.language,1.))
            }));
        let mut rt=app.headless_runtime((1100.,360.),rune::Env{system_dark:true,scale:1.});
        for language in 0..3 {
            rt.update(move |s,tx| {tx.instant(); s.language=language;});
            rt.frame(0.);
            for key in ["val-mode-all","val-mode-comp","val-act-filter","val-agent-filter","val-map-filter"] {
                rt.pointer_move(1080.,350.);
                crate::preview_tests::assert_profile_button_contrast(&mut rt,key,Color::srgb(0x0e141e));
            }
        }
    }

    #[test]
    fn filter_intersection_and_reset_preserve_order_and_drop_detail() {
        let mut state = State {
            mode: 1,
            criteria: [0, 1, 2],
            selected: Some(0),
            show_performance: false,
            rank_cursor: None,
            art: Batch::default(),
        };
        assert_eq!(state.visible().map(|(id, _)| id).collect::<Vec<_>>(), [1]);
        state.cycle(2);
        assert!(state.selected.is_none());
        assert_eq!(state.visible().map(|(i, _)| i).collect::<Vec<_>>(), [2]);
        state.reset_filters();
        assert_eq!(state.visible().count(), matches().len());
    }

    #[test]
    fn completed_match_tabs_render_and_leave_no_identity_after_vault_lock() {
        let mut rt = crate::preview_app().headless_runtime(
            (1280., 720.),
            rune::Env {
                system_dark: true,
                scale: 1.,
            },
        );
        rt.update(|s, tx| {
            tx.instant();
            s.route = crate::Route::ValorantProfile;
            s.valorant_profile.selected = Some(0);
        });
        rt.frame(0.);
        assert!(rt.find("completed-match-scoreboard").is_some());
        assert!(rt.accessibility_json().to_string().contains("34:12"));
        let (x, y) = rt.find("val-report-performance").expect("scoreboard tab");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.1);
        assert!(rt.find("completed-match-performance").is_some());
        assert!(rt.accessibility_json().to_string().contains("318"));
        rt.update(|s, tx| {
            tx.instant();
            s.set_preview_locked(true);
        });
        rt.frame(0.2);
        assert!(rt.find("completed-match-performance").is_none());
        assert!(!rt.accessibility_json().to_string().contains("Aurélïne"));
    }

    #[test]
    fn result_is_not_inferred_from_the_surrender_score() {
        let mut item = matches()[2];
        item.score = [7, 6];
        item.verdict = ResultKind::Loss;
        assert!(needs_verdict(&item));
        assert_eq!(item.verdict.label(1), "Défaite");
        assert_eq!(score(item.score), "7 : 6");
    }

    #[test]
    fn authentic_fixture_keeps_team_verdict_and_summary_independent() {
        let data = matches();
        assert_eq!(data.len(), 3);
        assert_eq!(
            data.iter()
                .filter(|x| x.roster_verdict == ResultKind::Win)
                .count(),
            3
        );
        assert_eq!(
            data.iter().filter(|x| x.verdict == ResultKind::Win).count(),
            2
        );
        assert!(
            data.iter()
                .all(|x| x.kda == [24, 13, 6] && x.score == [13, 8])
        );
        assert_eq!(data.iter().map(|x| x.rr.unwrap()).sum::<i16>(), 29);
    }
}
