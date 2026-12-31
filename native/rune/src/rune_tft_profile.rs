//! Rune preview of the TFT account profile. The three historical boards are the
//! synthetic Electron browser fixture; no session, network or live provider.

use crate::profile_art::{Batch, decode};
use crate::{Shell, action, body, panel, subdued, theme as t};
use rune::{
    Align, Color, El, Icon, Image, Shape, SurfaceFit, Tx, canvas_with, col, el, icon, row, text,
    tok::{TextStyle, type_},
};

use peaks_rune::native_profile_visuals::{Glyph,glyph};

type Lang = [&'static str; 3];
const PERFORMANCE: Lang = [
    "Performance & compositions",
    "Performances et compositions",
    "성과 및 조합",
];
const SOLO: Lang = ["Solo modes", "Modes solo", "솔로 모드"];
const RANKED: Lang = ["Ranked", "Classé", "랭크"];
const AVERAGE: Lang = ["Average placement", "Placement moyen", "평균 순위"];
const TOP: Lang = ["Top 4 rate", "Taux de top 4", "상위 4위 비율"];
const FIRST_RATE: Lang = ["First place rate", "Taux de premières places", "1위 비율"];
const FIRST: Lang = ["First places", "Premières places", "1위 횟수"];
const DISTRIBUTION: Lang = [
    "Placement distribution",
    "Répartition des placements",
    "순위 분포",
];
const HISTORY: Lang = [
    "Match compositions",
    "Compositions des parties",
    "경기 조합",
];
const BOARD: Lang = ["Final board", "Plateau final", "최종 보드"];
const ITEMS: Lang = ["Equipped items", "Objets équipés", "장착 아이템"];
const TRAITS: Lang = ["Active traits", "Traits actifs", "활성 특성"];
const AUGMENTS: Lang = ["Augments", "Optimisations", "증강"];
const VIEW: Lang = ["View match", "Voir la partie", "경기 보기"];
const RETURN: Lang = ["Back to profile", "Retour au profil", "프로필로 돌아가기"];
const CLOSE: Lang = [
    "Close unit details",
    "Fermer le détail de l’unité",
    "유닛 정보 닫기",
];
const NO_MATCH: Lang = [
    "No TFT matches in this selection",
    "Aucune partie TFT dans cette sélection",
    "선택한 TFT 경기가 없어요",
];
const UNAVAILABLE: Lang = [
    "Composition unavailable",
    "Composition indisponible",
    "조합 정보 없음",
];
const CLEAR: Lang = ["Clear filters", "Effacer les filtres", "필터 지우기"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Unit {
    Sentinel,
    Briar,
    Belveth,
    Jinx,
    Illaoi,
    Akali,
    Bard,
    Aurora,
    Fiora,
}

impl Unit {
    const CATALOG: [Lang; 9] = [
        ["Sentinel", "Sentinelle", "파수꾼"],
        ["Briar", "Briar", "브라이어"],
        ["Bel'Veth", "Bel'Veth", "벨베스"],
        ["Jinx", "Jinx", "징크스"],
        ["Illaoi", "Illaoi", "일라오이"],
        ["Akali", "Akali", "아칼리"],
        ["Bard", "Bard", "바드"],
        ["Aurora", "Aurora", "오로라"],
        ["Fiora", "Fiora", "피오라"],
    ];

    fn name(self, l: usize) -> &'static str {
        Self::CATALOG[self as usize][l]
    }
    fn cost(self) -> u8 {
        [4, 1, 2, 2, 3, 2, 5, 3, 5][self as usize]
    }
}

const ITEM_LABELS: [Lang; 3] = [
    ["Infinity Edge", "Lame d’infini", "무한의 대검"],
    ["Bloodthirster", "Soif-de-sang", "피바라기"],
    [
        "Guinsoo's Rageblade",
        "Lame enragée de Guinsoo",
        "구인수의 격노검",
    ],
];
const TRAIT_LABELS: [Lang; 2] = [
    ["Anima", "Section Anima", "동물특공대"],
    ["Challenger", "Challenger", "도전자"],
];
const AUGMENT: Lang = ["Second Wind II", "Second souffle II", "재생의 바람 II"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Piece {
    unit: Unit,
    stars: u8,
    equipped: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Mode {
    #[default]
    Solo,
    Ranked,
}

#[derive(Clone, Copy)]
struct Match {
    key: &'static str,
    queue: u16,
    placement: Option<u8>,
    seconds: u32,
    level: u32,
    damage: Option<u32>,
    lp: i32,
    day_offset: u8,
    lead: Option<Unit>,
}

const MATCHES: [Match; 3] = [
    Match {
        key: "tft-match-1",
        queue: 1100,
        placement: Some(1),
        seconds: 2010,
        level: 9,
        damage: Some(142),
        lp: 33,
        day_offset: 0,
        lead: Some(Unit::Sentinel),
    },
    Match {
        key: "tft-match-2",
        queue: 1100,
        placement: Some(3),
        seconds: 1920,
        level: 8,
        damage: Some(111),
        lp: 33,
        day_offset: 1,
        lead: Some(Unit::Briar),
    },
    Match {
        key: "tft-match-3",
        queue: 1100,
        placement: Some(6),
        seconds: 1830,
        level: 7,
        damage: Some(80),
        lp: -21,
        day_offset: 2,
        lead: Some(Unit::Briar),
    },
];

impl Match {
    fn raw_board(self) -> Option<[Piece; 8]> {
        let units = [
            self.lead?,
            Unit::Belveth,
            Unit::Jinx,
            Unit::Illaoi,
            Unit::Akali,
            Unit::Bard,
            Unit::Aurora,
            Unit::Fiora,
        ];
        Some(std::array::from_fn(|i| Piece {
            unit: units[i],
            stars: if i == 0 { 3 } else { 2 },
            equipped: i < 3,
        }))
    }

    fn board(self) -> Option<[Piece; 8]> {
        let mut pieces = self.raw_board()?;
        pieces.sort_by_key(|piece| std::cmp::Reverse((piece.stars, piece.unit.cost())));
        Some(pieces)
    }
}

#[derive(Default)]
pub(crate) struct State {
    art: Batch<[Option<Image>; ART_COUNT]>,
    mode: Mode,
    selected: Option<usize>,
    selected_from_recent: bool,
    inspected: Option<(usize, Piece)>,
}

impl State {
    fn visible(&self) -> impl Iterator<Item = (usize, &'static Match)> + '_ {
        // The source fixture has only Ranked (queue 1100); both selectors
        // intentionally produce the same list. Do not invent Double Up rows.
        MATCHES
            .iter()
            .enumerate()
            .filter(|(_, game)| match self.mode {
                Mode::Solo => !matches!(game.queue, 1150 | 1160),
                Mode::Ranked => game.queue == 1100,
            })
    }

    fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
        self.selected = None;
        self.inspected = None;
    }
}

#[derive(Default, Debug)]
struct Summary {
    count: u32,
    observed: u32,
    top4: u32,
    first: u32,
    positions: [u32; 8],
    lp_won: i32,
    lp_lost: i32,
}

impl Summary {
    fn from<'a>(games: impl Iterator<Item = &'a Match>) -> Self {
        let mut stats = Self::default();
        for game in games {
            stats.count += 1;
            if game.lp > 0 {
                stats.lp_won += game.lp;
            } else {
                stats.lp_lost += game.lp;
            }
            if let Some(place) = game.placement.filter(|p| (1..=8).contains(p)) {
                stats.observed += 1;
                stats.first += u32::from(place == 1);
                stats.top4 += u32::from(place <= 4);
                stats.positions[usize::from(place - 1)] += 1;
            }
        }
        stats
    }

    fn ratio(n: u32, d: u32) -> Option<f64> {
        (d > 0).then(|| f64::from(n) / f64::from(d))
    }
    fn average(&self) -> Option<f64> {
        Self::ratio(
            self.positions
                .iter()
                .enumerate()
                .map(|(i, count)| (i as u32 + 1) * count)
                .sum(),
            self.observed,
        )
    }
}

fn display(value: Option<f64>, l: usize) -> String {
    value.map_or_else(
        || "—".into(),
        |number| {
            let formatted = format!("{number:.2}");
            let res = formatted.trim_end_matches('0').trim_end_matches('.');
            if l == 1 {
                res.replace('.', ",")
            } else {
                res.into()
            }
        },
    )
}

fn percent(value: Option<f64>, l: usize) -> String {
    value.map_or_else(
        || "—".into(),
        |number| {
            format!(
                "{}{}",
                display(Some(number * 100.0), l),
                if l == 1 { " %" } else { "%" }
            )
        },
    )
}

const ART_COUNT: usize = 11;
fn assets() -> [&'static [u8]; ART_COUNT] {
    [
    peaks_rune::native_preview_art::PreviewArt::TftSentinel.bytes(),
    peaks_rune::native_preview_art::PreviewArt::TftBriar.bytes(),
    peaks_rune::native_preview_art::PreviewArt::TftBelveth.bytes(),
    peaks_rune::native_preview_art::PreviewArt::TftJinx.bytes(),
    peaks_rune::native_preview_art::PreviewArt::TftIllaoi.bytes(),
    peaks_rune::native_preview_art::PreviewArt::TftAkali.bytes(),
    peaks_rune::native_preview_art::PreviewArt::TftBard.bytes(),
    peaks_rune::native_preview_art::PreviewArt::TftAurora.bytes(),
    peaks_rune::native_preview_art::PreviewArt::TftFiora.bytes(),
    peaks_rune::native_rank_art::RankArt::TftEmerald.bytes(),
    peaks_rune::native_preview_art::PreviewArt::TftArena.bytes(),
    ]
}

pub(crate) fn start_art(s: &mut Shell) {
    Batch::request(
        s,
        |s| &mut s.tft_profile.art,
        || {
            let assets = assets();
            decode(std::array::from_fn(|i| {
                (assets[i], if i == 10 { 432.0 } else { 60.0 })
            }))
        },
    );
}

fn art(state: &State, index: usize, side: f32, fallback: &str) -> El {
    let tile = el().size(side, side).radius(6.0).center().fill(t::card());
    match state.art.images[index].as_ref() {
        Some(icon) => tile
            .pixels_fit(icon.pixels(), SurfaceFit::Fit)
            .a11y_hidden(),
        None => tile.child(subdued(fallback)).a11y_hidden(),
    }
}

fn choice(key: &'static str, label: &'static str, selected: bool) -> El {
    peaks_rune::native_ui::selected_action(key, label, selected)
        .child(body(label).color(t::selected_foreground(selected)))
}

fn heading(label: &'static str) -> El {
    body(label).role("heading").level(2)
}

fn metric(label: &'static str, value: impl Into<String>) -> El {
    col()
        .grow(1.0)
        .gap(4.0)
        .px(12.0)
        .py(10.0)
        .child(subdued(label))
        .child(text(value.into()).font(type_::TITLE).color(t::primary()))
}

fn time(match_: &Match, l: usize) -> &'static str {
    if match_.day_offset == 0 {
        ["5h ago", "Il y a 5 h", "5시간 전"][l]
    } else {
        ["Yesterday", "Hier", "어제"][l]
    }
}

fn stars(piece: Piece, l: usize) -> String {
    match l {
        1 => format!("{} étoiles", piece.stars),
        2 => format!("{}성", piece.stars),
        _ => format!("{} stars", piece.stars),
    }
}

fn piece_key(index: usize, unit: Unit) -> String {
    format!("tft-unit-{index}-{}", unit as u8)
}

fn piece_view(state: &State, l: usize, index: usize, piece: Piece) -> El {
    let name = piece.unit.name(l);
    let cost_color =
        [0x93959b, 0x7dba99, 0x889cf1, 0xc592f0, 0xf0cb83][usize::from(piece.unit.cost() - 1)];
    col()
        .key(piece_key(index, piece.unit))
        .role("button")
        .label(format!("{name}, {}", stars(piece, l)))
        .focusable(true)
        .press_on_return()
        .focus_border(t::accent())
        .gap(2.0)
        .center()
        .grow(1.0)
        .hover_fill(t::muted())
        .radius(6.0)
        .on_press(move |s: &mut Shell, tx: &mut Tx| {
            s.tft_profile.inspected = Some((index, piece));
            tx.focus("tft-inspect-close", true);
        })
        .child(
            text("★".repeat(usize::from(piece.stars)))
                .font(type_::LABEL)
                .color(rune::Color::srgb(if piece.stars == 3 {
                    0xf1cd87
                } else {
                    0xd7dbe0
                }))
                .a11y_hidden(),
        )
        .child(
            row()
                .size(42.0, 42.0)
                .radius(6.0)
                .border(1.0, rune::Color::srgb(cost_color))
                .center()
                .child(art(state, piece.unit as usize, 40.0, name)),
        )
        .child(subdued(name))
}

fn inspector(state: &State, l: usize, index: usize, piece: Piece) -> El {
    let mut card = panel()
        .key("tft-inspector")
        .gap(8.0)
        .px(12.0)
        .py(10.0)
        .child(
            row()
                .center_y()
                .gap(10.0)
                .child(art(state, piece.unit as usize, 44.0, "?"))
                .child(
                    col()
                        .grow(1.0)
                        .child(body(piece.unit.name(l)))
                        .child(subdued(stars(piece, l))),
                )
                .child(
                    action("tft-inspect-close", CLOSE[l])
                        .child(body("×"))
                        .on_press(move |s: &mut Shell, tx: &mut Tx| {
                            s.tft_profile.inspected = None;
                            tx.focus(piece_key(index, piece.unit), true);
                        }),
                ),
        );
    if piece.equipped {
        let items = ITEM_LABELS.map(|name| name[l]).join(", ");
        card = card.child(col().gap(4.)
            .child(body(ITEMS[l]))
            .child(subdued(items).wrap()));
    }
    card
}

fn board(s: &Shell, index: usize, game: &Match) -> El {
    let l = s.language;
    let Some(pieces) = game.board() else {
        return subdued(UNAVAILABLE[l]).role("status");
    };
    let figures = pieces.into_iter().fold(
        row().w_full().gap(4.0).role("group").label(BOARD[l]),
        |line, piece| line.child(piece_view(&s.tft_profile, l, index, piece)),
    );
    let mut layout = col()
        .w_full()
        .gap(6.0)
        .child(figures)
        .child(
            subdued(format!("{}: {} ×4, {} ×3", TRAITS[l], TRAIT_LABELS[0][l], TRAIT_LABELS[1][l])).wrap(),
        )
        .child(subdued(format!("{}: {}", AUGMENTS[l], AUGMENT[l])).wrap());
    if let Some((source, piece)) = s
        .tft_profile
        .inspected
        .filter(|(source, _)| *source == index)
    {
        layout = layout.child(inspector(&s.tft_profile, l, source, piece));
    }
    layout
}

fn game_card(s: &Shell, index: usize, game: &'static Match, allow_open: bool) -> El {
    let l = s.language;
    let pos = game
        .placement
        .map_or_else(|| "—".into(), |p| format!("#{p}"));
    let pos_color = match game.placement {
        Some(1) => 0xead68a,
        Some(2..=4) => 0x86d8ae,
        _ => 0xa5a8b0,
    };
    let duration = format!("{}:{:02}", game.seconds / 60, game.seconds % 60);
    let level = match l {
        1 => format!("Niveau {}", game.level),
        2 => format!("레벨 {}", game.level),
        _ => format!("Level {}", game.level),
    };
    let mut line = row()
        .w_full()
        .center_y()
        .gap(10.0)
        .child(
            text(pos.clone())
                .font(type_::TITLE)
                .color(rune::Color::srgb(pos_color)),
        )
        .child(
            col()
                .grow(1.0)
                .child(body(RANKED[l]))
                .child(row().gap(6.).center_y()
                    .child(subdued(time(game,l)))
                    .child(glyph(Glyph::History,12.,t::secondary()))
                    .child(subdued(duration))),
        )
        .child(
            col()
                .child(subdued(level))
                .child(subdued(format!("{:+} LP", game.lp))),
        );
    if let Some(damage) = game.damage {
        line = line.child(subdued(format!(
            "{}: {damage}",
            ["Damage to players", "Dégâts aux joueurs", "플레이어 피해량"][l]
        )));
    }
    if allow_open {
        line = line.child(
            action(game.key, VIEW[l])
                .label(format!("{} · {pos} · {}", VIEW[l], time(game, l)))
                .child(body("↗"))
                .on_press(move |s: &mut Shell, tx: &mut Tx| {
                    s.tft_profile.selected = Some(index);
                    s.tft_profile.selected_from_recent = false;
                    s.tft_profile.inspected = None;
                    tx.scroll_to_instant("tft-profile-scroll", 0.0, 0.0);
                    tx.focus("tft-back", true);
                }),
        );
    }
    panel()
        .w_full()
        .px(12.0)
        .py(10.0)
        .gap(10.0)
        .child(line)
        .child(board(s, index, game))
}

fn placements(l: usize, s: &Summary) -> El {
    s.positions.into_iter().enumerate().fold(
        row().gap(8.0).w_full().role("group").label(DISTRIBUTION[l]),
        |bar, (i, count)| {
            let part = count as f32 / s.observed.max(1) as f32;
            let track = row().w_full().h(4.0).radius(2.0).fill(t::muted());
            let track = if count > 0 {
                track
                    .child(el().grow(part).h_full().radius(2.0).fill(t::accent()))
                    .child(el().grow(1.0 - part))
            } else {
                track
            };
            bar.child(
                col()
                    .grow(1.0)
                    .gap(4.0)
                    .child(
                        row()
                            .w_full()
                            .child(body(format!("#{}", i + 1)))
                            .child(el().grow(1.0))
                            .child(subdued(count.to_string())),
                    )
                    .child(track),
            )
        },
    )
}

// Color tokens mirror the incumbent TFT theme and place badges.
const HERO_CARD_RGB: u32 = 0x191523;
const CHART_CARD_RGB: u32 = 0x1b1626;
const TFT_ACCENT_RGB: u32 = 0xc4a0f3;
const GAIN_RGB: u32 = 0x94f8c3;
const LOSS_RGB: u32 = 0xffa4a8;
const RESULTS: Lang = [
    "Recent matches · All modes",
    "Dernières parties · Tous les modes",
    "최근 경기 · 전체 모드",
];
const PROGRESSION: Lang = ["Rank progression", "Évolution du classement", "랭크 변화"];
const CURRENT_RANK: Lang = ["Current rank", "Rang actuel", "현재 랭크"];
const STREAK: Lang = ["Streak", "Série", "연승"];
const PLACEMENT_KEYS: [&str; 3] = ["tft-recent-1", "tft-recent-2", "tft-recent-3"];

static STREAK_FLAME: Icon = Icon {
    name: "peaks-tft-fixture-streak",
    view: 0.0,
    body: r##"<svg viewBox="0 0 96 104" xmlns="http://www.w3.org/2000/svg"><defs><linearGradient id="tft-ember" x1="0" x2="0" y1="1" y2="0"><stop stop-color="#f19b35" stop-opacity=".12"/><stop offset=".29" stop-color="#f97426" stop-opacity=".91"/><stop offset=".8" stop-color="#ed5023" stop-opacity=".8"/><stop offset="1" stop-color="#8f3023" stop-opacity=".15"/></linearGradient></defs><path d="M22 96c6-11 5-28 11-43 4-9 12-10 14-21 7 6 6 13 13 18 2 3 3 6 3 12 3 10 3 24 11 34Z" fill="url(#tft-ember)"/><path d="m47 23 2-4 1 4-2 2Zm9 9 2-4 1 3-2 2Z" fill="#ca512b" opacity=".65"/></svg>"##,
};

fn recent_streak(games: &[Match]) -> Option<i32> {
    let first = games.first()?.placement.filter(|p| (1..=8).contains(p))?;
    let positive = first <= 4; // All three fixture matches are Ranked solo.
    let players = games
        .iter()
        .take_while(|game| {
            game.placement
                .is_some_and(|p| (1..=8).contains(&p) && (p <= 4) == positive)
        })
        .count() as i32;
    Some(if positive { players } else { -players })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct RatingPoint {
    delta: i32,
    cumulative: i32,
}

fn rating_points(games: &[Match]) -> Vec<RatingPoint> {
    let mut cumulative = 0;
    // The fixture rows are newest first. The history is plotted oldest first.
    games
        .iter()
        .rev()
        .map(|game| {
            cumulative += game.lp;
            RatingPoint {
                delta: game.lp,
                cumulative,
            }
        })
        .collect()
}

fn label(value: impl Into<String>) -> El {
    text(value.into())
        .font(TextStyle::new(11.0, 400.0))
        .color(t::secondary())
}

fn hero(s: &Shell) -> El {
    let l = s.language;
    let state = &s.tft_profile;
    let games = &MATCHES;
    let count = games.len();
    let mut content = col()
        .w_full()
        .h_full()
        .px(24.0)
        .py(24.0)
        .child(
            row()
                .key("tft-loaded-matches")
                .w(44.0)
                .h(22.0)
                .px(9.0)
                .gap(5.0)
                .center_y()
                .radius(7.0)
                .fill(t::muted())
                .label(format!(
                    "{} {count}",
                    ["Loaded matches", "Parties chargées", "불러온 경기"][l]
                ))
                .child(glyph(Glyph::Swords,12.,t::primary()))
                .child(text(count.to_string()).font(TextStyle::new(12.,500.)).color(t::primary())),
        )
        .child(el().h(24.0))
        .child(
            row()
                .h(32.0)
                .w_full()
                .center_y()
                .gap(8.0)
                .child(
                    text(["Recent matches","Dernières parties","최근 경기"][l])
                        .label(RESULTS[l])
                        .key("tft-recent-heading")
                        .role("heading")
                        .level(2)
                        .font(TextStyle::new(23.0, 620.0))
                        .color(t::primary()),
                )
                .child(label(["All modes","Tous les modes","전체 모드"][l]).a11y_hidden())
                .child(el().grow(1.0))
                .child(label(match l {
                    1 => format!("{count} parties sur 20 max."),
                    2 => format!("{count}경기 (최대 20경기)"),
                    _ => format!("{count} of up to 20 matches"),
                })),
        )
        .child(el().h(21.0));

    let tally = recent_streak(games);
    let mut flame = row().size(96.0, 104.0).center();
    if tally.is_some_and(|n| n >= 2) {
        flame = flame
            .child(
                el().absolute(19.0, 42.0)
                    .size(58.0, 56.0)
                    .radial_gradient(
                        [0.5, 0.70],
                        [29.0, 30.0],
                        [(0.0, Color::srgba(0xff732b55)), (1.0, Color::TRANSPARENT)],
                    )
                    .a11y_hidden(),
            )
            .child(icon(&STREAK_FLAME, 96.0).absolute(0.0, 4.0).a11y_hidden());
    }
    flame = flame.child(
        text(tally.map_or_else(|| "—".into(), |n| n.to_string()))
            .font(TextStyle::new(32.0, 450.0))
            .color(t::primary())
            .a11y_hidden(),
    );
    let streak = col()
        .key("tft-current-streak")
        .role("img")
        .label(format!(
            "{} · {}",
            ["Current streak", "Série actuelle", "현재 연속 기록"][l],
            tally.map_or_else(|| "—".into(), |n| n.to_string())
        ))
        .items_center()
        .child(flame)
        .child(label(STREAK[l]).a11y_hidden());
    let results = games
        .iter()
        .enumerate()
        .fold(row().gap(6.0).center_y(), |row, (i, game)| {
            let place = game.placement.filter(|p| (1..=8).contains(p));
            let (bg, fg) = match place {
                Some(1) => (Color::WHITE, Color::srgb(0x7d541c)),
                Some(2..=4) => (Color::srgb(0x393b3e), Color::srgb(0xe4e7ef)),
                _ => (Color::srgb(0x131416), t::primary()),
            };
            let placement = place.map_or_else(|| "—".into(), |p| format!("#{p}"));
            row.child(
                action(PLACEMENT_KEYS[i], VIEW[l])
                    .label(format!("{placement} · {} · {}", time(game, l), VIEW[l]))
                    .h(24.0)
                    .w(24.0)
                    .min_w(24.0)
                    .px(0.0)
                    .radius(6.0)
                    .fill(bg)
                    // The standing first-place warm foreground needs a
                    // light surface in all interaction states.
                    .hover_fill(if place == Some(1) {t::primary()} else {t::muted()})
                    .press_fill(if place == Some(1) {t::accent()} else {t::card()})
                    .border(1.0, t::edge())
                    .child(text(placement).font(TextStyle::new(11.0, 650.0)).color(fg))
                    .on_press(move |s: &mut Shell, tx: &mut Tx| {
                        s.tft_profile.selected = Some(i);
                        s.tft_profile.selected_from_recent = true;
                        s.tft_profile.inspected = None;
                        tx.scroll_to_instant("tft-profile-scroll", 0.0, 0.0);
                        tx.focus("tft-back", true);
                    }),
            )
        });
    content = content
        .child(
            row()
                .h(116.0)
                .gap(16.0)
                .center_y()
                .child(streak)
                .child(results),
        )
        .child(el().h(35.0))
        .child(
            row()
                .key("tft-current-rank")
                .h(58.0)
                .gap(12.0)
                .center_y()
                .child({
                    let badge=el().size(64.,64.).center();
                    match state.art.images[9].as_ref() {
                        Some(image)=>badge.pixels_fit(image.pixels(),SurfaceFit::Fit).a11y_hidden(),
                        None=>badge.child(subdued("II")).a11y_hidden(),
                    }
                })
                .child(
                    col()
                        .gap(8.0)
                        .child(
                            text(CURRENT_RANK[l])
                                .font(TextStyle::new(13.0, 400.0))
                                .color(t::secondary()),
                        )
                        .child(
                            row()
                                .items_end()
                                .gap(4.0)
                                .child(
                                    text(["Emerald II", "Émeraude II", "에메랄드 II"][l])
                                        .font(TextStyle::new(23.0, 500.0))
                                        .color(t::primary()),
                                )
                                .child(
                                    text("31 LP")
                                        .font(TextStyle::new(13.0, 400.0))
                                        .color(t::secondary()),
                                ),
                        ),
                ),
        );

    let mut card = panel()
        .key("tft-recent-hero")
        .w_full()
        .h(360.0)
        .clip_rounded(18.0)
        .fill(Color::srgb(HERO_CARD_RGB));
    if let Some(arena) = state.art.images[10].as_ref() {
        let art_bounds = || el().pin_frac(Some(0.40), Some(0.0), Some(0.0), Some(0.0));
        let ground = Color::srgb(HERO_CARD_RGB);
        card = card
            .child(
                art_bounds()
                    .key("tft-arena-art")
                    .pixels_fit(arena.pixels(), SurfaceFit::Fill)
                    .surface_anchor(Align::Center, Align::Start)
                    .layer_opacity(0.72)
                    .a11y_hidden(),
            )
            .child(
                art_bounds()
                    // Combine Electron's 70%-width left alpha mask and horizontal
                    // surface scrim into opaque-to-clear stops. Rune's headless
                    // renderer does not fade the image consistently with mask_fade_x.
                    .linear_gradient(
                        std::f32::consts::FRAC_PI_2,
                        [
                            (0.0, ground),
                            (0.25, ground.alpha(0.86)),
                            (0.50, ground.alpha(0.58)),
                            (0.70, ground.alpha(0.25)),
                            (1.0, ground.alpha(0.0)),
                        ],
                    )
                    .a11y_hidden(),
            )
            .child(
                art_bounds()
                    .linear_gradient(
                        0.0,
                        [
                            (0.0, ground),
                            (0.70, ground.alpha(0.0)),
                            (1.0, ground.alpha(0.0)),
                        ],
                    )
                    .a11y_hidden(),
            );
    }

    card.child(content).child(el().absolute(0.,0.).w_full().h_full().radius(18.).border(1.,t::edge()).a11y_hidden())
}

fn rank_chart(l: usize) -> El {
    let stats = Summary::from(MATCHES.iter());
    let points = rating_points(&MATCHES);
    let chart_label = points
        .iter()
        .map(|p| format!("{:+} LP", p.delta))
        .collect::<Vec<_>>()
        .join(", ");
    let canvas = canvas_with(move |[w, h], _| {
        // Match the source 600×200 SVG: fit with a centered view box, no extrapolated history.
        let scale = (w / 600.0).min(h / 200.0);
        let x0 = (w - 600.0 * scale) / 2.0;
        let y0 = (h - 200.0 * scale) / 2.0;
        let map = |x: f32, y: f32| [x0 + x * scale, y0 + y * scale];
        let low = points
            .iter()
            .map(|p| p.cumulative)
            .min()
            .unwrap_or(0)
            .min(0) as f32;
        let high = points
            .iter()
            .map(|p| p.cumulative)
            .max()
            .unwrap_or(1)
            .max(1) as f32;
        let max_delta = points
            .iter()
            .map(|p| p.delta.abs())
            .max()
            .unwrap_or(1)
            .max(1) as f32;
        let y = |value: i32| 105.0 - (value as f32 - low) / (high - low) * 90.0;
        let x = |index: usize| {
            if points.len() <= 1 {
                300.0
            } else {
                12.0 + index as f32 * 576.0 / (points.len() - 1) as f32
            }
        };
        let mut shape =
            Shape::new().stroke(vec![map(0.0, 150.0), map(600.0, 150.0)], 1.0, t::edge());
        let mut series = Vec::with_capacity(points.len());
        for (i, p) in points.iter().enumerate() {
            let hh = p.delta.abs() as f32 / max_delta * 38.0;
            let [left, top] = map(x(i) - 9.0, if p.delta >= 0 { 150.0 - hh } else { 150.0 });
            shape = shape.rect(
                [left, top, 18.0 * scale, hh * scale],
                if p.delta >= 0 {
                    Color::srgb(GAIN_RGB)
                } else {
                    Color::srgb(LOSS_RGB)
                },
            );
            series.push(map(x(i), y(p.cumulative)));
        }
        if series.len() > 1 {
            shape = shape.stroke(series.clone(), 2.0 * scale, Color::srgb(TFT_ACCENT_RGB));
        }
        let r = 4.0 * scale;
        series.into_iter().fold(shape, |shape, [x, y]| {
            shape.rounded_rect(
                [x - r, y - r, r * 2.0, r * 2.0],
                r,
                Color::srgb(TFT_ACCENT_RGB),
            )
        })
    })
    .key("tft-rank-lp-series")
    .w_full()
    .h(192.0)
    .role("img")
    .label(format!("{} · {chart_label}", PROGRESSION[l]));
    panel()
        .key("tft-rank-progression")
        .w_full()
        .fill(Color::srgb(CHART_CARD_RGB))
        .child(
            row().h(37.0).px(12.0).w_full().center_y().child(
                text(PROGRESSION[l])
                    .role("heading")
                    .level(2)
                    .font(TextStyle::new(13.0, 650.0))
                    .color(t::primary()),
            ),
        )
        .child(el().h(1.0).w_full().fill(t::edge()))
        .child(
            col()
                .w_full()
                .px(12.0)
                .pt(10.0)
                .pb(12.0)
                .gap(12.0)
                .child(
                    row()
                        .gap(24.0)
                        .w_full()
                        .child(
                            row().role("group").center_y().gap(6.)
                                .label(format!("+{} LP · {}", stats.lp_won, ["Gained", "Gagnés", "획득"][l]))
                                .child(label(format!("+{} LP", stats.lp_won)).color(Color::srgb(GAIN_RGB)).a11y_hidden())
                                .child(label(["Gained", "Gagnés", "획득"][l]).color(Color::srgb(GAIN_RGB)).a11y_hidden()),
                        )
                        .child(
                            row().role("group").center_y().gap(6.)
                                .label(format!("−{} LP · {}", -stats.lp_lost, ["Lost", "Perdus", "손실"][l]))
                                .child(label(format!("−{} LP", -stats.lp_lost)).color(Color::srgb(LOSS_RGB)).a11y_hidden())
                                .child(label(["Lost", "Perdus", "손실"][l]).color(Color::srgb(LOSS_RGB)).a11y_hidden()),
                        ),
                )
                .child(canvas),
        )
}

fn profile(s: &Shell) -> El {
    let l = s.language;
    let state = &s.tft_profile;
    if let Some((index, game)) = state.selected.and_then(|i| MATCHES.get(i).map(|m| (i, m))) {
        let origin = if state.selected_from_recent {
            PLACEMENT_KEYS[index]
        } else {
            game.key
        };
        return col()
            .w_full()
            .gap(12.0)
            .child(
                row().child(
                    action("tft-back", RETURN[l])
                        .child(body(RETURN[l]))
                        .on_press(move |s: &mut Shell, tx: &mut Tx| {
                            s.tft_profile.selected = None;
                            s.tft_profile.inspected = None;
                            tx.scroll_into_view(origin);
                            tx.focus(origin, true);
                        }),
                ),
            )
            .child(heading(BOARD[l]))
            .child(game_card(s, index, game, false));
    }
    let stats = Summary::from(state.visible().map(|(_, game)| game));
    let layout = col()
        .w_full()
        .gap(16.0)
        .child(hero(s))
        .child(rank_chart(l))
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(heading(PERFORMANCE[l]))
                .child(el().grow(1.0))
                .child(
                    choice("tft-mode-solo", SOLO[l], state.mode == Mode::Solo)
                        .on_press(|s: &mut Shell| s.tft_profile.set_mode(Mode::Solo)),
                )
                .child(
                    choice("tft-mode-ranked", RANKED[l], state.mode == Mode::Ranked)
                        .on_press(|s: &mut Shell| s.tft_profile.set_mode(Mode::Ranked)),
                ),
        )
        .child(
            subdued(match l {
                1 => format!(
                    "{} parties analysées, {} placements enregistrés",
                    stats.count, stats.observed
                ),
                2 => format!(
                    "분석한 경기 {}, 기록된 순위 {}",
                    stats.count, stats.observed
                ),
                _ => format!(
                    "{} matches analyzed, {} recorded placements",
                    stats.count, stats.observed
                ),
            })
            .role("status")
            .key("tft-coverage"),
        );
    if stats.count == 0 {
        return layout.child(
            panel()
                .px(12.0)
                .py(10.0)
                .gap(8.0)
                .child(subdued(NO_MATCH[l]).role("status"))
                .child(
                    row().child(
                        action("tft-clear", CLEAR[l])
                            .child(body(CLEAR[l]))
                            .on_press(|s: &mut Shell| s.tft_profile.set_mode(Mode::Solo)),
                    ),
                ),
        );
    }
    let layout = layout
        .child(
            panel().child(
                row()
                    .w_full()
                    .child(metric(AVERAGE[l], display(stats.average(), l)))
                    .child(metric(
                        TOP[l],
                        percent(Summary::ratio(stats.top4, stats.observed), l),
                    ))
                    .child(metric(
                        FIRST_RATE[l],
                        percent(Summary::ratio(stats.first, stats.observed), l),
                    ))
                    .child(metric(
                        FIRST[l],
                        display((stats.observed > 0).then_some(f64::from(stats.first)), l),
                    )),
            ),
        )
        .child(heading(DISTRIBUTION[l]))
        .child(placements(l, &stats))
        .child(heading(HISTORY[l]));
    state.visible().fold(layout, |root, (index, game)| {
        root.child(game_card(s, index, game, true))
    })
}

pub(crate) fn view(s: &Shell) -> El {
    col()
        .key("tft-profile-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
        .child(profile(s))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tft_profile_choices_and_recent_placement_badges_keep_contrast() {
        let app=rune::App::new(rune::AppSpec::new("TFT contrast",(1100.,650.),
            Shell::default, |s,_| {
                col().gap(10.).fill(t::body()).w_full().h_full()
                    .child(row().gap(8.)
                        .child(choice("tft-contrast-solo",SOLO[s.language],true).on_press(|_:&mut Shell|{}))
                        .child(choice("tft-contrast-ranked",RANKED[s.language],false).on_press(|_:&mut Shell|{})))
                    .child(hero(s))
            }));
        let mut rt=app.headless_runtime((1100.,650.),rune::Env{system_dark:true,scale:1.});
        for language in 0..3 {
            rt.update(move |s,tx|{tx.instant();s.language=language;});
            rt.frame(0.);
            for key in ["tft-contrast-solo","tft-contrast-ranked","tft-recent-1","tft-recent-2","tft-recent-3"] {
                rt.pointer_move(1080.,635.);
                crate::preview_tests::assert_profile_button_contrast(&mut rt,key,t::body());
            }
        }
    }


    #[test]
    fn exact_fixture_reproduces_electron_rank_line_and_top_four_streak() {
        assert_eq!(recent_streak(&MATCHES), Some(2));
        assert_eq!(MATCHES.map(|m| m.placement), [Some(1), Some(3), Some(6)]);
        assert_eq!(
            rating_points(&MATCHES)
                .into_iter()
                .map(|p| (p.delta, p.cumulative))
                .collect::<Vec<_>>(),
            [(-21, -21), (33, 12), (33, 45)]
        );
        let placements_missing = [
            MATCHES[0],
            Match {
                placement: None,
                ..MATCHES[1]
            },
            MATCHES[2],
        ];
        assert_eq!(recent_streak(&placements_missing), Some(1));
        assert_eq!(recent_streak(&placements_missing[1..]), None);
    }

    #[test]
    fn source_fixture_has_three_distinct_recorded_placements() {
        let stats = Summary::from(MATCHES.iter());
        assert_eq!(
            (stats.count, stats.observed, stats.first, stats.top4),
            (3, 3, 1, 2)
        );
        assert_eq!(stats.positions, [1, 0, 1, 0, 0, 1, 0, 0]);
        assert_eq!((stats.lp_won, stats.lp_lost), (66, -21));
        assert_eq!(display(stats.average(), 1), "3,33");
        assert_eq!(
            percent(Summary::ratio(stats.top4, stats.observed), 1),
            "66,67 %"
        );
    }

    #[test]
    fn missing_placement_or_composition_is_not_invented() {
        let missing = Match {
            placement: None,
            lead: None,
            damage: Some(0),
            ..MATCHES[0]
        };
        let invalid = Match {
            placement: Some(0),
            ..missing
        };
        let stats = Summary::from([&missing, &invalid].into_iter());
        assert_eq!((stats.count, stats.observed), (2, 0));
        assert_eq!(stats.average(), None);
        assert!(missing.board().is_none());
        assert_eq!(missing.damage, Some(0));
    }

    #[test]
    fn sort_preserves_star_tier_cost_and_equipped_units() {
        let pieces = MATCHES[0].board().unwrap();
        assert_eq!((pieces[0].unit, pieces[0].stars), (Unit::Sentinel, 3));
        assert_eq!([pieces[1].unit, pieces[2].unit], [Unit::Bard, Unit::Fiora]);
        assert_eq!(pieces.iter().filter(|piece| piece.equipped).count(), 3);
        assert_eq!(MATCHES[1].board().unwrap()[0].unit, Unit::Briar);
    }

    #[test]
    fn selection_resets_when_mode_changes() {
        let mut state = State {
            selected: Some(1),
            inspected: Some((1, MATCHES[1].board().unwrap()[0])),
            ..State::default()
        };
        state.set_mode(Mode::Ranked);
        assert!(state.selected.is_none() && state.inspected.is_none());
        assert_eq!(
            state.visible().map(|(i, _)| i).collect::<Vec<_>>(),
            [0, 1, 2]
        );
    }
}
