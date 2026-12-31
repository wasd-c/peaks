//! Rune preview of the League account profile. Data comes from the Electron
//! browser demo (bridge.ts), never an active profile, client, or data source.

use crate::profile_art::{Batch, decode};
use crate::{Shell, action, body, panel, subdued, theme as t};
use rune::{El, Image, SurfaceFit, col, el, row, text, tok::type_};
use peaks_rune::native_profile_visuals::{Glyph,glyph};

type Lang = [&'static str; 3];
const OVERVIEW: Lang = ["Overview", "Aperçu", "개요"];
const GAMES: Lang = ["Matches", "Parties", "경기"];
const CHAMPIONS: Lang = ["Champions", "Champions", "챔피언"];
const CHAMPION: Lang = ["Champion", "Champion", "챔피언"];
const MODE: Lang = ["Game mode", "Mode de jeu", "게임 모드"];
const ALL_MODES: Lang = ["All modes", "Tous les modes", "모든 모드"];
const ALL_CHAMPIONS: Lang = ["All champions", "Tous les champions", "모든 챔피언"];
const RANKED: Lang = ["Ranked Solo", "Classé solo", "솔로 랭크"];
const WIN_RATE: Lang = ["Win rate", "Taux de victoire", "승률"];
const PARTICIPATION: Lang = [
    "Kill participation",
    "Participation aux éliminations",
    "킬 관여율",
];
const RECENT: Lang = ["Recent matches", "Parties récentes", "최근 경기"];
const TOP: Lang = ["Top champions", "Meilleurs champions", "주요 챔피언"];
const ALL: Lang = ["All matches", "Toutes les parties", "모든 경기"];
const ADVANCED: Lang = ["Advanced statistics", "Statistiques avancées", "고급 통계"];
const VICTORY: Lang = ["Victory", "Victoire", "승리"];
const DEFEAT: Lang = ["Defeat", "Défaite", "패배"];
const DURATION: Lang = ["Duration", "Durée", "경기 시간"];
const DAMAGE: Lang = ["Damage", "Dégâts", "피해량"];
const DAMAGE_MIN: Lang = ["Damage / min", "Dégâts / min", "분당 피해량"];
const VISION: Lang = ["Vision score", "Score de vision", "시야 점수"];
const GOLD: Lang = ["Average gold", "Or moyen", "평균 골드"];
const CLEAR: Lang = ["Clear filters", "Effacer les filtres", "필터 지우기"];
const EMPTY: Lang = [
    "No matches in this selection",
    "Aucune partie dans cette sélection",
    "선택한 경기가 없어요",
];
const EXPLAIN: Lang = [
    "Each metric uses available match details. — means unavailable.",
    "Chaque indicateur utilise les données disponibles. — signifie indisponible.",
    "각 지표는 이용 가능한 경기 정보를 사용합니다. —는 정보가 없음을 뜻합니다.",
];
const BACK: Lang = ["Back to profile", "Retour au profil", "프로필로 돌아가기"];
const VIEW_MATCH: Lang = ["View match", "Voir la partie", "경기 보기"];
const REPORT: Lang = [
    "Demo match overview",
    "Résumé de partie fictive",
    "데모 경기 개요",
];
const TIMES: [Lang; 2] = [
    ["3h ago", "Il y a 3 h", "3시간 전"],
    ["Yesterday", "Hier", "어제"],
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Champion {
    Ahri,
    Jinx,
}

impl Champion {
    fn label(self) -> &'static str {
        match self {
            Self::Ahri => "Ahri",
            Self::Jinx => "Jinx",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Tab {
    #[default]
    Overview,
    Matches,
    Champions,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Mode {
    #[default]
    All,
    RankedSolo,
}

#[derive(Clone, Copy)]
struct BoxScore {
    kills: u32,
    deaths: u32,
    assists: u32,
    cs: u32,
    damage: u32,
    gold: u32,
    vision: u32,
}

#[derive(Clone, Copy)]
struct Match {
    fixture_id: &'static str,
    age_hours: u16,
    key: &'static str,
    champion: Option<Champion>,
    mode: Mode,
    win: bool,
    ago: usize,
    seconds: Option<u32>,
    delta: i32,
    score: Option<BoxScore>,
}

const fn full(kills: u32, deaths: u32) -> Option<BoxScore> {
    Some(BoxScore {
        kills,
        deaths,
        assists: 9,
        cs: 224,
        damage: 28_460,
        gold: 14_800,
        vision: 26,
    })
}

const MATCHES: [Match; 3] = [
    Match {
        fixture_id: "lol-profile-0",
        age_hours: 3,
        key: "lol-match-2",
        champion: Some(Champion::Ahri),
        mode: Mode::RankedSolo,
        win: true,
        ago: 0,
        seconds: Some(1800),
        delta: 22,
        score: full(12, 4),
    },
    Match {
        fixture_id: "lol-profile-1",
        age_hours: 27,
        key: "lol-match-4",
        champion: Some(Champion::Ahri),
        mode: Mode::RankedSolo,
        win: true,
        ago: 1,
        seconds: Some(1920),
        delta: 22,
        score: full(10, 5),
    },
    Match {
        fixture_id: "lol-profile-2",
        age_hours: 51,
        key: "lol-match-5",
        champion: Some(Champion::Jinx),
        mode: Mode::RankedSolo,
        win: false,
        ago: 1,
        seconds: Some(2040),
        delta: -18,
        score: full(8, 6),
    },
];

#[derive(Default)]
pub(crate) struct State {
    art: Batch<Art>,
    tab: Tab,
    mode: Mode,
    champion: Option<Champion>,
    advanced: bool,
    selected: Option<usize>,
}

impl State {
    fn visible(&self) -> impl Iterator<Item = (usize, &'static Match)> + '_ {
        MATCHES.iter().enumerate().filter(|(_, game)| {
            (self.mode == Mode::All || game.mode == self.mode)
                && self
                    .champion
                    .is_none_or(|champion| game.champion == Some(champion))
        })
    }

    fn clear_filters(&mut self) {
        self.mode = Mode::All;
        self.champion = None;
        self.selected = None;
    }
}

#[derive(Default, Debug)]
struct Summary {
    count: u32,
    wins: u32,
    detailed: u32,
    lp_won: i32,
    lp_lost: i32,
    kills: u32,
    deaths: u32,
    assists: u32,
    seconds: u32,
    cs: u32,
    damage_per_time: u32,
    damage: u32,
    gold: u32,
    vision: u32,
}

impl Summary {
    fn from<'a>(games: impl Iterator<Item = &'a Match>) -> Self {
        let mut stats = Self::default();
        for game in games {
            stats.count += 1;
            stats.wins += u32::from(game.win);
            if game.delta > 0 {
                stats.lp_won += game.delta;
            } else {
                stats.lp_lost += game.delta;
            }
            if let Some(score) = game.score {
                stats.detailed += 1;
                stats.kills += score.kills;
                stats.deaths += score.deaths;
                stats.assists += score.assists;
                stats.damage += score.damage;
                stats.gold += score.gold;
                stats.vision += score.vision;
                if let Some(seconds) = game.seconds.filter(|&s| s > 0) {
                    stats.seconds += seconds;
                    stats.cs += score.cs;
                    stats.damage_per_time += score.damage;
                }
            }
        }
        stats
    }

    fn ratio(n: u32, d: u32) -> Option<f64> {
        (d > 0).then(|| f64::from(n) / f64::from(d))
    }
    fn win_rate(&self) -> Option<f64> {
        Self::ratio(self.wins * 100, self.count)
    }
    fn kda(&self) -> Option<f64> {
        (self.detailed > 0)
            .then(|| f64::from(self.kills + self.assists) / f64::from(self.deaths.max(1)))
    }
}

#[derive(Default)]
struct Art {
    ahri: Option<Image>,
    jinx: Option<Image>,
    rank: Option<Image>,
    hero: Option<Image>,
}
pub(crate) fn start_art(s: &mut Shell) {
    Batch::request(
        s,
        |s| &mut s.lol_profile.art,
        || {
            let [ahri, jinx, rank] = decode([
                (
                    peaks_rune::native_portrait_catalog::square_champion_bytes("Ahri").expect("bundled Ahri icon"),
                    32.0,
                ),
                (
                    peaks_rune::native_portrait_catalog::square_champion_bytes("Jinx").expect("bundled Jinx icon"),
                    32.0,
                ),
                (
                    peaks_rune::native_rank_art::RankArt::LeagueDiamond.bytes(),
                    56.0,
                ),
            ]);
            Art {
                ahri,
                jinx,
                rank,
                hero: league_hero_image(),
            }
        },
    );
}

fn picture(state: &State, champion: Option<Champion>, rank: bool, side: f32) -> El {
    let art = &state.art.images;
    let icon = if rank {
        art.rank.as_ref()
    } else {
        match champion {
            Some(Champion::Ahri) => art.ahri.as_ref(),
            Some(Champion::Jinx) => art.jinx.as_ref(),
            None => None,
        }
    };
    let tile = el()
        .size(side, side)
        .radius(t::step(2.0))
        .fill(t::card())
        .center();
    match icon {
        Some(image) => tile
            .pixels_fit(image.pixels(), SurfaceFit::Fit)
            .a11y_hidden(),
        None => tile
            .child(subdued(if rank { "IV" } else { "-" }))
            .a11y_hidden(),
    }
}

const HERO_BG: u32 = 0x0c1820;
const CHART_BG: u32 = 0x0f1e26;
const CHART_EDGE: u32 = 0x233037;
const ACCENT: u32 = 0xd4bb7c;
const GAIN: u32 = 0xbbf7d0;
const LOSS: u32 = 0xfecaca;
const RANK_TITLE: Lang = ["Current rating", "Rang actuel", "현재 랭크"];
const TOP_TITLE: Lang = ["Most played", "Le plus joué", "가장 많이 플레이"];
const RANK_VALUE: Lang = ["Diamond IV", "Diamant IV", "다이아몬드 IV"];
const PROGRESSION: Lang = ["Rank progression", "Évolution du classement", "랭크 변화"];
const GAINED: Lang = ["Gained", "Gagnés", "획득"];
const LOST: Lang = ["Lost", "Perdus", "손실"];
const MAP: Lang = ["Summoner's Rift", "Faille de l'invocateur", "소환사의 협곡"];
const META_LABELS: [Lang; 3] = [
    ["Region", "Région", "지역"],
    ["Level", "Niveau", "레벨"],
    ["Loaded matches", "Parties chargées", "불러온 경기"],
];
const RATING: u32 = 62;
const LEVEL: u32 = 284;
const HERO_W: u32 = 960;
const HERO_H: u32 = 220;

fn league_hero_image() -> Option<Image> {
    use std::sync::Arc;
    let cache = rune::ImageCache::new(Arc::new(|| {}));
    let splash = cache.load_scaled(
        peaks_rune::native_preview_art::PreviewArt::LeagueAhriSplash.bytes(),
        1100.0,
        1.0,
    );
    splash.wait().ok()?;
    let pixels = splash.with_mip(0, hero_pixels)?;
    let result = cache.rgba(HERO_W, HERO_H, pixels);
    result.wait().ok()?;
    Some(result)
}

fn hero_pixels(w: u32, h: u32, source: &[u8]) -> Vec<u8> {
    // Crop/opacity are from the game's desktop ProfileHero CSS. This is the
    // versioned base splash, not a capture of Electron or a player profile.
    let mut result = Vec::with_capacity((HERO_W * HERO_H * 4) as usize);
    let toward = |original: f32, base: f32, alpha: f32| {
        (original * alpha + base * (1.0 - alpha)).round() as u8
    };
    let base = [12.0, 24.0, 32.0];
    let art_left = HERO_W as f32 * 0.40;
    let art_w = HERO_W as f32 - art_left;
    let zoom = (art_w / w as f32).max(HERO_H as f32 / h as f32);
    let x_edge = (w as f32 - art_w / zoom).max(0.0) * 0.5;
    let fetch = |x: usize, y: usize, c: usize| source[(y * w as usize + x) * 4 + c] as f32;
    for y in 0..HERO_H {
        let v = (y as f32 + 0.5) / HERO_H as f32;
        let sy = ((y as f32 + 0.5) / zoom - 0.5).clamp(0.0, (h - 1) as f32);
        let iy = sy.floor() as usize;
        let dy = sy.fract();
        let iy1 = (iy + 1).min(h as usize - 1);
        let bottom = ((1.0 - v) / 0.70).clamp(0.0, 1.0);
        for x in 0..HERO_W {
            if (x as f32) < art_left {
                result.extend([12, 24, 32, 255]);
                continue;
            }
            let u = (x as f32 + 0.5) / HERO_W as f32;
            let art_fraction = (x as f32 + 0.5 - art_left) / art_w;
            let horizontal = 0.15 + (u - 0.38).max(0.0) / 0.62 * 0.85;
            let mask = (art_fraction / 0.70).clamp(0.0, 1.0);
            let alpha = 0.72 * bottom * horizontal * mask;
            let sx = (x_edge + (x as f32 + 0.5 - art_left) / zoom - 0.5).clamp(0.0, (w - 1) as f32);
            let ix = sx.floor() as usize;
            let dx = sx.fract();
            let ix1 = (ix + 1).min(w as usize - 1);
            for (channel, bg) in base.into_iter().enumerate() {
                let top = fetch(ix, iy, channel) * (1.0 - dx) + fetch(ix1, iy, channel) * dx;
                let down = fetch(ix, iy1, channel) * (1.0 - dx) + fetch(ix1, iy1, channel) * dx;
                result.push(toward(top * (1.0 - dy) + down * dy, bg, alpha));
            }
            result.push(255);
        }
    }
    result
}

fn favorite_champion() -> Option<(Champion, usize)> {
    // The static owned fixture is already newest first; on a tie, Electron
    // keeps the champion that appeared most recently.
    let mut counts: Vec<(Champion, usize)> = Vec::new();
    for champion in MATCHES.iter().filter_map(|m| m.champion) {
        if let Some((_, n)) = counts.iter_mut().find(|(k, _)| *k == champion) {
            *n += 1;
        } else {
            counts.push((champion, 1));
        }
    }
    counts
        .into_iter()
        .reduce(|first, second| if second.1 > first.1 { second } else { first })
}

fn title_text(label: impl Into<String>, size: f32, weight: f32, color: u32) -> El {
    text(label.into())
        .font(rune::tok::TextStyle::new(size, weight))
        .color(rune::Color::srgb(color))
}

fn hero_meta(index: usize, value: String, l: usize) -> El {
    use rune::Color;
    let symbol=[Glyph::Region,Glyph::Star,Glyph::Swords][index];
    row()
        .key(["lol-region", "lol-level", "lol-loaded-matches"][index])
        .role("group")
        .label(format!("{} {value}", META_LABELS[index][l]))
        .h(22.0)
        .center_y()
        .radius(8.0)
        .px(8.0)
        .gap(8.0)
        .fill(Color::srgb(0x2a2a2d))
        .child(glyph(symbol,12.,Color::srgb(0xece8e1)))
        .child(title_text(value, 12.0, 500.0, 0xf0f1f3).a11y_hidden())
}

fn hero(state: &State, l: usize) -> El {
    let mut frame = col()
        .key("lol-hero")
        .w_full()
        .h(220.0)
        .min_h(220.0)
        .px(24.0)
        .py(24.0)
        .gap(20.0)
        .clip_rounded(18.0)
        .border(1.0, rune::Color::srgb(0x292a2c))
        .fill(rune::Color::srgb(HERO_BG));
    if let Some(splash) = &state.art.images.hero {
        // The image and typography remain separate; no screenshot is an asset.
        frame = frame.pixels(splash.pixels());
    }
    let mut badge = el().key("lol-rank-emblem").size(64.0, 64.0);
    if let Some(image) = &state.art.images.rank {
        badge = badge.pixels_fit(image.pixels(), SurfaceFit::Fit);
    }
    let rank = col()
        .key("lol-current-rank")
        .gap(8.0)
        .child(title_text(RANK_TITLE[l], 14.0, 430.0, 0x82919c))
        .child(
            row()
                .center_y()
                .gap(4.0)
                .child(title_text(RANK_VALUE[l], 23.0, 470.0, 0xf0f1f3))
                .child(title_text(format!("{RATING} LP"), 13.0, 430.0, 0x82919c)),
        );
    let mut facts = row().key("lol-hero-facts").gap(32.0).center_y().child(
        row()
            .key("lol-hero-rank")
            .gap(12.0)
            .center_y()
            .child(badge.a11y_hidden())
            .child(rank),
    );
    if let Some((favorite, count)) = favorite_champion() {
        facts = facts.child(
            col()
                .key("lol-most-played")
                .items_start()
                .gap(8.0)
                .child(title_text(TOP_TITLE[l], 14.0, 430.0, 0x82919c))
                .child(
                    row()
                        .center_y()
                        .gap(4.0)
                        .child(title_text(favorite.label(), 23.0, 470.0, 0xf0f1f3))
                        .child(title_text(format!("× {count}"), 13.0, 430.0, 0x82919c)),
                ),
        );
    }
    frame
        .child(
            row()
                .key("lol-hero-meta")
                .gap(8.0)
                .child(hero_meta(0, "EUW".into(), l))
                .child(hero_meta(1, LEVEL.to_string(), l))
                .child(hero_meta(2, MATCHES.len().to_string(), l)),
        )
        .child(facts)
        .child(
            el().key("lol-hero-outline")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .radius(18.0)
                .border(1.0, rune::Color::srgb(0x292a2c))
                .a11y_hidden(),
        )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RankPoint {
    id: &'static str,
    age_hours: u16,
    delta: i32,
    cumulative: i32,
}

fn rank_series(games: &[Match]) -> Vec<RankPoint> {
    let mut games: Vec<&Match> = games.iter().collect();
    games.sort_by_key(|game| std::cmp::Reverse(game.age_hours));
    let mut cumulative = 0;
    games
        .into_iter()
        .map(|game| {
            cumulative += game.delta;
            RankPoint {
                id: game.fixture_id,
                age_hours: game.age_hours,
                delta: game.delta,
                cumulative,
            }
        })
        .collect()
}

fn axis_label(point: RankPoint, l: usize) -> String {
    // Reference 12 captured the newest demo sample on 17 Dec 2026 at
    // 02:40 local. The bridge spaces the other samples exactly 24h apart.
    // These are dates of a frozen fixture, never today/host time or a Riot timestamp.
    let day = 17 - i32::from(point.age_hours.saturating_sub(3)) / 24;
    match l {
        1 => format!("{day} déc. 2026, 02:40"),
        2 => format!("2026. 12. {day}. 오전 2:40"),
        _ => format!("Dec {day}, 2026, 2:40 AM"),
    }
}

fn rank_chart(l: usize) -> El {
    use rune::{Color, LineCap, Shape, canvas_with};
    // Keep this aggregate independent from the stats panel filters, as on
    // AccountScreen. All three measured rewards contribute; no imagined games.
    let rows = rank_series(&MATCHES);
    let total = Summary::from(MATCHES.iter());
    let first = rows.first().map_or_else(String::new, |&p| axis_label(p, l));
    let last = rows.last().map_or_else(String::new, |&p| axis_label(p, l));
    let accessible = rows
        .iter()
        .map(|p| format!("{} · {} · {:+} LP", axis_label(*p, l), MAP[l], p.delta))
        .collect::<Vec<_>>()
        .join("; ");
    let plot = canvas_with(move |[w, h], _| {
        let scale = (w / 600.0).min(h / 200.0);
        let sx = |x: f32| (w - 600.0 * scale) * 0.5 + x * scale;
        let sy = |y: f32| (h - 200.0 * scale) * 0.5 + y * scale;
        let lo = rows.iter().map(|p| p.cumulative).min().unwrap_or(0).min(0);
        let hi = rows.iter().map(|p| p.cumulative).max().unwrap_or(1).max(1);
        let max_change = rows.iter().map(|p| p.delta.abs()).max().unwrap_or(1).max(1);
        let x = |i: usize| {
            if rows.len() > 1 {
                12.0 + i as f32 * 576.0 / (rows.len() - 1) as f32
            } else {
                300.0
            }
        };
        let y = |point: &RankPoint| {
            105.0 - (point.cumulative - lo) as f32 / (hi - lo).max(1) as f32 * 90.0
        };
        let shape = Shape::new().line(
            [sx(0.0), sy(150.0)],
            [sx(600.0), sy(150.0)],
            scale,
            LineCap::Round,
            Color::srgb(CHART_EDGE),
        );
        let shape = if rows.len() > 1 {
            shape.stroke(
                rows.iter()
                    .enumerate()
                    .map(|(i, p)| [sx(x(i)), sy(y(p))])
                    .collect::<Vec<_>>(),
                2.0 * scale,
                Color::srgb(ACCENT),
            )
        } else {
            shape
        };
        rows.iter().enumerate().fold(shape, |out, (i, p)| {
            let change = p.delta.abs() as f32 / max_change as f32 * 38.0;
            let width = (480.0 / (rows.len() as f32)).min(18.0);
            let bar_y = 150.0 - if p.delta > 0 { change } else { 0.0 };
            let bar_color = if p.delta >= 0 { GAIN } else { LOSS };
            out.rounded_rect(
                [
                    sx(x(i) - width / 2.0),
                    sy(bar_y),
                    width * scale,
                    change * scale,
                ],
                0.0,
                Color::srgb(bar_color),
            )
            .rounded_rect(
                [sx(x(i) - 4.0), sy(y(p) - 4.0), 8.0 * scale, 8.0 * scale],
                4.0 * scale,
                Color::srgb(ACCENT),
            )
        })
    })
    .key("lol-rank-chart-plot")
    .role("image")
    .label(format!("{} · {}", PROGRESSION[l], accessible))
    .w_full()
    .h(192.0);
    col()
        .key("lol-rank-history")
        .w_full()
        .clip_rounded(18.0)
        .border(1.0, Color::srgb(CHART_EDGE))
        .fill(Color::srgb(CHART_BG))
        .child(
            row()
                .key("lol-rank-chart-title")
                .w_full()
                .h(37.0)
                .px(12.0)
                .center_y()
                .child(
                    title_text(PROGRESSION[l], 13.0, 650.0, 0xf0f1f3)
                        .role("heading")
                        .level(3),
                ),
        )
        .child(
            el().key("lol-rank-chart-separator")
                .w_full()
                .h(1.0)
                .fill(Color::srgb(CHART_EDGE)),
        )
        .child(
            col()
                .key("lol-rank-chart-body")
                .w_full()
                .px(12.0)
                .py(12.0)
                .gap(16.0)
                .child(
                    row()
                        .key("lol-rank-chart-legend")
                        .w_full()
                        .h(14.0)
                        .gap(24.0)
                        .center_y()
                        .child(
                            row().key("lol-lp-gained").role("group").center_y().gap(6.)
                                .label(format!("{:+} LP · {}", total.lp_won, GAINED[l]))
                                .child(title_text(format!("{:+} LP", total.lp_won),12.,470.,GAIN).a11y_hidden())
                                .child(title_text(GAINED[l],12.,470.,GAIN).a11y_hidden()),
                        )
                        .child(
                            row().key("lol-lp-lost").role("group").center_y().gap(6.)
                                .label(format!("−{} LP · {}", total.lp_lost.abs(), LOST[l]))
                                .child(title_text(format!("−{} LP", total.lp_lost.abs()),12.,470.,LOSS).a11y_hidden())
                                .child(title_text(LOST[l],12.,470.,LOSS).a11y_hidden()),
                        ),
                )
                .child(
                    col()
                        .key("lol-rank-plot-inset")
                        .w_full()
                        .pt(3.0)
                        .child(plot),
                )
                .child(
                    row()
                        .key("lol-rank-chart-dates")
                        .w_full()
                        .justify_between()
                        .child(
                            title_text(first, 10.0, 450.0, 0xb7bdca)
                                .key("lol-rank-chart-first-date"),
                        )
                        .child(
                            title_text(last, 10.0, 450.0, 0xb7bdca).key("lol-rank-chart-last-date"),
                        ),
                ),
        )
}

fn display(value: Option<f64>, decimals: usize, language: usize) -> String {
    value.map_or_else(
        || "—".into(),
        |number| {
            let formatted = format!("{number:.decimals$}");
            let Some((whole, raw_fraction)) = formatted.split_once('.') else {
                return formatted;
            };
            let fraction = raw_fraction.trim_end_matches('0');
            if fraction.is_empty() {
                return whole.to_owned();
            }
            format!("{whole}{}{fraction}", if language == 1 { ',' } else { '.' })
        },
    )
}

fn stat(value: Option<u32>) -> String {
    value.map_or_else(|| "—".into(), |n| n.to_string())
}

fn percent(value: Option<f64>, language: usize) -> String {
    value.map_or_else(
        || "—".into(),
        |number| {
            format!(
                "{}{}",
                display(Some(number), 1, language),
                if language == 1 { " %" } else { "%" }
            )
        },
    )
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
        .gap(t::step(1.0))
        .px(t::step(3.0))
        .py(t::step(3.0))
        .child(subdued(label))
        .child(text(value.into()).font(type_::TITLE).color(t::primary()))
}

fn result(game: &Match, l: usize) -> El {
    let label = if game.win { VICTORY[l] } else { DEFEAT[l] };
    let color = if game.win { 0x86d8ae } else { 0xfaadae };
    text(label)
        .font(type_::LABEL)
        .color(rune::Color::srgb(color))
}

fn history(state: &State, l: usize, games: impl Iterator<Item = (usize, &'static Match)>) -> El {
    games.fold(
        panel().role("list").label(GAMES[l]),
        |table, (index, game)| {
            let score = game.score;
            let kda = score.map_or_else(
                || "—".into(),
                |s| format!("{} / {} / {}", s.kills, s.deaths, s.assists),
            );
            let duration = game
                .seconds
                .map_or_else(|| "—".into(), |s| format!("{} min", s / 60));
            let name = game.champion.map_or(CHAMPION[l], Champion::label);
            table.child(
                row()
                    .role("listitem")
                    .w_full()
                    .h(t::step(15.0))
                    .px(t::step(3.0))
                    .gap(t::step(2.0))
                    .center_y()
                    .child(picture(state, game.champion, false, t::step(8.0)))
                    .child(
                        col()
                            .grow(2.0)
                            .child(body(name))
                            .child(row().gap(6.).center_y()
                                .child(subdued(TIMES[game.ago][l]))
                                .child(subdued(RANKED[l]))),
                    )
                    .child(
                        col()
                            .grow(1.0)
                            .child(result(game, l))
                            .child(subdued(format!("{:+} LP", game.delta))),
                    )
                    .child(col().grow(1.0).child(subdued("K / D / A")).child(body(kda)))
                    .child(
                        col()
                            .grow(1.0)
                            .child(subdued("CS"))
                            .child(body(stat(score.map(|s| s.cs)))),
                    )
                    .child(
                        col()
                            .grow(1.0)
                            .child(subdued(DAMAGE[l]))
                            .child(body(stat(score.map(|s| s.damage)))),
                    )
                    .child(
                        col()
                            .grow(1.0)
                            .child(subdued(VISION[l]))
                            .child(body(stat(score.map(|s| s.vision)))),
                    )
                    .child(
                        col()
                            .grow(1.0)
                            .child(subdued(DURATION[l]))
                            .child(body(duration)),
                    )
                    .child(
                        action(game.key, VIEW_MATCH[l])
                            .label(format!(
                                "{}: {name} · {}",
                                VIEW_MATCH[l], TIMES[game.ago][l]
                            ))
                            .child(body("↗"))
                            .on_press(move |s: &mut Shell, tx: &mut rune::Tx| {
                                s.lol_profile.selected = Some(index);
                                tx.focus("lol-back", true);
                            }),
                    ),
            )
        },
    )
}

fn champions(l: usize, state: &State) -> El {
    let mut rows = [Champion::Ahri, Champion::Jinx].map(|champion| {
        (
            champion,
            Summary::from(
                state
                    .visible()
                    .map(|(_, m)| m)
                    .filter(|m| m.champion == Some(champion)),
            ),
        )
    });
    rows.sort_by_key(|(_, stats)| std::cmp::Reverse(stats.count));
    rows.into_iter().filter(|(_, s)| s.count > 0).fold(
        panel().role("list").label(CHAMPIONS[l]),
        |table, (champion, stats)| {
            table.child(
                row()
                    .role("listitem")
                    .w_full()
                    .h(t::step(12.0))
                    .px(t::step(3.0))
                    .gap(t::step(2.0))
                    .center_y()
                    .child(picture(state, Some(champion), false, t::step(7.0)))
                    .child(col().grow(2.0).child(body(champion.label())))
                    .child(
                        col()
                            .grow(1.0)
                            .child(subdued(GAMES[l]))
                            .child(body(stats.count.to_string())),
                    )
                    .child(
                        col()
                            .grow(1.0)
                            .child(subdued(WIN_RATE[l]))
                            .child(body(percent(stats.win_rate(), l))),
                    )
                    .child(col().grow(1.0).child(subdued("KDA")).child(body(display(
                        stats.kda(),
                        2,
                        l,
                    ))))
                    .child(
                        col()
                            .grow(1.0)
                            .child(subdued("CS / min"))
                            .child(body(display(
                                Summary::ratio(stats.cs * 60, stats.seconds),
                                1,
                                l,
                            ))),
                    )
                    .child(
                        col()
                            .grow(1.0)
                            .child(subdued(DAMAGE_MIN[l]))
                            .child(body(display(
                                Summary::ratio(stats.damage_per_time * 60, stats.seconds),
                                0,
                                l,
                            ))),
                    ),
            )
        },
    )
}

fn detail(state: &State, l: usize, game: &'static Match) -> El {
    let score = game.score;
    col()
        .w_full()
        .gap(t::step(3.0))
        .child(
            row().child(action("lol-back", BACK[l]).child(body(BACK[l])).on_press(
                move |s: &mut Shell, tx: &mut rune::Tx| {
                    s.lol_profile.selected = None;
                    tx.focus(game.key, true);
                },
            )),
        )
        .child(
            panel()
                .px(t::step(4.0))
                .py(t::step(4.0))
                .gap(t::step(2.0))
                .child(heading(REPORT[l]))
                .child(
                    row()
                        .gap(t::step(2.0))
                        .center_y()
                        .child(picture(state, game.champion, false, t::step(10.0)))
                        .child(
                            col()
                                .grow(1.0)
                                .child(body(game.champion.map_or(CHAMPION[l], Champion::label)))
                                .child(row().gap(6.).center_y()
                                    .child(subdued(RANKED[l]))
                                    .child(subdued(TIMES[game.ago][l]))),
                        )
                        .child(result(game, l))
                        .child(body(format!("{:+} LP", game.delta))),
                )
                .child(
                    row()
                        .child(metric(
                            "K / D / A",
                            score.map_or_else(
                                || "—".into(),
                                |s| format!("{} / {} / {}", s.kills, s.deaths, s.assists),
                            ),
                        ))
                        .child(metric("CS", stat(score.map(|s| s.cs))))
                        .child(metric(DAMAGE[l], stat(score.map(|s| s.damage))))
                        .child(metric(VISION[l], stat(score.map(|s| s.vision)))),
                ),
        )
}

pub(crate) fn view(s: &Shell) -> El {
    col()
        .key("lol-profile-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
        .child(profile(s))
}

fn profile(s: &Shell) -> El {
    let l = s.language;
    let state = &s.lol_profile;
    if let Some(game) = state.selected.and_then(|i| MATCHES.get(i)) {
        return detail(state, l, game);
    }
    let stats = Summary::from(state.visible().map(|(_, m)| m));
    let champion_names = [
        (None, "lol-champion-all", ALL_CHAMPIONS[l]),
        (Some(Champion::Ahri), "lol-champion-ahri", "Ahri"),
        (Some(Champion::Jinx), "lol-champion-jinx", "Jinx"),
    ];
    let tabs = [
        (Tab::Overview, "lol-overview", OVERVIEW[l]),
        (Tab::Matches, "lol-matches", GAMES[l]),
        (Tab::Champions, "lol-champions", CHAMPIONS[l]),
    ];
    let mut layout = col()
        .key("league-fixture-own-aureline")
        .w_full()
        .gap(16.0)
        .child(hero(state, l))
        .child(rank_chart(l))
        .child(tabs.into_iter().fold(
            row().key("lol-profile-tabs").gap(t::step(2.0)),
            |bar, (tab, key, label)| {
                bar.child(
                    choice(key, label, tab == state.tab)
                        .on_press(move |s: &mut Shell| s.lol_profile.tab = tab),
                )
            },
        ))
        .child(
            row()
                .w_full()
                .gap(t::step(3.0))
                .center_y()
                .child(
                    col()
                        .grow(1.0)
                        .gap(t::step(1.0))
                        .child(subdued(MODE[l]))
                        .child(
                            row()
                                .gap(t::step(2.0))
                                .child(
                                    choice("lol-mode-all", ALL_MODES[l], state.mode == Mode::All)
                                        .on_press(|s: &mut Shell| s.lol_profile.mode = Mode::All),
                                )
                                .child(
                                    choice(
                                        "lol-mode-ranked",
                                        RANKED[l],
                                        state.mode == Mode::RankedSolo,
                                    )
                                    .on_press(
                                        |s: &mut Shell| s.lol_profile.mode = Mode::RankedSolo,
                                    ),
                                ),
                        ),
                )
                .child(
                    col()
                        .grow(1.0)
                        .gap(t::step(1.0))
                        .child(subdued(CHAMPION[l]))
                        .child(champion_names.into_iter().fold(
                            row().gap(t::step(2.0)),
                            |bar, (champion, key, label)| {
                                bar.child(choice(key, label, champion == state.champion).on_press(
                                    move |s: &mut Shell| s.lol_profile.champion = champion,
                                ))
                            },
                        )),
                ),
        )
        .child(
            subdued(format!(
                "{}: {} / {}",
                [
                    "Detailed statistics",
                    "Statistiques détaillées",
                    "상세 통계"
                ][l],
                stats.detailed,
                stats.count
            ))
            .role("status")
            .key("lol-coverage"),
        );
    if stats.count == 0 {
        return layout.child(
            panel()
                .px(t::step(3.0))
                .py(t::step(3.0))
                .gap(t::step(2.0))
                .child(subdued(EMPTY[l]).role("status").key("lol-empty"))
                .child(
                    row().child(
                        action("lol-clear", CLEAR[l])
                            .child(body(CLEAR[l]))
                            .on_press(|s: &mut Shell| s.lol_profile.clear_filters()),
                    ),
                ),
        );
    }
    layout = layout.child(subdued(EXPLAIN[l]));
    match state.tab {
        Tab::Matches => layout.child(history(state, l, state.visible())),
        Tab::Champions => layout.child(champions(l, state)),
        Tab::Overview => {
            layout =
                layout
                    .child(
                        panel().child(
                            row()
                                .w_full()
                                .child(metric(WIN_RATE[l], percent(stats.win_rate(), l)))
                                .child(metric("KDA", display(stats.kda(), 2, l)))
                                .child(metric(
                                    "CS / min",
                                    display(Summary::ratio(stats.cs * 60, stats.seconds), 1, l),
                                ))
                                // Only a local player is present in the demo; team kill samples are unavailable.
                                .child(
                                    metric(PARTICIPATION[l], "—")
                                        .key("lol-kpi-participation")
                                        .role("group")
                                        .label(format!(
                                            "{} : {}",
                                            PARTICIPATION[l],
                                            ["unavailable", "indisponible", "데이터 없음"][l]
                                        )),
                                ),
                        ),
                    )
                    .child(
                        row()
                            .w_full()
                            .center_y()
                            .child(heading(RECENT[l]))
                            .child(el().grow(1.0))
                            .child(
                                action("lol-all-matches", ALL[l])
                                    .child(body(ALL[l]))
                                    .on_press(|s: &mut Shell| s.lol_profile.tab = Tab::Matches),
                            ),
                    )
                    .child(history(state, l, state.visible().take(5)))
                    .child(row().child(
                        choice("lol-advanced", ADVANCED[l], state.advanced).on_press(
                            |s: &mut Shell| s.lol_profile.advanced = !s.lol_profile.advanced,
                        ),
                    ));
            if state.advanced {
                layout = layout.child(
                    panel().child(
                        row()
                            .w_full()
                            .child(metric(
                                DAMAGE_MIN[l],
                                display(
                                    Summary::ratio(stats.damage_per_time * 60, stats.seconds),
                                    0,
                                    l,
                                ),
                            ))
                            .child(metric(
                                DAMAGE[l],
                                display(Summary::ratio(stats.damage, stats.detailed), 0, l),
                            ))
                            .child(metric(
                                GOLD[l],
                                display(Summary::ratio(stats.gold, stats.detailed), 0, l),
                            ))
                            .child(metric(
                                VISION[l],
                                display(Summary::ratio(stats.vision, stats.detailed), 1, l),
                            ))
                            .child(metric(
                                "K / D / A",
                                format!(
                                    "{} / {} / {}",
                                    stat((stats.detailed > 0).then_some(stats.kills)),
                                    stat((stats.detailed > 0).then_some(stats.deaths)),
                                    stat((stats.detailed > 0).then_some(stats.assists))
                                ),
                            )),
                    ),
                );
            }
            layout.child(heading(TOP[l])).child(champions(l, state))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn league_profile_choices_keep_contrast_on_hover_and_press() {
        let app=rune::App::new(rune::AppSpec::new("LoL contrast",(1100.,360.),
            Shell::default, |s,_| {
                row().gap(10.).fill(t::body()).w_full().h_full()
                    .child(choice("league-contrast-all",ALL_MODES[s.language],true).on_press(|_:&mut Shell|{}))
                    .child(choice("league-contrast-other",RANKED[s.language],false).on_press(|_:&mut Shell|{}))
            }));
        let mut rt=app.headless_runtime((1100.,360.),rune::Env {system_dark:true,scale:1.});
        for language in 0..3 {
            rt.update(move |s,tx| {tx.instant();s.language=language;});
            rt.frame(0.);
            rt.pointer_move(1080.,350.);
            crate::preview_tests::assert_profile_button_contrast(&mut rt,"league-contrast-all",t::body());
            crate::preview_tests::assert_profile_button_contrast(&mut rt,"league-contrast-other",t::body());
        }
    }


    #[test]
    fn fixture_curve_uses_chronological_rewards_not_current_rank_or_filtered_rows() {
        let rows = rank_series(&[MATCHES[1], MATCHES[2], MATCHES[0]]);
        assert_eq!(
            rows.iter()
                .map(|p| (p.id, p.age_hours, p.delta, p.cumulative))
                .collect::<Vec<_>>(),
            [
                ("lol-profile-2", 51, -18, -18),
                ("lol-profile-1", 27, 22, 4),
                ("lol-profile-0", 3, 22, 26)
            ]
        );
        assert_eq!(axis_label(rows[0], 1), "15 déc. 2026, 02:40");
        assert_eq!(axis_label(rows[2], 1), "17 déc. 2026, 02:40");
        assert_eq!(favorite_champion(), Some((Champion::Ahri, 2)));
    }

    #[test]
    fn original_art_is_composed_on_league_base_without_data_inputs() {
        let hero = hero_pixels(2, 2, &[255; 16]);
        assert_eq!(hero.len(), (HERO_W * HERO_H * 4) as usize);
        assert_eq!(&hero[..4], &[12, 24, 32, 255]);
        assert!(hero[(HERO_W as usize - 1) * 4] > 12);
    }

    #[test]
    fn partial_history_contributes_outcomes_not_zero_stats() {
        let summary = Summary::from(MATCHES.iter());
        assert_eq!((summary.count, summary.detailed, summary.wins), (3, 3, 2));
        assert_eq!((summary.lp_won, summary.lp_lost), (44, -18));
        assert_eq!(percent(summary.win_rate(), 1), "66,7 %");
        assert_eq!(summary.kda(), Some(3.8));
        assert_eq!(Summary::ratio(summary.cs * 60, summary.seconds), Some(7.0));
        let partial = Match {
            score: None,
            seconds: None,
            ..MATCHES[0]
        };
        let partial = Summary::from(std::iter::once(&partial));
        assert_eq!((partial.count, partial.detailed, partial.wins), (1, 0, 1));
        assert_eq!(partial.kda(), None);
        assert_eq!(Summary::ratio(0, 0), None);
    }

    #[test]
    fn filters_use_match_not_list_indices_and_reset() {
        let mut state = State {
            mode: Mode::RankedSolo,
            champion: Some(Champion::Jinx),
            ..State::default()
        };
        assert_eq!(state.visible().map(|(i, _)| i).collect::<Vec<_>>(), [2]);
        assert_eq!(
            Summary::from(state.visible().map(|(_, game)| game)).win_rate(),
            Some(0.0)
        );
        state.champion = Some(Champion::Ahri);
        assert_eq!(state.visible().map(|(i, _)| i).collect::<Vec<_>>(), [0, 1]);
        state.clear_filters();
        assert_eq!(state.visible().count(), 3);
    }

    #[test]
    fn unavailable_and_zero_are_distinct_and_numbers_are_localized() {
        assert_eq!(display(None, 1, 1), "—");
        assert_eq!(percent(Some(0.0), 1), "0 %");
        assert_eq!(display(Some(3.8), 2, 1), "3,8");
        assert_eq!(display(Some(3.8), 2, 2), "3.8");
    }
}
