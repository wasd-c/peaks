//! Native synthetic owned-account Riot activity. Input is a correlated
//! account_activity reply from the demo worker, not a local database.
use crate::{
    Route, Shell, account_view, action, body,
    profile_art::{Batch, decode},
    theme as t,
};
use rune::{Color, El, Image, Shape, SurfaceFit, Tx, canvas_with, col, el, row, text};
use serde_json::{Value, json};
use peaks_rune::native_profile_visuals::{Glyph, glyph as profile_glyph};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub(crate) const ACCOUNT: &str = "account-a";
const IDENTITY: &str = "Aurélïne#EUW";
// A synthetic wall clock in the capture's displayed timezone. No OS clock,
// timezone, account store or file I/O enters this model.
const NOW: i64 = 1_797_486_000_000;
const YEAR_START: i64 = 1_767_225_600_000;
const DAY: i64 = 86_400_000;
const TODAY: usize = 350;
const JAN_FIRST_WEEKDAY: usize = 3;
const SESSION_LIMIT: i64 = 45 * 60_000;
const MONTH_LENGTHS: [usize; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Game {
    Valorant,
    League,
    Tft,
}
impl Game {
    const ALL: [Self; 3] = [Self::Valorant, Self::League, Self::Tft];
    fn name(self) -> &'static str {
        match self {
            Self::Valorant => "VALORANT",
            Self::League => "League of Legends",
            Self::Tft => "Teamfight Tactics",
        }
    }
    fn index(self) -> usize {
        match self {
            Self::Valorant => 0,
            Self::League => 1,
            Self::Tft => 2,
        }
    }
    fn icon(self) -> usize {
        match self {
            Self::Valorant => 1,
            Self::League => 0,
            Self::Tft => 2,
        }
    }
}

#[derive(Clone, Copy)]
struct FixtureMatch {
    id: &'static str,
    game: Game,
    mins: i64,
    seconds: u32,
    label: &'static str,
}
const OWNED_MATCHES: [FixtureMatch; 9] = [
    FixtureMatch {
        id: "v-1",
        game: Game::Valorant,
        mins: 42,
        seconds: 2052,
        label: "Abyss",
    },
    FixtureMatch {
        id: "v-2",
        game: Game::Valorant,
        mins: 180,
        seconds: 2112,
        label: "Ascent",
    },
    FixtureMatch {
        id: "v-3",
        game: Game::Valorant,
        mins: 1440,
        seconds: 2172,
        label: "Lotus",
    },
    FixtureMatch {
        id: "lol-profile-0",
        game: Game::League,
        mins: 180,
        seconds: 1800,
        label: "Ahri",
    },
    FixtureMatch {
        id: "lol-profile-1",
        game: Game::League,
        mins: 1620,
        seconds: 1920,
        label: "Ahri",
    },
    FixtureMatch {
        id: "lol-profile-2",
        game: Game::League,
        mins: 3060,
        seconds: 2040,
        label: "Jinx",
    },
    FixtureMatch {
        id: "tft-profile-0",
        game: Game::Tft,
        mins: 300,
        seconds: 2010,
        label: "#1",
    },
    FixtureMatch {
        id: "tft-profile-1",
        game: Game::Tft,
        mins: 1740,
        seconds: 1920,
        label: "#3",
    },
    FixtureMatch {
        id: "tft-profile-2",
        game: Game::Tft,
        mins: 3180,
        seconds: 1830,
        label: "#6",
    },
];

/// Mirrors renderer bridge.ts's account_activity result for own-aureline.
/// Ranks here are *observations* and are empty in that result; the 3 current
/// rank badges are the fixture account's separately known snapshot.
pub(crate) fn fixture_result(account: &str) -> Option<Value> {
    (account == ACCOUNT).then(|| {
        json!({
            "matches": OWNED_MATCHES.iter().map(|m|json!({
                "id":m.id, "game":m.game.name(), "playedAtTimestamp":NOW - m.mins * 60_000,
                "durationSeconds":m.seconds,
            })).collect::<Vec<_>>(),
            "ranks": [],
            "connectionDays": (0..5).map(|d|iso_day(TODAY-d)).collect::<Vec<_>>(),
            "identities": [{"riotId":IDENTITY,"observedAt":NOW}],
        })
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Played {
    id: &'static str,
    game: Game,
    label: &'static str,
    start: i64,
    duration: Option<u32>,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct DayBucket {
    played: Vec<usize>,
    mix: [u32; 3],
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Activity {
    played: Vec<Played>,
    day_buckets: BTreeMap<usize, DayBucket>,
    mix: [u32; 3],
    durations: usize,
    streak: Option<usize>,
    weeks: [[u32; 3]; 26],
    sessions: Vec<(i64, i64)>,
}

pub(crate) fn project(account: &str, result: &Value) -> Option<Activity> {
    if account != ACCOUNT {
        return None;
    }
    let input = result.get("matches")?.as_array()?;
    let connections = result.get("connectionDays")?.as_array()?;
    let identities = result.get("identities")?.as_array()?;
    if identities.len() != 1
        || identities[0]["riotId"].as_str() != Some(IDENTITY)
        || identities[0]["observedAt"].as_i64() != Some(NOW)
        || !result.get("ranks")?.as_array()?.is_empty()
        || input.len() > 32
        || connections.len() > 31
    {
        return None;
    }
    let mut samples = BTreeMap::<(Game, &str), (usize, Played)>::new();
    for (index, row) in input.iter().enumerate() {
        let id = row.get("id")?.as_str()?;
        let source = OWNED_MATCHES
            .iter()
            .find(|f| f.id == id && row["game"] == f.game.name())?;
        let stamp = row["playedAtTimestamp"].as_i64()?;
        if stamp != NOW - source.mins * 60_000 {
            return None;
        }
        let duration = row
            .get("durationSeconds")
            .and_then(Value::as_u64)
            .and_then(|secs| (secs == u64::from(source.seconds)).then_some(source.seconds));
        samples.insert(
            (source.game, source.id),
            (
                index,
                Played {
                    id: source.id,
                    game: source.game,
                    label: source.label,
                    start: stamp,
                    duration,
                },
            ),
        );
    }
    let mut samples: Vec<_> = samples.into_values().collect();
    samples.sort_by_key(|(index, p)| (p.start, *index));
    let played = samples.into_iter().map(|(_, p)| p).collect::<Vec<_>>();
    let mut observed = BTreeSet::new();
    for value in connections {
        let text = value.as_str()?;
        let day = (TODAY - 30..=TODAY).find(|day| iso_day(*day) == text)?;
        observed.insert(day);
    }
    Some(aggregate(played, &observed))
}
fn aggregate(played: Vec<Played>, observed: &BTreeSet<usize>) -> Activity {
    let mut activity = Activity {
        played,
        day_buckets: BTreeMap::new(),
        mix: [0; 3],
        durations: 0,
        weeks: [[0; 3]; 26],
        sessions: Vec::new(),
        streak: (!observed.is_empty()).then(|| {
            let from = if observed.contains(&TODAY) {
                TODAY
            } else {
                TODAY - 1
            };
            (0..=from)
                .rev()
                .take_while(|day| observed.contains(day))
                .count()
        }),
    };
    for (i, p) in activity.played.iter().copied().enumerate() {
        let start_day = ((p.start - YEAR_START) / DAY) as usize;
        let Some(seconds) = p.duration else {
            activity
                .day_buckets
                .entry(start_day)
                .or_default()
                .played
                .push(i);
            continue;
        };
        let end = p.start + i64::from(seconds) * 1000;
        activity.durations += 1;
        activity.mix[p.game.index()] += seconds;
        match activity.sessions.last_mut() {
            Some((_, prior_end)) if p.start - *prior_end <= SESSION_LIMIT => {
                *prior_end = (*prior_end).max(end)
            }
            _ => activity.sessions.push((p.start, end)),
        }
        let mut cursor = p.start;
        while cursor < end {
            let day = ((cursor - YEAR_START) / DAY) as usize;
            let next = end.min(YEAR_START + (day as i64 + 1) * DAY);
            let slot = activity.day_buckets.entry(day).or_default();
            slot.played.push(i);
            slot.mix[p.game.index()] += ((next - cursor) / 1000) as u32;
            cursor = next;
        }
    }
    const WINDOW_START: usize = 172; // 22 June, first Monday in the 26-week scope.
    for (&day, entry) in &activity.day_buckets {
        if day < WINDOW_START {
            continue;
        }
        if let Some(bucket) = activity.weeks.get_mut((day - WINDOW_START) / 7) {
            for (g, value) in entry.mix.into_iter().enumerate() {
                bucket[g] += value;
            }
        }
    }
    activity
}
impl Activity {
    pub(crate) fn is_complete_reference(&self)->bool {
        static ORIGINAL:std::sync::OnceLock<Option<Activity>>=std::sync::OnceLock::new();
        ORIGINAL.get_or_init(||fixture_result(ACCOUNT).and_then(|wire|project(ACCOUNT,&wire))).as_ref()==Some(self)
    }

    fn total(&self) -> u32 {
        self.mix.iter().sum()
    }
    fn period(&self, days: u32) -> [u32; 3] {
        if days == 0 {
            return self.mix;
        }
        let mut values = [0; 3];
        let bound = NOW - i64::from(days) * DAY;
        for p in &self.played {
            if let Some(secs) = p.duration {
                let elapsed =
                    (NOW.min(p.start + i64::from(secs) * 1000) - bound.max(p.start)).max(0);
                values[p.game.index()] += (elapsed / 1000) as u32;
            }
        }
        values
    }
    fn count_day(&self, day: usize) -> usize {
        self.day_buckets.get(&day).map_or(0, |b| b.played.len())
    }
    fn maximum_week(&self) -> u32 {
        self.weeks.iter().map(|p| p.iter().sum()).max().unwrap_or(0)
    }
}
fn month_and_day(mut ordinal: usize) -> (usize, usize) {
    for (month, len) in MONTH_LENGTHS.into_iter().enumerate() {
        if ordinal < len {
            return (month + 1, ordinal + 1);
        }
        ordinal -= len;
    }
    (12, 31)
}
fn iso_day(ordinal: usize) -> String {
    let (month, day) = month_and_day(ordinal);
    format!("2026-{month:02}-{day:02}")
}
fn elapsed(seconds: u32) -> String {
    format!("{}h {:02}m", seconds / 3600, seconds % 3600 / 60)
}
fn time_at(ms: i64) -> String {
    let minute = ms.rem_euclid(DAY) / 60_000;
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

#[derive(Default)]
struct Art {
    ranks: [Option<Image>; 3],
}
pub(crate) struct State {
    data: Option<Arc<Activity>>,
    art: Batch<Art>,
    load_failed: bool,
    selected: Option<usize>,
    focused: usize,
    period: u32,
}
impl Default for State {
    fn default() -> Self {
        Self {
            data: None,
            art: Batch::default(),
            load_failed: false,
            selected: None,
            focused: TODAY,
            period: 0,
        }
    }
}
impl State {
    pub(crate) fn install(&mut self, data: Arc<Activity>) {
        self.data = Some(data);
        self.load_failed = false;
    }
    pub(crate) fn failed(&mut self) {
        self.load_failed = true;
    }
}
pub(crate) fn start_art(s: &mut Shell) {
    Batch::request(
        s,
        |s| &mut s.riot_profile.art,
        || Art {
            ranks: decode([
                (
                    peaks_rune::native_rank_art::RankArt::ValAscendant2.bytes(),
                    56.0,
                ),
                (
                    peaks_rune::native_rank_art::RankArt::LeagueDiamond.bytes(),
                    64.0,
                ),
                (
                    peaks_rune::native_rank_art::RankArt::TftEmerald.bytes(),
                    56.0,
                ),
            ]),
        },
    );
}

type Lang = [&'static str; 3];
const STAT_TITLES: [Lang; 4] = [
    ["Playtime", "Temps de jeu", "플레이 시간"],
    ["Matches", "Parties", "경기 수"],
    ["Active days", "Jours actifs", "플레이한 날"],
    ["Daily streak", "Série quotidienne", "연속 접속일"],
];
const CALENDAR: Lang = ["Activity calendar", "Calendrier d’activité", "활동 달력"];
const YEAR: Lang = ["Year", "Année", "연도"];
const EMPTY_DAY: Lang = [
    "No matches on this day.",
    "Aucune partie ce jour-là.",
    "이날 경기 없음.",
];
const BREAKDOWN: Lang = ["Game mix", "Répartition des jeux", "게임별 비중"];
const WEEKLY: Lang = [
    "Activity over time",
    "L’activité au fil du temps",
    "기간별 활동",
];
const SESSIONS: Lang = ["Play sessions", "Sessions de jeu", "플레이 세션"];
const MEAN: Lang = ["Average session", "Session moyenne", "평균 세션"];
const MAXIMUM: Lang = ["Longest session", "Plus longue session", "가장 긴 세션"];
const RECENT: Lang = ["Recent matches", "Parties récentes", "최근 경기"];
const CLOSE: Lang = ["Close", "Fermer", "닫기"];
const LOADING: Lang = [
    "Loading demo activity…",
    "Chargement de l’activité fictive…",
    "데모 활동 불러오는 중…",
];
const FAILED: Lang = [
    "Demo activity is unavailable.",
    "Activité fictive indisponible.",
    "데모 활동을 불러올 수 없습니다.",
];
const MONTHS: [Lang; 12] = [
    ["Jan", "janv.", "1월"],
    ["Feb", "févr.", "2월"],
    ["Mar", "mars", "3월"],
    ["Apr", "avr.", "4월"],
    ["May", "mai", "5월"],
    ["Jun", "juin", "6월"],
    ["Jul", "juil.", "7월"],
    ["Aug", "août", "8월"],
    ["Sep", "sept.", "9월"],
    ["Oct", "oct.", "10월"],
    ["Nov", "nov.", "11월"],
    ["Dec", "déc.", "12월"],
];
const GAME_COLORS: [u32; 3] = [0xff6776, 0x63bacd, 0xc4a0f3];
const BG: u32 = 0x101113;
const TILE: u32 = 0x141517;
const EDGE: u32 = 0x242527;
const COOL: u32 = 0x8795a0;
const INK: u32 = 0xf0f1f3;
const GAME_RANKS: [(Game, Lang, &str); 3] = [
    (
        Game::League,
        ["Diamond IV", "Diamant IV", "다이아몬드 IV"],
        "62 LP",
    ),
    (
        Game::Valorant,
        ["Ascendant 2", "Ascendant 2", "초월자 2"],
        "74 RR",
    ),
    (
        Game::Tft,
        ["Emerald II", "Émeraude II", "에메랄드 II"],
        "31 LP",
    ),
];

fn caption(value: impl Into<String>, size: f32, weight: f32, rgb: u32) -> El {
    text(value.into())
        .font(rune::tok::TextStyle::new(size, weight))
        .color(Color::srgb(rgb))
}
fn title(label: &str) -> El {
    caption(label, 13.0, 650.0, INK).role("heading").level(3)
}
fn slab(key: &'static str, color: u32) -> El {
    col()
        .key(key)
        .w_full()
        .min_w(0.0)
        .radius(18.0)
        .border(1.0, Color::srgb(EDGE))
        .fill(Color::srgb(color))
}
fn thin_line() -> El {
    el().w_full().h(1.0).fill(Color::srgb(EDGE)).a11y_hidden()
}
fn glyph(kind: usize) -> El {
    // Exact icon choice from Electron ActivityHighlights, same native size.
    profile_glyph([Glyph::Clock,Glyph::Gamepad,Glyph::Calendar,Glyph::Flame][kind],15.,Color::srgb(INK))
}
fn highlights(data: &Activity, l: usize) -> El {
    let values = [
        if data.durations > 0 {
            elapsed(data.total())
        } else {
            "—".into()
        },
        data.played.len().to_string(),
        data.day_buckets.len().to_string(),
        data.streak.map_or_else(|| "—".into(), |x| x.to_string()),
    ];
    let stats = values
        .into_iter()
        .enumerate()
        .fold(row().w_full().h(80.0), |r, (i, value)| {
            r.child(
                col()
                    .key(
                        [
                            "riot-playtime",
                            "riot-games-count",
                            "riot-active-days",
                            "riot-streak",
                        ][i],
                    )
                    .role("group")
                    .label(format!("{} : {value}", STAT_TITLES[i][l]))
                    .w(0.0)
                    .grow(1.0)
                    .min_w(0.0)
                    .h_full()
                    .justify_center()
                    .pl(12.0)
                    .gap(8.0)
                    .child(caption(STAT_TITLES[i][l], 14.0, 420.0, COOL).a11y_hidden())
                    .child(
                        row()
                            .center_y()
                            .gap(4.0)
                            .child(glyph(i))
                            .child(caption(value, 18.0, 470.0, INK).a11y_hidden()),
                    ),
            )
        });
    slab("riot-activity-highlights", BG).child(stats)
}
fn rank_cards(s: &Shell, l: usize) -> El {
    GAME_RANKS.into_iter().fold(
        row().key("riot-rank-cards").w_full().gap(16.0).role("list"),
        |r, (game, name, rating)| {
            let rank_key =
                ["riot-rank-valorant", "riot-rank-league", "riot-rank-tft"][game.index()];
            let dest = match game {
                Game::Valorant => Route::ValorantProfile,
                Game::League => Route::LeagueProfile,
                Game::Tft => Route::TftProfile,
            };
            let mut badge = el().size(64.0, 64.0);
            if let Some(img) = &s.riot_profile.art.images.ranks[game.index()] {
                badge = badge.pixels_fit(img.pixels(), SurfaceFit::Fit);
            }
            let card = row()
                .key(rank_key)
                .role("button")
                .label(format!("{} · {} · {rating}", game.name(), name[l]))
                .focusable(true)
                .press_on_return()
                .focus_border(t::accent())
                .w(0.0)
                .grow(1.0)
                .min_w(0.0)
                .h(90.0)
                .px(12.0)
                .gap(16.0)
                .center_y()
                .radius(18.0)
                .fill(Color::srgb(BG))
                .border(1.0, Color::srgb(EDGE))
                .hover_fill(t::muted())
                .child(badge.a11y_hidden())
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(6.0)
                        .child(
                            row()
                                .gap(7.0)
                                .center_y()
                                .child(account_view::profile_icon(s, Some(game.icon()), 16.0))
                                .child(
                                    caption(name[l], 14.0, 620.0, INK)
                                        .truncate_fade()
                                        .a11y_hidden(),
                                ),
                        )
                        .child(caption(rating, 13.0, 440.0, COOL).a11y_hidden()),
                )
                .child(profile_glyph(Glyph::ChevronRight,20.,Color::srgb(COOL)))
                .on_press(move |s: &mut Shell| s.navigate(dest));
            r.child(card)
        },
    )
}
fn month_caps(l: usize) -> El {
    let mut slot = [None; 53];
    let mut start = 0;
    for (m, len) in MONTH_LENGTHS.into_iter().enumerate() {
        slot[(start + JAN_FIRST_WEEKDAY) / 7] = Some(m);
        start += len;
    }
    slot.into_iter().enumerate().fold(
        row().key("riot-calendar-months").w_full().h(14.0),
        |r, (week, month)| {
            let mut cell = el()
                .key(format!("riot-month-slot-{week}"))
                .w(0.0)
                .grow(1.0)
                .min_w(0.0)
                .h(14.0);
            if let Some(month) = month {
                cell = cell.child(
                    caption(MONTHS[month][l], 10.0, 440.0, COOL)
                        .absolute(0.0, 0.0)
                        .a11y_hidden(),
                );
            }
            r.child(cell)
        },
    )
}
fn day_title(day: usize, l: usize) -> String {
    let (month, d) = month_and_day(day);
    match l {
        1 => format!("{d} {} 2026", MONTHS[month - 1][1]),
        2 => format!("2026년 {month}월 {d}일"),
        _ => format!("{} {d}, 2026", MONTHS[month - 1][0]),
    }
}
fn day_key(day: usize) -> String {
    format!("riot-day-{}", iso_day(day))
}
fn day_color(count: usize, maximum: usize) -> Color {
    if count == 0 {
        return Color::srgb(0x1d1d1f);
    }
    let tint = 0.24 + 0.76 * (count as f32 / maximum.max(1) as f32).sqrt();
    let mix = |base: f32, accent: f32| {
        ((1.0 - tint) * base + tint * accent)
            .round()
            .clamp(0.0, 255.0) as u32
    };
    Color::srgb((mix(29.0, 255.0) << 16) | (mix(29.0, 70.0) << 8) | mix(31.0, 85.0))
}
fn keyboard_day(day: usize, key: &rune::Key, whole: bool) -> Option<usize> {
    use rune::Key;
    let d = day as i32;
    let week_start = ((day + JAN_FIRST_WEEKDAY) / 7 * 7) as i32 - JAN_FIRST_WEEKDAY as i32;
    let next = match key {
        Key::Up => d - 1,
        Key::Down => d + 1,
        Key::Left => d - 7,
        Key::Right => d + 7,
        Key::Home if whole => 0,
        Key::End if whole => TODAY as i32,
        Key::Home => week_start.max(0),
        Key::End => (week_start + 6).min(TODAY as i32),
        _ => return None,
    };
    Some(if (0..=TODAY as i32).contains(&next) {
        next as usize
    } else {
        day
    })
}
fn grid(data: &Activity, s: &Shell, l: usize) -> El {
    let state = &s.riot_profile;
    let max_count = data
        .day_buckets
        .values()
        .map(|b| b.played.len())
        .max()
        .unwrap_or(1);
    (0..53).fold(
        row()
            .key("riot-calendar-grid")
            .label(CALENDAR[l])
            .role("group")
            .w_full(),
        |r, week| {
            let column = (0..7).fold(
                col()
                    .key(format!("riot-week-{week}"))
                    .w(0.0)
                    .grow(1.0)
                    .min_w(0.0)
                    .items_center()
                    .gap(3.7),
                |col, row_idx| {
                    let at: usize = week * 7 + row_idx;
                    let day = at
                        .checked_sub(JAN_FIRST_WEEKDAY)
                        .filter(|&day| day <= TODAY);
                    let Some(day) = day else {
                        return col.child(
                            el().key(format!("riot-inactive-date-{at}"))
                                .size(14.0, 14.0)
                                .a11y_hidden(),
                        );
                    };
                    let count = data.count_day(day);
                    let name = match l {
                        1 => format!(
                            "{count} {} jouée{} · {}",
                            if count == 1 { "partie" } else { "parties" },
                            if count == 1 { "" } else { "s" },
                            day_title(day, l)
                        ),
                        2 => format!("경기 {count}회 · {}", day_title(day, l)),
                        _ => format!(
                            "{count} {} played · {}",
                            if count == 1 { "match" } else { "matches" },
                            day_title(day, l)
                        ),
                    };
                    let cell = el()
                        .key(day_key(day))
                        .label(name)
                        .role("button")
                        .focusable(true)
                        .tab_index(if state.focused == day { 0 } else { -1 })
                        .press_on_return()
                        .focus_border(t::accent())
                        .size(14.0, 14.0)
                        .radius(7.0)
                        .fill(day_color(count, max_count))
                        .hover_fill(Color::srgb(0xef8c94))
                        .border(
                            1.0,
                            if state.selected == Some(day) {
                                t::primary()
                            } else {
                                Color::TRANSPARENT
                            },
                        )
                        .on_press(move |s: &mut Shell, tx: &mut Tx| {
                            s.riot_profile.focused = day;
                            s.riot_profile.selected = Some(day);
                            tx.focus("riot-day-close", true);
                        })
                        .on_key(move |s: &mut Shell, ev: &rune::KeyEvent, tx: &mut Tx| {
                            if ev.mods.shift || ev.mods.alt {
                                return false;
                            }
                            let Some(next) =
                                keyboard_day(day, &ev.key, ev.mods.cmd || ev.mods.ctrl)
                            else {
                                return false;
                            };
                            s.riot_profile.focused = next;
                            tx.focus(day_key(next), true);
                            true
                        });
                    col.child(cell)
                },
            );
            r.child(column)
        },
    )
}
fn close_day(s: &mut Shell, tx: &mut Tx) {
    if let Some(day) = s.riot_profile.selected.take() {
        s.riot_profile.focused = day;
        tx.focus(day_key(day), true);
    }
}
fn day_details(data: &Activity, day: usize, l: usize) -> El {
    let mut x = col()
        .key("riot-day-detail")
        .w_full()
        .gap(8.0)
        .pt(12.0)
        .on_escape(close_day)
        .child(thin_line())
        .child(
            row()
                .w_full()
                .justify_between()
                .center_y()
                .child(title(&day_title(day, l)))
                .child(
                    action("riot-day-close", CLOSE[l])
                        .child(body(CLOSE[l]))
                        .on_press(close_day),
                ),
        );
    if let Some(bucket) = data.day_buckets.get(&day) {
        for &i in &bucket.played {
            let p = data.played[i];
            x = x.child(
                row()
                    .key(format!("riot-day-match-{}", p.id))
                    .gap(8.0)
                    .center_y()
                    .py(4.0)
                    .child(caption(time_at(p.start), 12.0, 560.0, INK))
                    .child(row().gap(6.).center_y()
                        .child(caption(p.game.name(),12.,470.,INK))
                        .child(caption(p.label,12.,470.,INK)))
                    .child(caption(
                        p.duration.map_or_else(|| "—".into(), elapsed),
                        12.0,
                        450.0,
                        COOL,
                    )),
            );
        }
        x
    } else {
        x.child(caption(EMPTY_DAY[l], 13.0, 460.0, COOL).role("status"))
    }
}
fn calendar(s: &Shell, data: &Activity, l: usize) -> El {
    let state = &s.riot_profile;
    let legend = [["Less", "Moins", "적음"][l], ["More", "Plus", "많음"][l]];
    let mut footer = row()
        .key("riot-calendar-legend")
        .w_full()
        .h(14.0)
        .center_y()
        .justify_end()
        .gap(8.0)
        .child(caption(legend[0], 10.0, 440.0, COOL));
    for (i, c) in [0x1d1d1f, 0x50262a, 0x943038, 0xc83a45, 0xff4655]
        .into_iter()
        .enumerate()
    {
        footer = footer.child(
            el().key(format!("riot-legend-dot-{i}"))
                .size(12.0, 12.0)
                .radius(6.0)
                .fill(Color::srgb(c))
                .a11y_hidden(),
        );
    }
    footer = footer.child(caption(legend[1], 10.0, 440.0, COOL));
    let year = row()
        .key("riot-calendar-year")
        .role("group")
        .label(format!("{} : 2026", YEAR[l]))
        .size(120.0, 26.0)
        .radius(8.0)
        .border(1.0, t::edge())
        .px(8.0)
        .justify_between()
        .center_y()
        .child(caption("2026", 13.0, 480.0, INK).a11y_hidden())
        .child(caption("⌄", 13.0, 450.0, COOL).a11y_hidden());
    let mut content = col()
        .key("riot-calendar-content")
        .w_full()
        .px(12.0)
        .pt(12.0)
        .pb(12.0)
        .gap(12.0)
        .child(month_caps(l))
        .child(grid(data, s, l))
        .child(footer);
    if let Some(day) = state.selected {
        content = content.child(day_details(data, day, l));
    }
    slab("riot-activity-calendar", TILE)
        .child(
            row()
                .key("riot-calendar-header")
                .w_full()
                .h(38.0)
                .px(12.0)
                .center_y()
                .justify_between()
                .child(title(CALENDAR[l]))
                .child(year),
        )
        .child(thin_line())
        .child(content)
}
fn chart_panel(key: &'static str, label: &str, extra: El, child: El) -> El {
    slab(key, TILE)
        .grow(1.0)
        .w(0.0)
        .child(
            row()
                .w_full()
                .h(38.0)
                .px(12.0)
                .center_y()
                .justify_between()
                .gap(6.0)
                .child(title(label))
                .child(extra),
        )
        .child(thin_line())
        .child(col().w_full().px(12.0).py(12.0).child(child))
}
fn rounded_share(part: u32, whole: u32) -> u32 {
    if whole > 0 {
        (part * 100 + whole / 2) / whole
    } else {
        0
    }
}
fn distribution(s: &Shell, data: &Activity, l: usize) -> El {
    let period = s.riot_profile.period;
    let mix = data.period(period);
    let total = mix.iter().sum::<u32>();
    let controls = [
        (7, "riot-period-7", ["7 d", "7 j", "7일"][l]),
        (30, "riot-period-30", ["30 d", "30 j", "30일"][l]),
        (90, "riot-period-90", ["90 d", "90 j", "90일"][l]),
        (0, "riot-period-all", ["All", "Tout", "전체"][l]),
    ]
    .into_iter()
    .fold(row().gap(4.0), |bar, (n, key, label)| {
        bar.child(
            action(key, label)
                .h(24.0)
                .px(7.0)
                .radius(6.0)
                .checked(period == n)
                .fill(Color::srgb(if period == n { 0x2a2a2d } else { TILE }))
                .child(caption(label, 12.0, 460.0, INK))
                .on_press(move |s: &mut Shell| s.riot_profile.period = n),
        )
    });
    let label = Game::ALL
        .into_iter()
        .map(|g| format!("{} · {}", g.name(), elapsed(mix[g.index()])))
        .collect::<Vec<_>>()
        .join("; ");
    let donut = canvas_with(move |[w, h], _| {
        let center = [w * 0.5, h * 0.5];
        let radius = w.min(h) * 0.37;
        let points = |a: f32, b: f32| {
            (0..=48)
                .map(|i| {
                    let v = a + (b - a) * i as f32 / 48.0;
                    [center[0] + radius * v.cos(), center[1] + radius * v.sin()]
                })
                .collect::<Vec<_>>()
        };
        let mut shape = Shape::new().stroke_with(
            points(0.0, std::f32::consts::TAU),
            true,
            w * 0.13,
            rune::LineCap::Butt,
            Color::srgb(0x222326),
        );
        let mut from = -std::f32::consts::FRAC_PI_2;
        for g in Game::ALL {
            if total > 0 && mix[g.index()] > 0 {
                let to = from + std::f32::consts::TAU * mix[g.index()] as f32 / total as f32;
                shape = shape.stroke_with(
                    points(from, to),
                    false,
                    w * 0.13,
                    rune::LineCap::Butt,
                    Color::srgb(GAME_COLORS[g.index()]),
                );
                from = to;
            }
        }
        shape
    })
    .key("riot-game-mix-donut")
    .label(label)
    .role("image")
    .size(128.0, 128.0);
    let values = Game::ALL
        .into_iter()
        .fold(col().min_w(0.0).grow(1.0).gap(12.0), |rows, game| {
            let v = mix[game.index()];
            let p = rounded_share(v, total);
            let id = ["riot-mix-valorant", "riot-mix-league", "riot-mix-tft"][game.index()];
            let mark = if total > 0 {
                format!("{p}%")
            } else {
                "—%".into()
            };
            let value = format!("{} · {}", elapsed(v), mark);
            rows.child(
                row()
                    .key(id)
                    .label(format!("{} · {value}", game.name()))
                    .role("group")
                    .w_full()
                    .center_y()
                    .gap(10.0)
                    .child(account_view::profile_icon(s, Some(game.icon()), 20.0))
                    .child(
                        row()
                            .grow(1.0)
                            .w(0.0)
                            .min_w(12.0)
                            .h(7.0)
                            .radius(4.0)
                            .fill(Color::srgb(0x232428))
                            .child(
                                el().grow(p as f32)
                                    .h_full()
                                    .radius(4.0)
                                    .fill(Color::srgb(GAME_COLORS[game.index()])),
                            )
                            .child(el().grow((100 - p) as f32)),
                    )
                    .child(row().gap(8.).center_y()
                        .child(caption(elapsed(v),12.,440.,COOL).a11y_hidden())
                        .child(caption(mark,12.,440.,COOL).a11y_hidden())),
            )
        });
    chart_panel(
        "riot-breakdown",
        BREAKDOWN[l],
        controls,
        row().gap(24.0).center_y().child(donut).child(values),
    )
}
fn weekly(data: &Activity, l: usize) -> El {
    let weeks = data.weeks;
    let largest = data.maximum_week();
    let plot = canvas_with(move |[w, h], _| {
        let mut shape = Shape::new();
        for line in 0..4 {
            let y = h * (10.0 + 45.0 * line as f32) / 160.0;
            shape = shape.stroke(vec![[0.0, y], [w, y]], 1.0, Color::srgb(EDGE));
        }
        let y = |v: u32| h * (150.0 - v as f32 / largest.max(1) as f32 * 140.0) / 160.0;
        for g in Game::ALL {
            let before = |v: &[u32; 3]| v[..g.index()].iter().sum::<u32>();
            let upper = weeks
                .iter()
                .enumerate()
                .map(|(i, v)| [w * i as f32 / 25.0, y(before(v) + v[g.index()])]);
            let lower = weeks
                .iter()
                .enumerate()
                .rev()
                .map(|(i, v)| [w * i as f32 / 25.0, y(before(v))]);
            shape = shape.fill(
                upper.chain(lower).collect::<Vec<_>>(),
                Color::srgb(GAME_COLORS[g.index()]).alpha(0.55),
            );
        }
        shape
    })
    .key("riot-weekly-plot")
    .role("image")
    .label(format!(
        "{} · 2026-06-22 → 2026-12-14 · {}",
        WEEKLY[l],
        elapsed(largest)
    ))
    .w_full()
    .h(126.0);
    chart_panel(
        "riot-weekly",
        WEEKLY[l],
        row().gap(5.).center_y()
            .child(profile_glyph(Glyph::Hourglass,14.,Color::srgb(COOL)))
            .child(caption(elapsed(largest),13.,450.,COOL)),
        col().gap(8.0).child(plot).child(
            row()
                .w_full()
                .justify_between()
                .child(caption("2026-06-22", 11.0, 430.0, COOL))
                .child(caption("2026-12-14", 11.0, 430.0, COOL)),
        ),
    )
}
fn sessions(data: &Activity, l: usize) -> El {
    let durations: Vec<u32> = data
        .sessions
        .iter()
        .map(|&(a, b)| ((b - a) / 1000) as u32)
        .collect();
    let avg = if durations.is_empty() {
        None
    } else {
        Some(durations.iter().sum::<u32>() / durations.len() as u32)
    };
    let longest = durations.iter().max().copied();
    let n = durations.len();
    let mut histogram = [0; 7];
    for d in durations {
        histogram[((d / 3600) as usize).min(6)] += 1;
    }
    let labels = ["< 1h", "1–2h", "2–3h", "3–4h", "4–5h", "5–6h", "6h+"];
    let metrics = row()
        .w_full()
        .gap(24.0)
        .child(caption(
            format!("{}: {}", MEAN[l], avg.map_or_else(|| "—".into(), elapsed)),
            13.0,
            520.0,
            INK,
        ))
        .child(caption(
            format!(
                "{}: {}",
                MAXIMUM[l],
                longest.map_or_else(|| "—".into(), elapsed)
            ),
            13.0,
            520.0,
            INK,
        ));
    let bars = histogram
        .into_iter()
        .enumerate()
        .fold(row().w_full().gap(8.0), |r, (i, count)| {
            r.child(
                col()
                    .w(0.0)
                    .grow(1.0)
                    .min_w(0.0)
                    .h(96.0)
                    .justify_end()
                    .items_center()
                    .gap(8.0)
                    .label(format!("{} · {count}", labels[i]))
                    .role("group")
                    .child(
                        el().w(28.0)
                            .h((count as f32 / n.max(1) as f32) * 62.0)
                            .radius(4.0)
                            .fill(Color::srgb(0xff4655))
                            .a11y_hidden(),
                    )
                    .child(caption(labels[i], 11.0, 430.0, COOL).a11y_hidden()),
            )
        });
    slab("riot-sessions", TILE)
        .px(12.0)
        .py(12.0)
        .gap(10.0)
        .child(title(SESSIONS[l]))
        .child(metrics)
        .child(bars)
}
fn recent(data: &Activity, l: usize) -> El {
    data.played.iter().rev().enumerate().fold(
        slab("riot-recent", TILE)
            .px(12.0)
            .py(12.0)
            .gap(8.0)
            .child(title(RECENT[l])),
        |rows, (n, p)| {
            let d = ((p.start - YEAR_START) / DAY) as usize;
            rows.child(
                row()
                    .key(format!("riot-recent-{}", p.id))
                    .role("listitem")
                    .w_full()
                    .gap(12.0)
                    .py(4.0)
                    .child(caption(format!("{:02}",n+1),13.,500.,COOL))
                    .child(caption(p.game.name(),13.,500.,INK))
                    .child(caption(p.label,13.,500.,INK))
                    .child(el().grow(1.))
                    .child(caption(day_title(d,l),12.,450.,COOL))
                    .child(caption(time_at(p.start),12.,450.,COOL)),
            )
        },
    )
}

pub(crate) fn view(s: &Shell) -> El {
    let l = s.language.min(2);
    let root = col()
        .key("riot-profile")
        .role("region")
        .label(["Riot profile", "Profil Riot", "Riot 프로필"][l])
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0)
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        });
    if s.is_locked() || s.accounts.private_mode() {
        return root;
    }
    let Some(data) = s.riot_profile.data.as_deref() else {
        return root.child(
            caption(
                if s.riot_profile.load_failed {
                    FAILED[l]
                } else {
                    LOADING[l]
                },
                14.0,
                460.0,
                COOL,
            )
            .key("riot-profile-loading")
            .role("status"),
        );
    };
    root.child(
        col()
            .key("riot-owned-fixture")
            .w_full()
            .gap(16.0)
            .child(highlights(data, l))
            .child(rank_cards(s, l))
            .child(calendar(s, data, l))
            .child(
                row()
                    .key("riot-activity-charts")
                    .w_full()
                    .gap(16.0)
                    .child(distribution(s, data, l))
                    .child(weekly(data, l)),
            )
            .child(sessions(data, l))
            .child(recent(data, l)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn riot_profile_time_filters_keep_contrast() {
        let activity=project(ACCOUNT,&fixture_result(ACCOUNT).unwrap()).unwrap();
        let mut app=rune::App::new(rune::AppSpec::new("Riot contrast",(1100.,500.),
            Shell::default, |s,_| {
                col().w_full().h_full().fill(t::body())
                    .child(distribution(s,s.riot_profile.data.as_deref().unwrap(),s.language))
            }));
        app=app.init(move || {
            let mut s=Shell::default();
            s.riot_profile.data=Some(Arc::new(activity));
            s
        });
        let mut rt=app.headless_runtime((1100.,500.),rune::Env{system_dark:true,scale:1.});
        for language in 0..3 {
            rt.update(move |s,tx| {tx.instant(); s.language=language;});
            rt.frame(0.);
            for key in ["riot-period-all","riot-period-7","riot-period-30","riot-period-90"] {
                rt.pointer_move(1080.,490.);
                crate::preview_tests::assert_profile_button_contrast(&mut rt,key,Color::srgb(TILE));
            }
        }
    }

    #[test]
    fn sums_only_the_nine_owned_recorded_intervals() {
        let fixture = fixture_result(ACCOUNT).unwrap();
        let data = project(ACCOUNT, &fixture).unwrap();
        assert_eq!(
            (
                data.played.len(),
                data.durations,
                data.day_buckets.len(),
                data.streak
            ),
            (9, 9, 3, Some(5))
        );
        assert_eq!(data.mix, [6336, 5760, 5760]);
        assert_eq!(data.total(), 17856);
        assert_eq!(elapsed(data.total()), "4h 57m");
        assert_eq!(data.period(7), data.mix);
        assert_eq!(
            (
                data.count_day(348),
                data.count_day(349),
                data.count_day(350)
            ),
            (2, 3, 4)
        );
        assert_eq!(
            data.day_buckets
                .values()
                .map(|d| d.mix.iter().sum::<u32>())
                .collect::<Vec<_>>(),
            [3870, 6012, 7974]
        );
        assert!(data.weeks[..25].iter().all(|w| *w == [0, 0, 0]));
        assert_eq!(data.weeks[25], data.mix);
    }
    #[test]
    fn sessions_keep_gaps_and_overlap_distinct_from_raw_playtime() {
        let data = project(ACCOUNT, &fixture_result(ACCOUNT).unwrap()).unwrap();
        let durations: Vec<_> = data.sessions.iter().map(|&(a, b)| (b - a) / 1000).collect();
        assert_eq!(durations, [1830, 2040, 1920, 1920, 2172, 2010, 2112, 2052]);
        assert_eq!(durations.iter().sum::<i64>() / durations.len() as i64, 2007);
    }
    #[test]
    fn wrong_account_or_unknown_match_is_not_attributed_to_a() {
        let mut fixture = fixture_result(ACCOUNT).unwrap();
        assert!(fixture_result("account-b").is_none());
        assert!(project("account-c", &fixture).is_none());
        fixture["matches"][0]["id"] = json!("l-1");
        assert!(project(ACCOUNT, &fixture).is_none());
    }
    #[test]
    fn untimed_samples_are_not_substituted_and_duplicates_count_once() {
        let mut fixture = fixture_result(ACCOUNT).unwrap();
        let mut last = fixture["matches"][0].clone();
        last["durationSeconds"] = Value::Null;
        fixture["matches"].as_array_mut().unwrap().push(last);
        let data = project(ACCOUNT, &fixture).unwrap();
        assert_eq!(
            (data.durations, data.played.len(), data.total()),
            (8, 9, 15804)
        );
        assert_eq!(data.count_day(350), 4);
    }
    #[test]
    fn keyboard_cannot_reach_other_year_or_future() {
        assert_eq!(keyboard_day(0, &rune::Key::Left, false), Some(0));
        assert_eq!(keyboard_day(TODAY, &rune::Key::Down, false), Some(TODAY));
        assert_eq!(keyboard_day(TODAY, &rune::Key::Home, false), Some(347));
        assert_eq!(keyboard_day(TODAY, &rune::Key::Home, true), Some(0));
    }
}
