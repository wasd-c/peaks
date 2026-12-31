//! Match-list leaf for the owned A fixture (Electron reference 09).
//! The caller owns the account phase, shell header, scroll area and navigation.

const NOW_DAY: i64 = 20_804; // 2026-12-17 in the reference's synthetic wall clock.
const DAY_MS: i64 = 86_400_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Game {
    Valorant,
    League,
    Tft,
}
impl Game {
    fn wire(self) -> &'static str {
        match self {
            Self::Valorant => "VALORANT",
            Self::League => "League of Legends",
            Self::Tft => "Teamfight Tactics",
        }
    }

    fn unit(self) -> &'static str {
        if self == Self::Valorant { "RR" } else { "LP" }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    // All three mock rows carry the same owned Omen/team evidence (13:8,
    // 24/13/6, 6678/21 ACS); not the conflicting top-level summary.
    Valorant {
        map: usize,
    },
    League {
        champion: usize,
        kda: [u8; 3],
        cs: u16,
        vision: u8,
        victory: bool,
    },
    Tft {
        place: u8,
        level: u8,
        damage: u8,
    },
}
impl Line {
    fn game(self) -> Game {
        match self {
            Self::Valorant { .. } => Game::Valorant,
            Self::League { .. } => Game::League,
            Self::Tft { .. } => Game::Tft,
        }
    }
}

struct Evidence {
    id: &'static str,
    line: Line,
    change: i16,
    explicit_duration: Option<&'static str>,
}

const EVIDENCE: [Evidence; 9] = [
    Evidence {
        id: "v-1",
        line: Line::Valorant { map: 0 },
        change: 21,
        explicit_duration: Some("34:12"),
    },
    Evidence {
        id: "v-2",
        line: Line::Valorant { map: 1 },
        change: -16,
        explicit_duration: None,
    },
    Evidence {
        id: "v-3",
        line: Line::Valorant { map: 2 },
        change: 24,
        explicit_duration: None,
    },
    Evidence {
        id: "lol-profile-0",
        line: Line::League {
            champion: 0,
            kda: [12, 4, 9],
            cs: 224,
            vision: 26,
            victory: true,
        },
        change: 22,
        explicit_duration: None,
    },
    Evidence {
        id: "lol-profile-1",
        line: Line::League {
            champion: 0,
            kda: [10, 5, 9],
            cs: 224,
            vision: 26,
            victory: true,
        },
        change: 22,
        explicit_duration: None,
    },
    Evidence {
        id: "lol-profile-2",
        line: Line::League {
            champion: 1,
            kda: [8, 6, 9],
            cs: 224,
            vision: 26,
            victory: false,
        },
        change: -18,
        explicit_duration: None,
    },
    Evidence {
        id: "tft-profile-0",
        line: Line::Tft {
            place: 1,
            level: 9,
            damage: 142,
        },
        change: 33,
        explicit_duration: None,
    },
    Evidence {
        id: "tft-profile-1",
        line: Line::Tft {
            place: 3,
            level: 8,
            damage: 111,
        },
        change: 33,
        explicit_duration: None,
    },
    Evidence {
        id: "tft-profile-2",
        line: Line::Tft {
            place: 6,
            level: 7,
            damage: 80,
        },
        change: -21,
        explicit_duration: None,
    },
];

struct Stamp<'a> {
    id: &'a str,
    game: &'a str,
    start: i64,
    seconds: u32,
}
struct MatchRow {
    evidence: &'static Evidence,
    start: i64,
    seconds: u32,
}
#[derive(Debug, Default, PartialEq, Eq)]
struct Totals {
    wins: u8,
    defeats: u8,
    top4: u8,
    tft_played: u8,
    ratings: Vec<(Game, i16)>,
}
struct Day {
    offset: i64,
    rows: Vec<MatchRow>,
    totals: Totals,
}

fn build<'a>(stamps: impl IntoIterator<Item = Stamp<'a>>) -> Option<Vec<Day>> {
    let mut rows = Vec::with_capacity(EVIDENCE.len());
    for stamp in stamps {
        let ev = EVIDENCE.iter().find(|ev| ev.id == stamp.id)?;
        if rows.iter().any(|r: &MatchRow| r.evidence.id == ev.id)
            || ev.line.game().wire() != stamp.game
            || !(0..=2).contains(&(NOW_DAY - stamp.start.div_euclid(DAY_MS)))
            || !(1..=4 * 3_600).contains(&stamp.seconds)
        {
            return None;
        }
        rows.push(MatchRow {
            evidence: ev,
            start: stamp.start,
            seconds: stamp.seconds,
        });
    }
    if rows.len() != EVIDENCE.len() {
        return None;
    }
    // Preserve fixture arrival order on identical instants (Ascent before Ahri).
    rows.sort_by_key(|r| std::cmp::Reverse(r.start));
    let mut days: Vec<Day> = Vec::new();
    for row in rows {
        let offset = NOW_DAY - row.start.div_euclid(DAY_MS);
        if days.last().is_none_or(|d| d.offset != offset) {
            days.push(Day {
                offset,
                rows: Vec::new(),
                totals: Totals::default(),
            });
        }
        let d = days.last_mut()?;
        match row.evidence.line {
            Line::Valorant { .. } | Line::League { victory: true, .. } => d.totals.wins += 1,
            Line::League { victory: false, .. } => d.totals.defeats += 1,
            Line::Tft { place, .. } => {
                d.totals.tft_played += 1;
                d.totals.top4 += u8::from(place <= 4);
            }
        }
        let game = row.evidence.line.game();
        if let Some((_, total)) = d.totals.ratings.iter_mut().find(|(kind, _)| *kind == game) {
            *total += row.evidence.change;
        } else {
            d.totals.ratings.push((game, row.evidence.change));
        }
        d.rows.push(row);
    }
    Some(days)
}

fn time(start: i64, locale: usize) -> String {
    let minutes = start.rem_euclid(DAY_MS) / 60_000;
    let (hour, minute) = (minutes / 60, minutes % 60);
    let half_day_hour = (hour + 11) % 12 + 1;
    match locale {
        1 => format!("{hour:02}:{minute:02}"),
        2 => format!(
            "{} {half_day_hour}:{minute:02}",
            if hour < 12 { "오전" } else { "오후" }
        ),
        _ => format!(
            "{half_day_hour}:{minute:02} {}",
            if hour < 12 { "AM" } else { "PM" }
        ),
    }
}
fn duration(m: &MatchRow) -> String {
    m.evidence
        .explicit_duration
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{}m", m.seconds / 60))
}
fn rating(value: i16) -> String {
    let sign = if value < 0 {
        '−'
    } else if value > 0 {
        '+'
    } else {
        '±'
    };
    format!("{sign}{}", value.unsigned_abs())
}
fn cs_per_minute(cs: u16, seconds: u32, fr: bool) -> String {
    // Round one decimal like formatNumber, without a locale-dependent float.
    let tenths = (u32::from(cs) * 600 + seconds / 2) / seconds;
    format!(
        "{}{}{}",
        tenths / 10,
        if fr { ',' } else { '.' },
        tenths % 10
    )
}

#[derive(Clone, Copy)]
struct Unit {
    index: usize,
    stars: u8,
    equip: bool,
}
fn board(place: u8) -> [Unit; 8] {
    // AccountMatchHistory's sort: equipped count, stars, then game set cost.
    // 0/1 are the Sentinel substitution and the normal Briar, respectively.
    [if place == 1 { 0 } else { 1 }, 2, 3, 6, 8, 4, 7, 5].map(|index| Unit {
        index,
        stars: if index < 2 { 3 } else { 2 },
        equip: index < 4,
    })
}

// Runtime adapter: reuse the already-captured account_activity fixture for
// chronology and duration. No second clock, real profile, or service.
use crate::{Shell, preview_riot_profile, profile_art::decode, theme as t};
use rune::{Color, El, Image, SurfaceFit, Tx, col, el, row, text, tok::TextStyle};
use std::sync::OnceLock;

fn history() -> Option<&'static [Day]> {
    static DATA: OnceLock<Option<Vec<Day>>> = OnceLock::new();
    DATA.get_or_init(|| {
        let activity = preview_riot_profile::fixture_result(preview_riot_profile::ACCOUNT)?;
        let stamps = activity["matches"]
            .as_array()?
            .iter()
            .map(|m| {
                Some(Stamp {
                    id: m["id"].as_str()?,
                    game: m["game"].as_str()?,
                    start: m["playedAtTimestamp"].as_i64()?,
                    seconds: m["durationSeconds"].as_u64()?.try_into().ok()?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        build(stamps)
    })
    .as_deref()
}

const MEDIA: usize = 0;
const OMEN: usize = 3;
const SPLASH: usize = 4;
const CHAMPION: usize = 6;
const ASCENDANT: usize = 8;
const BADGES: usize = 9;
const UNITS: usize = 12;
const EQUIP_ART: usize = 21;
const TRAIT_ART: usize = 24;
const ART: usize = 26;
pub(crate) type Art = [Option<Image>; ART];

pub(crate) fn load_art() -> Art {
    decode([
        (
            crate::profile_art::valorant_maps::ABYSS,
            104.0,
        ),
        (
            crate::profile_art::valorant_maps::ASCENT,
            104.0,
        ),
        (
            crate::profile_art::valorant_maps::LOTUS,
            104.0,
        ),
        (
            peaks_rune::native_portrait_catalog::square_agent_bytes("8e253930-4c05-31dd-1b6c-968525494517").expect("bundled Omen icon"),
            48.0,
        ),
        (
            peaks_rune::native_preview_art::PreviewArt::LeagueAhriSplash.bytes(),
            104.0,
        ),
        (
            include_bytes!("../../../src/renderer/assets/profiles/champions/Jinx.webp"),
            104.0,
        ),
        (
            peaks_rune::native_portrait_catalog::square_champion_bytes("Ahri").expect("bundled Ahri icon"),
            52.0,
        ),
        (
            peaks_rune::native_portrait_catalog::square_champion_bytes("Jinx").expect("bundled Jinx icon"),
            52.0,
        ),
        (
            peaks_rune::native_rank_art::RankArt::ValAscendant2.bytes(),
            28.0,
        ),
        (
            peaks_rune::native_preview_art::PreviewArt::ValGameMark.bytes(),
            16.0,
        ),
        (
            peaks_rune::native_preview_art::PreviewArt::LeagueGameMark.bytes(),
            16.0,
        ),
        (
            peaks_rune::native_preview_art::PreviewArt::TftGameMark.bytes(),
            16.0,
        ),
        (
            peaks_rune::native_preview_art::PreviewArt::TftSentinel.bytes(),
            44.0,
        ),
        (
            peaks_rune::native_preview_art::PreviewArt::TftBriar.bytes(),
            44.0,
        ),
        (
            peaks_rune::native_preview_art::PreviewArt::TftBelveth.bytes(),
            44.0,
        ),
        (
            peaks_rune::native_preview_art::PreviewArt::TftJinx.bytes(),
            44.0,
        ),
        (
            peaks_rune::native_preview_art::PreviewArt::TftIllaoi.bytes(),
            44.0,
        ),
        (
            peaks_rune::native_preview_art::PreviewArt::TftAkali.bytes(),
            44.0,
        ),
        (
            peaks_rune::native_preview_art::PreviewArt::TftBard.bytes(),
            44.0,
        ),
        (
            peaks_rune::native_preview_art::PreviewArt::TftAurora.bytes(),
            44.0,
        ),
        (
            peaks_rune::native_preview_art::PreviewArt::TftFiora.bytes(),
            44.0,
        ),
        (include_bytes!("../assets/tft-fixture/infinity-edge.png"),16.),
        (include_bytes!("../assets/tft-fixture/bloodthirster.png"),16.),
        (include_bytes!("../assets/tft-fixture/guinsoos-rageblade.png"),16.),
        (include_bytes!("../assets/tft-fixture/anima.png"),16.),
        (include_bytes!("../assets/tft-fixture/challenger.png"),16.),
    ])
}

type Lang = [&'static str; 3];
const TITLE: Lang = ["Match history", "Historique des parties", "게임 기록"];
const DAYS: [Lang; 3] = [
    ["Today", "Aujourd’hui", "오늘"],
    ["Yesterday", "Hier", "어제"],
    [
        "Tuesday, December 15",
        "Mardi 15 décembre",
        "12월 15일 화요일",
    ],
];
const MAPS: [Lang; 3] = [
    ["Abyss", "Abyss", "어비스"],
    ["Ascent", "Ascent", "어센트"],
    ["Lotus", "Lotus", "로터스"],
];
const CHAMPIONS: [Lang; 2] = [["Ahri", "Ahri", "아리"], ["Jinx", "Jinx", "징크스"]];
const PLACEMENT: Lang = ["Placement", "Classement", "순위"];
const RANKED: Lang = ["Ranked", "Classée", "랭크"];
const SOLO: Lang = [
    "Ranked - solo / duo",
    "Classé - solo / duo",
    "개인/2인 랭크",
];
const OMEN_NAME: Lang = ["Omen", "Omen", "오멘"];
const COMPETITIVE: Lang = ["Competitive", "Compétition", "경쟁전"];
const RESULT: [Lang; 2] = [
    ["Defeat", "Défaite", "패배"],
    ["Victory", "Victoire", "승리"],
];
const HP: Lang = [
    "Damage to players",
    "Dégâts aux joueurs",
    "플레이어에게 가한 피해",
];
const LEVEL: Lang = ["Level", "Niveau", "레벨"];
const UNIT_NAMES: [Lang; 9] = [
    ["Sentinel", "Sentinelle", "파수꾼"],
    ["Briar", "Briar", "브라이어"],
    ["Bel'Veth", "Bel'Veth", "벨베스"],
    CHAMPIONS[1],
    ["Illaoi", "Illaoi", "일라오이"],
    ["Akali", "Akali", "아칼리"],
    ["Bard", "Bard", "바드"],
    ["Aurora", "Aurora", "오로라"],
    ["Fiora", "Fiora", "피오라"],
];
const ITEMS: [Lang; 3] = [
    ["Infinity Edge", "Lame d'infini", "무한의 대검"],
    ["Bloodthirster", "Soif-de-sang", "피바라기"],
    [
        "Guinsoo's Rageblade",
        "Lame enragée de Guinsoo",
        "구인수의 격노검",
    ],
];

fn small(value: impl Into<String>) -> El {
    caption(value, 10.0, 460.0, t::secondary())
}
fn caption(value: impl Into<String>, size: f32, weight: f32, ink: Color) -> El {
    text(value.into())
        .font(TextStyle::new(size, weight))
        .color(ink)
}
fn good() -> Color {
    Color::srgb(0x8ab7a0)
}
fn bad() -> Color {
    Color::srgb(0xf45270)
}
fn gold() -> Color {
    Color::srgb(0xf1d792)
}

fn art(a: &Art, i: usize, w: f32, h: f32, fit: SurfaceFit) -> El {
    let tile = el().size(w, h);
    match a[i].as_ref() {
        Some(pic) => tile.pixels_fit(pic.pixels(), fit),
        None => tile,
    }
}
fn logo(a: &Art, game: Game, side: f32) -> El {
    art(a, BADGES + game as usize, side, side, SurfaceFit::Fit).a11y_hidden()
}
fn media(a: &Art, game: Game, background: usize, face: usize) -> El {
    el().size(92., 48.)
        .radius(6.)
        .clip_rounded(6.)
        .fill(t::card())
        .a11y_hidden()
        .child(art(a, background, 92., 48., SurfaceFit::Fill).absolute(0., 0.))
        .child(art(a, face, 48., 48., SurfaceFit::Fill).absolute(0., 0.))
        .child(
            el().size(20., 20.)
                .absolute(72., 28.)
                .radius(5.)
                .fill(t::body())
                .center()
                .child(logo(a, game, 12.)),
        )
}
fn performance(value: impl Into<String>, unit: &'static str) -> El {
    col()
        .gap(4.)
        .child(caption(value, 12., 630., t::primary()))
        .child(small(unit))
}
fn reward(value: i16, game: Game, display_size: f32) -> El {
    let color = if value < 0 {
        bad()
    } else if value > 0 {
        good()
    } else {
        t::secondary()
    };
    row()
        .gap(4.)
        .center_y()
        .child(caption(rating(value), display_size, 650., color))
        .child(caption(game.unit(), display_size - 3., 540., color))
}
fn when(m: &MatchRow, w: f32, l: usize) -> El {
    col()
        .w(w)
        .items_end()
        .gap(4.)
        .child(caption(time(m.start, l), 12., 460., t::secondary()))
        .child(small(duration(m)))
}
fn bar(ink: Color, h: f32) -> El {
    el().absolute(0., 0.).size(4., h).fill(ink).a11y_hidden()
}
fn base(m: &MatchRow, h: f32, ink: Color) -> El {
    row()
        .key(format!("account-history-{}", m.evidence.id))
        .role("listitem")
        .w_full()
        .h(h)
        .min_h(h)
        .min_w(0.)
        .radius(5.)
        .clip_rounded(5.)
        .linear_gradient(
            std::f32::consts::FRAC_PI_2,
            [
                (0., ink.alpha(0.14)),
                (0.45, ink.alpha(0.03)),
                (1., ink.alpha(0.0)),
            ],
        )
        .child(bar(ink, h))
}
fn detail_slot(is_interactive: bool) -> El {
    if is_interactive {
        caption("›", 16., 500., t::secondary()).w(16.).a11y_hidden()
    } else {
        el().w(16.).a11y_hidden()
    }
}
type Select = fn(&mut Shell, &mut Tx, &'static str);

fn ordinary(m: &MatchRow, l: usize, a: &Art, on_select: Option<Select>) -> El {
    let game = m.evidence.line.game();
    let (main, sub, background, face, outcome, stats, ink) = match m.evidence.line {
        Line::Valorant { map } => (
            MAPS[map][l],
            COMPETITIVE[l],
            MEDIA + map,
            OMEN,
            row()
                .w(92.)
                .gap(4.)
                .center_y()
                .child(caption("13", 22., 760., good()))
                .child(caption(":", 15., 500., t::secondary()))
                .child(caption("8", 22., 650., t::secondary())),
            row()
                .w(204.)
                .center_y()
                .gap(20.)
                .child(performance("24 / 13 / 6", "K / D / A"))
                .child(performance(((6678 + 21 / 2) / 21).to_string(), "ACS")),
            good(),
        ),
        Line::League {
            champion,
            kda: [k, d, a],
            cs,
            vision,
            victory,
        } => {
            let ink = if victory { good() } else { bad() };
            (
                CHAMPIONS[champion][l],
                SOLO[l],
                SPLASH + champion,
                CHAMPION + champion,
                col()
                    .w(108.)
                    .gap(0.)
                    .child(caption(format!("{k} / {d} / {a}"), 22., 730., t::primary()))
                    .child(caption(RESULT[usize::from(victory)][l], 10., 580., ink)),
                row()
                    .w(192.)
                    .center_y()
                    .gap(18.)
                    .child(performance(
                        cs_per_minute(cs, m.seconds, l == 1),
                        ["CS / min", "CS / min", "분당 CS"][l],
                    ))
                    .child(performance(
                        vision.to_string(),
                        ["Vision", "Vision", "시야 점수"][l],
                    )),
                ink,
            )
        }
        Line::Tft { .. } => unreachable!("TFT has its own layout"),
    };
    let supported = on_select.is_some() && m.evidence.id == "v-1";
    let mut strip = base(m, 64., ink)
        .pl(12.)
        .pr(8.)
        .center_y()
        .gap(if game == Game::Valorant { 20. } else { 16. })
        .child(media(a, game, background, face))
        .child(
            col()
                .grow(1.)
                .min_w(0.)
                .gap(4.)
                .child(caption(main, 14., 700., t::primary()).truncate())
                .child(if game == Game::Valorant {
                    row().gap(6.).center_y().w_full().min_w(0.)
                        .child(small(OMEN_NAME[l]).truncate_fade())
                        .child(small(sub).grow(1.).min_w(0.).truncate_fade())
                } else {small(sub).truncate()}),
        )
        .child(outcome)
        .child(stats)
        .child({
            let cell = row().w(88.).gap(9.).center_y();
            let cell = if game == Game::Valorant {
                cell.child(
                    art(a, ASCENDANT, 28., 28., SurfaceFit::Fit)
                        .role("img")
                        .label(["Ascendant 2", "Ascendant 2", "초월자 2"][l]),
                )
            } else {
                cell
            };
            cell.child(reward(m.evidence.change, game, 14.))
        })
        .child(when(m, 78., l))
        .child(detail_slot(supported));
    if let Some(callback) = on_select.filter(|_| supported) {
        let id = m.evidence.id;
        strip = strip
            .role("button")
            .focusable(true)
            .press_on_return()
            .hover_fill(t::muted())
            .on_press(move |s: &mut Shell, tx: &mut Tx| {
                if !s.is_locked() && !s.accounts.private_mode() {
                    callback(s, tx, id);
                }
            });
    }
    strip
}

fn tft_units(a: &Art, l: usize, place: u8) -> El {
    let labels = ["Final board", "Plateau final", "최종 보드"];
    let mut units = row()
        .key("history-board")
        .role("list")
        .label(labels[l])
        .gap(5.);
    for unit in board(place) {
        let name = UNIT_NAMES[unit.index][l];
        let stars = match l {
            1 => format!("{name}, {} étoiles", unit.stars),
            2 => format!("{name}, {}성", unit.stars),
            _ => format!("{name}, {} stars", unit.stars),
        };
        let mut tile = col()
            .key(format!("history-unit-{}",unit.index)).role("listitem").w(45.).items_center().gap(1.)
            .child(caption("★".repeat(unit.stars.into()),11.,750.,if unit.stars==3{gold()}else{t::primary()}).a11y_hidden());
        // Item crops are the exact existing Electron sprite cells and the same
        // fixture items (no new observations). Overlay below portrait midpoint.
        let mut piece=el().size(44.,50.)
            .child(art(a,UNITS+unit.index,44.,44.,SurfaceFit::Fill).role("img").label(stars)
                .radius(5.).clip_rounded(5.).border(1.,if unit.stars==3 {gold()}else{t::edge()}));
        if unit.equip {
            let mut badges=row().absolute(0.,35.).w_full().h(14.).gap(1.).center()
                .role("group").label(["Equipped items","Objets équipés","\u{C7A5}\u{CC29} \u{C544}\u{C774}\u{D15C}"][l]);
            for (j,item) in ITEMS.iter().enumerate() {
                badges=badges.child(art(a,EQUIP_ART+j,13.,13.,SurfaceFit::Fill)
                    .role("img").label(item[l]).radius(2.).clip_rounded(2.).border(1.,gold().alpha(0.7)));
            }
            piece=piece.child(badges);
        }
        tile=tile.child(piece);
        units = units.child(
            tile.child(
                caption(name, 9., 460., t::secondary())
                    .truncate()
                    .a11y_hidden(),
            ),
        );
    }
    units
}

fn tft(m: &MatchRow, l: usize, a: &Art, place: u8, level: u8, damage: u8) -> El {
    let ink = if place == 1 {
        gold()
    } else if place <= 4 {
        good()
    } else {
        bad()
    };
    let placed = format!("#{place}");
    let accessible = format!("{} {place}", PLACEMENT[l]);
    let mut traits=row().key("history-traits").role("group").gap(5.)
        .label(["Active traits","Traits actifs","\u{D65C}\u{C131} \u{D2B9}\u{C131}"][l]);
    for (i,(count,trait_label)) in [("4",["4 Anima","4 Section Anima","4 \u{B3D9}\u{BB3C}\u{D2B9}\u{ACF5}\u{B300}"][l]),("3",["3 Challenger","3 Challenger","3 \u{B3C4}\u{C804}\u{C790}"][l])].into_iter().enumerate() {
        traits=traits.child(row().h(24.).px(5.).gap(4.).radius(6.).border(1.,gold().alpha(0.25)).center_y()
            .role("label").label(trait_label).child(art(a,TRAIT_ART+i,14.,14.,SurfaceFit::Fit).a11y_hidden())
            .child(caption(count,10.,600.,gold()).a11y_hidden()));
    }
    base(m, 134., ink)
        .pl(12.)
        .pr(28.)
        .gap(16.)
        .center_y()
        .child(
            col()
                .w(92.)
                .gap(9.)
                .child(
                    el().size(56., 48.)
                        .center()
                        .radius(5.)
                        .fill(t::surface())
                        .border(1., ink.alpha(0.28))
                        .child(caption(placed, 25., 750., ink).label(accessible)),
                )
                .child(
                    row()
                        .gap(7.)
                        .center_y()
                        .child(logo(a, Game::Tft, 16.))
                        .child(caption(RANKED[l], 14., 700., t::primary())),
                ),
        )
        .child(
            col()
                .grow(1.)
                .min_w(0.)
                .gap(5.)
                .child(traits)
                .child(tft_units(a, l, place)),
        )
        .child(
            col()
                .w(184.)
                .gap(27.)
                .items_end()
                .child(
                    row()
                        .gap(13.)
                        .center_y()
                        .child(reward(m.evidence.change, Game::Tft, 14.))
                        .child(when(m, 66., l)),
                )
                .child(
                    row()
                        .gap(12.)
                        .center_y()
                        .child(performance(level.to_string(), LEVEL[l]))
                        .child(performance(damage.to_string(), HP[l])),
                ),
        )
}

fn day(d: &Day, locale: usize, a: &Art, on_select: Option<Select>) -> El {
    let date = DAYS[d.offset as usize][locale];
    let (wins, losses) = (d.totals.wins, d.totals.defeats);
    let win = match locale {1=>format!("{wins} V"),2=>format!("{wins}승"),_=>format!("{wins} W")};
    let loss = match locale {1=>format!("{losses} D"),2=>format!("{losses}패"),_=>format!("{losses} L")};
    let mut summary = row()
        .key("history-day-summary")
        .gap(12.)
        .center_y()
        .child(row().gap(6.).center_y()
            .child(caption(win,12.,600.,good()))
            .child(caption(loss,12.,600.,bad())));
    if d.totals.tft_played > 0 {
        summary = summary.child(caption(
            format!(
                "{}/{} {}",
                d.totals.top4,
                d.totals.tft_played,
                ["Top 4", "Top 4", "상위 4위"][locale]
            ),
            12.,
            460.,
            t::secondary(),
        ));
    }
    let disambiguate = d
        .totals
        .ratings
        .iter()
        .filter(|(g, _)| *g != Game::Valorant)
        .count()
        > 1;
    for &(game, points) in &d.totals.ratings {
        let mut group = row().role("group").label(game.wire()).gap(4.).center_y();
        if disambiguate && game != Game::Valorant {
            group = group.child(logo(a, game, 12.));
        }
        summary = summary.child(group.child(reward(points, game, 12.)));
    }
    let mut list = col()
        .key("history-day-rows")
        .role("list")
        .label(date)
        .w_full()
        .gap(4.);
    for m in &d.rows {
        list = list.child(match m.evidence.line {
            Line::Tft {
                place,
                level,
                damage,
            } => tft(m, locale, a, place, level, damage),
            _ => ordinary(m, locale, a, on_select),
        });
    }
    col()
        .key(format!("account-history-day-{}", d.offset))
        .role("group")
        .w_full()
        .gap(8.)
        .child(
            row()
                .w_full()
                .px(4.)
                .h(18.)
                .center_y()
                .justify_between()
                .child(
                    caption(date, 10., 600., t::secondary())
                        .role("heading")
                        .level(3),
                )
                .child(summary),
        )
        .child(list)
}

/// Render only after A's current Activity reply. The optional report callback
/// currently makes only v-1 interactive, the one implemented match detail.
pub(crate) fn view(s: &Shell, a: &Art, on_select: Option<Select>) -> El {
    let l = s.language.min(2);
    let mut body = col()
        .key("account-history")
        .role("region")
        .label(TITLE[l])
        .w_full()
        .gap(20.);
    if s.is_locked() || s.accounts.private_mode() {
        return el();
    }
    for group in history().into_iter().flatten() {
        body = body.child(day(group, l, a, on_select));
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;
    const CLOCK: i64 = 1_797_486_000_000;
    const MINUTES: [i64; 9] = [42, 180, 1440, 180, 1620, 3060, 300, 1740, 3180];
    const SECONDS: [u32; 9] = [2052, 2112, 2172, 1800, 1920, 2040, 2010, 1920, 1830];

    fn stamps() -> impl Iterator<Item = Stamp<'static>> {
        EVIDENCE.iter().enumerate().map(|(i, ev)| Stamp {
            id: ev.id,
            game: ev.line.game().wire(),
            start: CLOCK - MINUTES[i] * 60_000,
            seconds: SECONDS[i],
        })
    }

    #[test]
    fn nine_rows_grouped_and_ordered_with_stable_timestamp_ties() {
        let d = build(stamps()).unwrap();
        assert_eq!(
            d.iter()
                .map(|x| (x.offset, x.rows.len()))
                .collect::<Vec<_>>(),
            [(0, 4), (1, 3), (2, 2)]
        );
        let ids = d
            .iter()
            .flat_map(|day| day.rows.iter().map(|r| r.evidence.id))
            .collect::<Vec<_>>();
        assert_eq!(
            ids,
            [
                "v-1",
                "v-2",
                "lol-profile-0",
                "tft-profile-0",
                "v-3",
                "lol-profile-1",
                "tft-profile-1",
                "lol-profile-2",
                "tft-profile-2"
            ]
        );
        assert_eq!(
            d[0].rows
                .iter()
                .map(|r| time(r.start, 1))
                .collect::<Vec<_>>(),
            ["04:58", "02:40", "02:40", "00:40"]
        );
        assert_eq!(
            d[0].rows.iter().map(duration).collect::<Vec<_>>(),
            ["34:12", "35m", "30m", "33m"]
        );
    }

    #[test]
    fn owner_evidence_drives_wins_even_with_negative_reward() {
        let d = build(stamps()).unwrap();
        assert_eq!(
            d[0].totals,
            Totals {
                wins: 3,
                defeats: 0,
                top4: 1,
                tft_played: 1,
                ratings: vec![(Game::Valorant, 5), (Game::League, 22), (Game::Tft, 33)]
            }
        );
        assert_eq!(
            d[1].totals,
            Totals {
                wins: 2,
                defeats: 0,
                top4: 1,
                tft_played: 1,
                ratings: vec![(Game::Valorant, 24), (Game::League, 22), (Game::Tft, 33)]
            }
        );
        assert_eq!(
            d[2].totals,
            Totals {
                wins: 0,
                defeats: 1,
                top4: 0,
                tft_played: 1,
                ratings: vec![(Game::League, -18), (Game::Tft, -21)]
            }
        );
        assert_eq!(rating(-16), "−16");
        assert_eq!(cs_per_minute(224, 1800, true), "7,5");
    }

    #[test]
    fn legacy_clock_locales_use_the_renderer_calendar_conventions() {
        let start = CLOCK - 42 * 60_000;
        assert_eq!(time(start, 0), "4:58 AM");
        assert_eq!(time(start, 1), "04:58");
        assert_eq!(time(start, 2), "오전 4:58");
    }

    #[test]
    fn malformed_or_cross_account_stamp_is_not_admitted() {
        assert!(build(stamps().take(8)).is_none());
        let mut rows = stamps().collect::<Vec<_>>();
        rows[0].id = "l-1";
        assert!(build(rows).is_none());
        let mut rows = stamps().collect::<Vec<_>>();
        rows[0].game = "League of Legends";
        assert!(build(rows).is_none());
        let mut rows = stamps().collect::<Vec<_>>();
        rows[1].id = "v-1";
        assert!(build(rows).is_none());
    }

    #[test]
    fn tft_reference_board_keeps_equipped_order_and_sentinel_scope() {
        let b = board(1);
        assert_eq!(b.map(|x| x.index), [0, 2, 3, 6, 8, 4, 7, 5]);
        assert_eq!(b.map(|x| x.stars), [3, 2, 2, 2, 2, 2, 2, 2]);
        assert_eq!(
            b.map(|x| x.equip),
            [true, true, true, false, false, false, false, false]
        );
        for other in [3, 6] {
            assert_eq!(board(other)[0].index, 1);
        }
    }
}
