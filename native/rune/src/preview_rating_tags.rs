//! Projection of the incumbent performanceTags.ts for the match-share and
//! compact scoreboard previews: one match plus a separate recent aggregate.
//! No name, account data, raw payload or free-form tag is retained.
use serde_json::Value;
use std::cmp::Reverse;
use std::collections::BTreeMap;

const MAX_STAT: u64 = 100_000_000;
const LIMIT: usize = 3;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Kind {
    Multi(u8),
    Head,
    Body,
    Support,
    Problem,
    Combat,
    Damage,
    Deaths,
    Rough,
    Weapon(u8),
    Wins,
    Queue,
    Orb,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Tag {
    kind: Kind,
    /// Typed counts derived from the particular rule. No player strings.
    args: [u32; 4],
    games: u8,
    orb: [[u32; 2]; 5],
}

impl Tag {
    pub(crate) fn from_match(self) -> bool {
        self.games == 0
    }

    pub(crate) fn label(self, locale: usize) -> &'static str {
        use Kind::*;
        let l = language(locale);
        match self.kind {
            Multi(strength) => LABELS[usize::from(strength - 2)][l],
            Head => LABELS[4][l],
            Body => LABELS[5][l],
            Support => LABELS[6][l],
            Problem => LABELS[7][l],
            Combat => LABELS[8][l],
            Damage => LABELS[9][l],
            Deaths => LABELS[10][l],
            Rough => LABELS[11][l],
            Wins => LABELS[12][l],
            Queue => LABELS[13][l],
            Orb => LABELS[14][l],
            Weapon(id) => WEAPONS[usize::from(id)].2[l],
        }
    }

    pub(crate) fn detail(self, locale: usize) -> String {
        use Kind::*;
        let l = language(locale);
        let [a, b, c, d] = self.args;
        let number = |x: u32| x.to_string();
        let ratio = |n: u32, d: u32| format!("{:.2}", f64::from(n) / f64::from(d.max(1)));
        let ratio_pct = |n: u32, d: u32| number(rounded(100 * u64::from(n), d));
        let phrase = match self.kind {
            Multi(strength) => format_text(
                if a == 1 { T_ROUNDS_ONE[l] } else { T_ROUNDS[l] },
                &[
                    ("count", number(a)),
                    (
                        "eliminations",
                        if strength == 5 {
                            "5+".into()
                        } else {
                            strength.to_string()
                        },
                    ),
                ],
            ),
            Head => format_text(
                T_HEAD[l],
                &[
                    ("value1", ratio_pct(a, b)),
                    ("head", number(a)),
                    ("hits", number(b)),
                ],
            ),
            Body => format_text(
                T_BODY[l],
                &[
                    ("value1", ratio_pct(b, c)),
                    ("value2", ratio_pct(a, c)),
                    ("hits", number(c)),
                ],
            ),
            Support => format_text(
                T_ASSISTS[l],
                &[
                    ("assists", number(a)),
                    ("rounds", number(b)),
                    ("value3", ratio(a, b)),
                ],
            ),
            Problem if b == 0 => format_text(
                T_KD_UNDEFEATED[l],
                &[("kills", number(a)), ("rounds", number(c))],
            ),
            Problem => format_text(
                T_KD[l],
                &[
                    ("value1", ratio(a, b)),
                    ("kills", number(a)),
                    ("deaths", number(b)),
                    ("rounds", number(c)),
                ],
            ),
            Combat | Damage => format_text(
                if self.kind == Combat {
                    T_COMBAT[l]
                } else {
                    T_DAMAGE[l]
                },
                &[
                    ("value1", number(rounded(u64::from(a), b))),
                    ("rounds", number(b)),
                ],
            ),
            Deaths => format_text(
                T_DEATHS[l],
                &[
                    ("kills", number(a)),
                    ("deaths", number(b)),
                    ("assists", number(c)),
                    ("rounds", number(d)),
                    ("value5", ratio(b, d)),
                ],
            ),
            Rough => {
                let kills = format_text(
                    if a <= 1 && l == 1 || a == 1 {
                        T_KILLS_ONE[l]
                    } else {
                        T_KILLS[l]
                    },
                    &[("count", number(a))],
                );
                let assists = format_text(
                    if b <= 1 && l == 1 || b == 1 {
                        T_A_ONE[l]
                    } else {
                        T_A[l]
                    },
                    &[("count", number(b))],
                );
                format_text(
                    T_ROUGH[l],
                    &[
                        ("kills", kills),
                        ("assists", assists),
                        ("rounds", number(c)),
                        ("average", ratio(a + b, c)),
                    ],
                )
            }
            Wins => format_text(
                T_WINS[l],
                &[("wins", number(a)), ("value2", ratio_pct(a, b))],
            ),
            Queue => format_text(
                if a <= 1 && l == 1 || a == 1 {
                    T_QUEUE_ONE[l]
                } else {
                    T_QUEUE[l]
                },
                &[("count", number(a)), ("percentage", ratio_pct(a, b))],
            ),
            Weapon(id) => format_text(
                T_WEAPON[l],
                &[
                    ("value1", number(a)),
                    ("kills", number(b)),
                    ("value3", WEAPONS[usize::from(id)].1.into()),
                    ("value4", ratio_pct(a, b)),
                ],
            ),
            Orb => {
                let ratios = self
                    .orb
                    .iter()
                    .map(|&[k, d]| format!("{} ({k}/{d})", ratio(k, d)))
                    .collect::<Vec<_>>()
                    .join(", ");
                format_text(T_ORB[l], &[("ratios", ratios)])
            }
        };
        if self.from_match() {
            phrase
        } else {
            format_text(
                T_PAST[l],
                &[("detail", phrase), ("count", self.games.to_string())],
            )
        }
    }
}

fn language(locale: usize) -> usize {
    if locale < 3 { locale } else { 0 }
}

fn rounded(num: u64, denom: u32) -> u32 {
    let d = u64::from(denom.max(1));
    ((num + d / 2) / d) as u32
}

fn format_text(template: &str, values: &[(&str, String)]) -> String {
    let mut result = String::with_capacity(template.len());
    let mut rest = template;
    while let Some((before, slot)) = rest.split_once("{{") {
        result.push_str(before);
        let Some((name, after)) = slot.split_once("}}") else {
            result.push_str("{{");
            result.push_str(slot);
            return result;
        };
        if let Some((_, value)) = values.iter().find(|(k, _)| *k == name) {
            result.push_str(value);
        }
        rest = after;
    }
    result.push_str(rest);
    result
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Tags {
    run: [Option<Tag>; LIMIT],
    history: [Option<Tag>; LIMIT],
}

impl Tags {
    pub(crate) const EMPTY: Self = Self {
        run: [None; LIMIT],
        history: [None; LIMIT],
    };
    /// Caller supplies the matched member of a VALORANT fixture, not a whole
    /// report. Hidden members never get tags even when stats are present.
    pub(crate) fn project(member: &Value) -> Self {
        if member["hidden"] == true {
            return Self::default();
        }
        Self {
            run: select(&member["stats"], None),
            history: count(&member["overallStats"]["matchesPlayed"])
                .map_or([None; LIMIT], |n| select(&member["overallStats"], Some(n))),
        }
    }

    pub(crate) fn len(self) -> usize {
        self.iter().count()
    }

    pub(crate) fn iter(self) -> impl Iterator<Item = Tag> {
        self.run.into_iter().chain(self.history).flatten()
    }

    /// Compact fallback for a card without space for both full lists.
    /// Full-size incumbent cards use all tags, history row first.
    pub(crate) fn card_tags(self) -> impl Iterator<Item = Tag> {
        [self.history[0], self.run[0]].into_iter().flatten()
    }

    pub(crate) fn poster(self, locale: usize) -> impl Iterator<Item = Tag> {
        let mut chosen = [None; 4];
        let mut len = 0;
        for tag in self.iter() {
            let translated = tag.label(locale);
            if chosen
                .iter()
                .flatten()
                .any(|old: &Tag| old.label(locale) == translated)
            {
                continue;
            }
            chosen[len] = Some(tag);
            len += 1;
            if len == chosen.len() {
                break;
            }
        }
        chosen.into_iter().flatten()
    }
}

fn count(value: &Value) -> Option<u64> {
    let v = value.as_f64()?;
    (v.is_finite() && v >= 0.0 && v <= MAX_STAT as f64 && v.fract() == 0.0).then_some(v as u64)
}

fn valid_rounds(stats: &Value, kills: Option<u64>) -> Option<[u32; 4]> {
    let entries = stats["roundKills"].as_array()?;
    if !(1..=128).contains(&entries.len()) {
        return None;
    }
    let round_count = entries.len() as u64;
    let played = count(&stats["roundsPlayed"]);
    if let Some(analyzed) = stats.get("roundsAnalyzed") {
        let n = count(analyzed)?;
        if n != round_count
            || (stats.get("roundsPlayed").is_some()
                && !played.is_some_and(|p| (n..=n + 1).contains(&p)))
        {
            return None;
        }
    } else if stats.get("roundsPlayed").is_some() && played != Some(round_count) {
        return None;
    }
    let mut sum = 0;
    let mut multi = [0; 4];
    for e in entries {
        let k = count(e).filter(|v| *v <= 64)?;
        sum += k;
        if k >= 2 {
            multi[k.min(5) as usize - 2] += 1;
        }
    }
    if stats.get("kills").is_some() && kills != Some(sum) {
        return None;
    }
    Some(multi)
}

fn dominant_weapon(stats: &Value, kills: u64) -> Option<(u8, u64)> {
    let entries = stats["weaponUsage"].as_array()?;
    if entries.len() > 32 {
        return None;
    }
    let mut weapons = BTreeMap::new();
    let mut total = 0;
    for e in entries {
        let raw = e["weapon"].as_str()?;
        let weapon = raw.trim();
        if weapon.is_empty()
            || raw.encode_utf16().count() > 80
            || raw.chars().any(|c| c < ' ' || c == '\u{7f}')
        {
            return None;
        }
        let n = count(&e["kills"])?;
        *weapons.entry(weapon.to_lowercase()).or_insert(0) += n;
        total += n;
    }
    if total > kills {
        return None;
    }
    let (weapon, n) = weapons
        .into_iter()
        .min_by(|(a, k), (b, m)| m.cmp(k).then(a.cmp(b)))?;
    if n * 5 < kills * 3 {
        return None;
    }
    let id = WEAPONS.iter().position(|(key, _, _)| *key == weapon)?;
    Some((id as u8, n))
}

fn orb_evidence(stats: &Value, kills: Option<u64>, deaths: Option<u64>) -> Option<[[u32; 2]; 5]> {
    let records = stats["recentKda"].as_array()?;
    if records.len() != 5 {
        return None;
    }
    let mut output = [[0; 2]; 5];
    let (mut k, mut d) = (0, 0);
    for (record, pair) in records.iter().zip(&mut output) {
        let kills = count(&record["kills"])?;
        let deaths = count(&record["deaths"])?;
        if deaths < 10 || kills * 5 > deaths * 3 {
            return None;
        }
        k += kills;
        d += deaths;
        *pair = [kills as u32, deaths as u32];
    }
    if (stats.get("kills").is_some() && kills != Some(k))
        || (stats.get("deaths").is_some() && deaths != Some(d))
    {
        return None;
    }
    Some(output)
}

fn select(stats: &Value, games: Option<u64>) -> [Option<Tag>; LIMIT] {
    if !stats.is_object() || games.is_some_and(|g| !(3..=100).contains(&g)) {
        return [None; LIMIT];
    }
    let past = games.is_some();
    let sample = games.unwrap_or(0) as u8;
    let stat = |key: &str| count(&stats[key]);
    let (kills, deaths, assists, rounds) = (
        stat("kills"),
        stat("deaths"),
        stat("assists"),
        stat("roundsPlayed"),
    );
    let mut candidates = [None::<(u8, Tag)>; 6];
    let mut offer =
        |category: usize, priority: u8, kind: Kind, args: [u64; 4], orb: Option<[[u32; 2]; 5]>| {
            if candidates[category].is_none_or(|(p, _)| priority > p) {
                candidates[category] = Some((
                    priority,
                    Tag {
                        kind,
                        args: args.map(|n| n as u32),
                        games: sample,
                        orb: orb.unwrap_or_default(),
                    },
                ));
            }
        };
    if sample == 5
        && let Some(evidence) = orb_evidence(stats, kills, deaths)
    {
        offer(2, 120, Kind::Orb, [0; 4], Some(evidence));
    }
    if let Some(multis) = valid_rounds(stats, kills) {
        if let Some(id) = (0..4).rev().find(|i| multis[*i] > 0) {
            offer(
                0,
                100 + id as u8,
                Kind::Multi(2 + id as u8),
                [u64::from(multis[id]), 0, 0, 0],
                None,
            );
        }
    }
    if let (Some(head), Some(body), Some(legs)) =
        (stat("headshots"), stat("bodyshots"), stat("legshots"))
    {
        let hits = head + body + legs;
        if hits >= if past { 90 } else { 30 } {
            if head * 10 >= hits * 3 {
                offer(1, 90, Kind::Head, [head, hits, 0, 0], None);
            } else if head * 100 <= hits * 8 && body * 5 >= hits * 4 {
                offer(1, 65, Kind::Body, [head, body, hits, 0], None);
            }
        }
    }
    if let Some(r) = rounds.filter(|r| *r >= if past { 36 } else { 12 }) {
        if let Some(a) = assists.filter(|a| *a >= if past { 24 } else { 8 })
            && a * 5 >= r * 3
        {
            offer(3, 86, Kind::Support, [a, r, 0, 0], None);
        }
        if let (Some(k), Some(d)) = (kills.filter(|k| *k >= if past { 36 } else { 12 }), deaths)
            && k * 2 >= d.max(1) * 3
        {
            offer(2, 82, Kind::Problem, [k, d, r, 0], None);
        }
        if let Some(score) = stat("combatScore").filter(|s| *s >= r * 280) {
            offer(2, 81, Kind::Combat, [score, r, 0, 0], None);
        }
        if let Some(damage) = stat("damage").filter(|s| *s >= r * 170) {
            offer(2, 80, Kind::Damage, [damage, r, 0, 0], None);
        }
        if let (Some(k), Some(a)) = (kills, assists) {
            if let Some(d) = deaths.filter(|d| *d >= if past { 36 } else { 12 })
                && d * 100 >= r * 85
                && k * 5 <= d * 3
                && (k + a) * 100 < r * 65
            {
                offer(2, 55, Kind::Deaths, [k, d, a, r], None);
            } else if (k + a) * 2 < r {
                offer(2, 50, Kind::Rough, [k, a, r, 0], None);
            }
        }
    }
    if let Some(k) = kills.filter(|k| *k >= if past { 24 } else { 8 })
        && let Some((id, n)) = dominant_weapon(stats, k)
    {
        offer(4, 84, Kind::Weapon(id), [n, k, 0, 0], None);
    }
    if sample >= 5
        && let Some(w) = stat("wins").filter(|w| *w <= u64::from(sample))
    {
        let n = u64::from(sample);
        if w * 5 >= n * 3 {
            offer(5, 70, Kind::Wins, [w, n, 0, 0], None);
        } else if w * 5 <= n {
            offer(5, 45, Kind::Queue, [w, n, 0, 0], None);
        }
    }
    candidates.sort_unstable_by_key(|opt| Reverse(opt.map(|(p, _)| p)));
    std::array::from_fn(|i| candidates[i].map(|(_, tag)| tag))
}

// Static strings taken from src/renderer/i18n/locales/{fr,ko}.json.
const LABELS: [[&str; 3]; 15] = [
    ["Two-for-one", "Deux pour le prix d’un", "하나 사면 하나 더"],
    [
        "Three's a crowd",
        "Jamais deux sans trois",
        "셋은 너무 많지",
    ],
    ["Four-piece combo", "Menu quatre pièces", "4인 세트"],
    ["Lobby eviction", "Expulsion du salon", "로비 강제 퇴거"],
    ["Headshot merchant", "Marchand de têtes", "헤드샷 장인"],
    ["Center-mass enjoyer", "Abonné au torse", "몸통 애호가"],
    ["Assist department", "Service assistances", "어시스트 부서"],
    ["Certified problem", "Problème certifié", "공인 골칫거리"],
    ["Lobby landlord", "Proprio du lobby", "로비 건물주"],
    ["Health inspector", "Inspecteur des PV", "체력 검사관"],
    ["Death's bestie", "Meilleur pote de la mort", "죽음의 절친"],
    ["Rough shift", "Journée compliquée", "오늘도 힘든 하루"],
    [
        "Win collector",
        "Collectionneur de victoires",
        "승리 수집가",
    ],
    [
        "Queueing through it",
        "Encore une et j’arrête",
        "그래도 큐는 돌린다",
    ],
    ["walking orb 🥀", "walking orb 🥀", "걸어 다니는 구슬 🥀"],
];
const WEAPONS: [(&str, &str, [&str; 3]); 18] = [
    (
        "vandal",
        "Vandal",
        ["Vandal loyalist", "Fidèle au Vandal", "밴달 외길 인생"],
    ),
    (
        "phantom",
        "Phantom",
        ["Phantom loyalist", "Fidèle au Phantom", "팬텀 외길 인생"],
    ),
    (
        "operator",
        "Operator",
        [
            "Operator landlord",
            "Proprio à l’Operator",
            "오퍼레이터 건물주",
        ],
    ),
    (
        "marshal",
        "Marshal",
        ["Marshal artist", "Artiste au Marshal", "마샬 아티스트"],
    ),
    (
        "outlaw",
        "Outlaw",
        ["Outlaw behavior", "Hors-la-loi", "아웃로 무법자"],
    ),
    (
        "sheriff",
        "Sheriff",
        ["Sheriff's office", "Bureau du Sheriff", "셰리프 사무소"],
    ),
    (
        "judge",
        "Judge",
        ["Judge & jury", "Juge et bourreau", "저지와 배심원"],
    ),
    (
        "bucky",
        "Bucky",
        ["Bucky business", "Affaires de Bucky", "버키 사업가"],
    ),
    (
        "odin",
        "Odin",
        ["Odin enjoyer", "Amateur d’Odin", "오딘 애호가"],
    ),
    (
        "ares",
        "Ares",
        ["Spray department", "Service arrosage", "난사 담당"],
    ),
    (
        "ghost",
        "Ghost",
        ["Ghost writer", "Écrivain au Ghost", "고스트 라이터"],
    ),
    (
        "classic",
        "Classic",
        ["Default menace", "Menace au Classic", "기본 총의 위협"],
    ),
    (
        "shorty",
        "Shorty",
        ["Shorty business", "Commerce de Shorty", "쇼티 사업가"],
    ),
    (
        "stinger",
        "Stinger",
        ["Stinger operation", "Opération Stinger", "스팅어 작전"],
    ),
    (
        "spectre",
        "Spectre",
        [
            "Spectre specialist",
            "Spécialiste du Spectre",
            "스펙터 전문가",
        ],
    ),
    (
        "guardian",
        "Guardian",
        ["Guardian angel", "Ange Guardian", "가디언 천사"],
    ),
    (
        "bulldog",
        "Bulldog",
        ["Bulldog believer", "Fidèle au Bulldog", "불독 신봉자"],
    ),
    (
        "frenzy",
        "Frenzy",
        ["Frenzy enjoyer", "Amateur de Frenzy", "프렌지 애호가"],
    ),
];
const T_ROUNDS: [&str; 3] = [
    "{{count}} recorded rounds with {{eliminations}} eliminations.",
    "{{count}} manches enregistrées avec {{eliminations}} éliminations.",
    "{{eliminations}}킬을 기록한 라운드 {{count}}회.",
];
const T_ROUNDS_ONE: [&str; 3] = [
    "{{count}} recorded round with {{eliminations}} eliminations.",
    "{{count}} manche enregistrée avec {{eliminations}} éliminations.",
    "{{eliminations}}킬을 기록한 라운드 {{count}}회.",
];
const T_HEAD: [&str; 3] = [
    "{{value1}}% head hits ({{head}} of {{hits}} landed hits).",
    "{{value1}} % d’impacts à la tête ({{head}} sur {{hits}} impacts).",
    "머리 명중 {{value1}}% (총 {{hits}}회 중 {{head}}회).",
];
const T_BODY: [&str; 3] = [
    "{{value1}}% body hits and {{value2}}% head hits across {{hits}} landed hits.",
    "{{value1}} % au corps et {{value2}} % à la tête sur {{hits}} impacts.",
    "총 {{hits}}회 적중 중 몸통 {{value1}}%, 머리 {{value2}}%.",
];
const T_ASSISTS: [&str; 3] = [
    "{{assists}} assists in {{rounds}} rounds ({{value3}} per round).",
    "{{assists}} assistances en {{rounds}} manches ({{value3}} par manche).",
    "{{rounds}}라운드에서 {{assists}}어시스트 (라운드당 {{value3}}회).",
];
const T_KD_UNDEFEATED: [&str; 3] = [
    "{{kills}} kills without a recorded death over {{rounds}} rounds.",
    "{{kills}} éliminations sans aucune mort enregistrée en {{rounds}} manches.",
    "{{rounds}}라운드에서 사망 기록 없이 {{kills}}킬.",
];
const T_KD: [&str; 3] = [
    "{{value1}} K/D ({{kills}} kills, {{deaths}} deaths) over {{rounds}} rounds.",
    "Ratio É/M de {{value1}} ({{kills}} éliminations, {{deaths}} morts) en {{rounds}} manches.",
    "{{rounds}}라운드에서 K/D {{value1}} ({{kills}}킬, {{deaths}}데스).",
];
const T_COMBAT: [&str; 3] = [
    "{{value1}} average combat score over {{rounds}} rounds.",
    "Score de combat moyen de {{value1}} en {{rounds}} manches.",
    "{{rounds}}라운드 평균 전투 점수 {{value1}}.",
];
const T_DAMAGE: [&str; 3] = [
    "{{value1}} damage per round across {{rounds}} rounds.",
    "{{value1}} dégâts par manche sur {{rounds}} manches.",
    "{{rounds}}라운드에서 라운드당 피해량 {{value1}}.",
];
const T_DEATHS: [&str; 3] = [
    "{{kills}} kills, {{deaths}} deaths and {{assists}} assists in {{rounds}} rounds ({{value5}} deaths per round).",
    "{{kills}} éliminations, {{deaths}} morts et {{assists}} assistances en {{rounds}} manches ({{value5}} morts par manche).",
    "{{rounds}}라운드에서 {{kills}}킬, {{deaths}}데스, {{assists}}어시스트 (라운드당 {{value5}}데스).",
];
const T_KILLS: [&str; 3] = ["{{count}} kills", "{{count}} éliminations", "{{count}}킬"];
const T_KILLS_ONE: [&str; 3] = ["{{count}} kill", "{{count}} élimination", "{{count}}킬"];
const T_A: [&str; 3] = [
    "{{count}} assists",
    "{{count}} assistances",
    "{{count}}어시스트",
];
const T_A_ONE: [&str; 3] = [
    "{{count}} assist",
    "{{count}} assistance",
    "{{count}}어시스트",
];
const T_ROUGH: [&str; 3] = [
    "{{kills}} and {{assists}} across {{rounds}} rounds ({{average}} combined per round).",
    "{{kills}} et {{assists}} en {{rounds}} manches ({{average}} au total par manche).",
    "{{rounds}}라운드에서 {{kills}}, {{assists}} (라운드당 합계 {{average}}회).",
];
const T_WINS: [&str; 3] = [
    "{{wins}} wins ({{value2}}% win rate).",
    "{{wins}} victoires ({{value2}} % de victoires).",
    "{{wins}}승 (승률 {{value2}}%).",
];
const T_QUEUE: [&str; 3] = [
    "{{count}} wins ({{percentage}}% win rate).",
    "{{count}} victoires ({{percentage}} % de victoires).",
    "{{count}}승 (승률 {{percentage}}%).",
];
const T_QUEUE_ONE: [&str; 3] = [
    "{{count}} win ({{percentage}}% win rate).",
    "{{count}} victoire ({{percentage}} % de victoires).",
    "{{count}}승 (승률 {{percentage}}%).",
];
const T_WEAPON: [&str; 3] = [
    "{{value1}} of {{kills}} eliminations used the {{value3}} ({{value4}}%).",
    "{{value1}} éliminations sur {{kills}} avec {{value3}} ({{value4}} %).",
    "{{kills}}킬 중 {{value1}}킬에 {{value3}} 사용 ({{value4}}%).",
];
const T_ORB: [&str; 3] = [
    "Five games, five donations. At this point you’re the enemy team’s ult subscription. Last five K/Ds, newest first: {{ratios}}. Every game: ≤0.60 K/D and ≥10 deaths.",
    "Cinq parties, cinq donations. À ce stade, t’es l’abonnement ulti de l’équipe adverse. Tes cinq derniers ratios É/M, du plus récent au plus ancien : {{ratios}}. Chaque partie : ratio ≤ 0,60 et au moins 10 morts.",
    "다섯 게임, 다섯 번의 기부. 이 정도면 상대 팀 궁극기 정기 구독권이네요. 최근 5게임 K/D(최신순): {{ratios}}. 매 게임 K/D 0.60 이하, 데스 10회 이상.",
];
const T_PAST: [&str; 3] = [
    "{{detail}} Across {{count}} recent games.",
    "{{detail}} Sur les {{count}} dernières parties.",
    "{{detail}} 최근 {{count}}게임 기준.",
];

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn report21_has_exact_evidence_order_and_locales() {
        let report: Value =
            serde_json::from_str(include_str!("../fixtures/valorant-abyss-report.json")).unwrap();
        let roster: Vec<_> = report["teams"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|team| team["players"].as_array().unwrap())
            .collect();
        assert_eq!(roster.len(), 10);
        let player = roster
            .iter()
            .copied()
            .find(|member| member["riotId"] == "Aur\u{e9}l\u{ef}ne#EUW")
            .unwrap();
        assert_eq!(player["agent"], "Omen");
        let tags = Tags::project(player);
        assert_eq!(tags.len(), 5);
        assert_eq!(
            tags.poster(1)
                .map(|p| (p.label(1), p.from_match()))
                .collect::<Vec<_>>(),
            [
                ("Jamais deux sans trois", true),
                ("Marchand de têtes", true),
                ("Problème certifié", true),
                ("Collectionneur de victoires", false)
            ]
        );
        assert_eq!(
            tags.poster(0).map(|p| p.label(0)).collect::<Vec<_>>(),
            [
                "Three's a crowd",
                "Headshot merchant",
                "Certified problem",
                "Win collector"
            ]
        );
        assert_eq!(
            tags.poster(2).map(|p| p.label(2)).collect::<Vec<_>>(),
            [
                "셋은 너무 많지",
                "헤드샷 장인",
                "공인 골칫거리",
                "승리 수집가"
            ]
        );
        let card = tags.card_tags().collect::<Vec<_>>();
        assert_eq!(card[0].label(1), "Marchand de têtes");
        assert!(!card[0].from_match());
        assert_eq!(
            card[1].detail(1),
            "1 manche enregistrée avec 3 éliminations."
        );
        assert_eq!(
            tags.poster(1).last().unwrap().detail(1),
            "4 victoires (80 % de victoires). Sur les 5 dernières parties."
        );
    }
    #[test]
    fn hidden_missing_or_malformed_evidence_does_not_invent_observations() {
        assert_eq!(
            Tags::project(
                &json!({"hidden":true,"stats":{"kills":21,"deaths":10,"roundsPlayed":20}})
            )
            .len(),
            0
        );
        let invalid = json!({"stats":{"kills":4,"roundsPlayed":2,"roundKills":[5,1],"headshots":30,"bodyshots":0},
          "overallStats":{"kills":99,"deaths":12,"assists":99,"roundsPlayed":90,"wins":3}});
        assert_eq!(Tags::project(&invalid).len(), 0);
        let poor_average = json!({"overallStats":{"kills":40,"deaths":94,"matchesPlayed":5,
            "recentKda":[{"kills":20,"deaths":20},{"kills":1,"deaths":20},{"kills":2,"deaths":20},
                         {"kills":3,"deaths":20},{"kills":4,"deaths":20}]}});
        assert_eq!(Tags::project(&poor_average).len(), 0);
    }
    #[test]
    fn actually_recorded_events_and_valid_weapon_record_win_their_categories() {
        let player = json!({"stats":{"kills":12,"deaths":3,"roundsPlayed":12,"headshots":0,"bodyshots":30,"legshots":0,
                     "roundKills":[5,1,1,1,1,1,1,1,0,0,0,0],"weaponUsage":[{"weapon":"Phantom","kills":8}]},
                     "overallStats":{"matchesPlayed":5,"wins":1,"kills":40,"deaths":94,
                         "recentKda":[{"kills":10,"deaths":20},{"kills":7,"deaths":18},{"kills":9,"deaths":19},
                                     {"kills":8,"deaths":17},{"kills":6,"deaths":20}]}});
        assert_eq!(
            Tags::project(&player)
                .iter()
                .map(|t| t.label(0))
                .collect::<Vec<_>>(),
            [
                "Lobby eviction",
                "Phantom loyalist",
                "Certified problem",
                "walking orb 🥀",
                "Queueing through it"
            ]
        );
    }
}
