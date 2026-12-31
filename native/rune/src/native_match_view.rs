//! Archived match formatting shared by preview and Reader. No data provider.
use crate::{
    native_ui::{body, subdued},
    theme as t,
};
use rune::{Color, El, col, el, row, text, tok::TextStyle};

#[derive(Clone, Copy, Debug, Default)]
pub struct CombatMetrics {
    pub kills: Option<f64>,
    pub deaths: Option<f64>,
    pub assists: Option<f64>,
    pub combat_score: Option<f64>,
    pub damage: Option<f64>,
    pub rounds: Option<f64>,
    pub headshots: Option<f64>,
    pub bodyshots: Option<f64>,
    pub legshots: Option<f64>,
}

#[derive(Clone, Copy)]
pub enum CombatMetric {
    KillDeath,
    CombatPerRound,
    DamagePerRound,
    HeadshotPercent,
}
impl CombatMetric {
    pub const COLUMNS: [(Self, &'static str); 3] = [
        (Self::KillDeath, "K/D"),
        (Self::CombatPerRound, "ACS"),
        (Self::DamagePerRound, "ADR"),
    ];
}

/// Preserve measured zeros, but never turn an absent entry into a zero.
pub fn kda(values: [Option<f64>; 3], separator: &str) -> Option<String> {
    if values.iter().all(Option::is_none) {
        return None;
    }
    Some(
        values
            .map(|value| value.map(|v| v.to_string()).unwrap_or_else(|| "-".into()))
            .join(separator),
    )
}

impl CombatMetrics {
    pub fn kda(self, separator: &str) -> Option<String> {
        kda([self.kills, self.deaths, self.assists], separator)
    }

    pub fn display(self, metric: CombatMetric, french: bool) -> Option<String> {
        let ratio = |n: Option<f64>, d: Option<f64>| {
            let (n, d) = (n?, d?);
            (d > 0.).then(|| n / d)
        };
        let (raw, digits, percent) = match metric {
            CombatMetric::KillDeath => (ratio(self.kills, self.deaths)?, 2, false),
            CombatMetric::CombatPerRound => (ratio(self.combat_score, self.rounds)?, 0, false),
            CombatMetric::DamagePerRound => (ratio(self.damage, self.rounds)?, 0, false),
            CombatMetric::HeadshotPercent => {
                let (h, b, l) = (self.headshots?, self.bodyshots?, self.legshots?);
                (100. * ratio(Some(h), Some(h + b + l))?, 0, true)
            }
        };
        if !raw.is_finite() || raw < 0. {
            return None;
        }
        let power = 10_f64.powi(digits as i32);
        let rounded = (raw * power).round() / power;
        let mut text = format!("{rounded:.digits$}");
        if digits > 0 {
            text.truncate(text.trim_end_matches('0').trim_end_matches('.').len());
        }
        if french {
            text = text.replace('.', ",");
        }
        if percent {
            text.push('%');
        }
        Some(text)
    }
}

/// A label/value presentation; neither cell knows who provided the data.
pub fn stat_cells(label: El, value: El) -> El {
    row()
        .w_full()
        .center_y()
        .gap(4.)
        .child(label)
        .child(el().grow(1.))
        .child(value)
}

pub fn stat(label: &'static str, value: String) -> El {
    stat_cells(subdued(label), body(value))
}

pub const VALORANT_TEAM_COLUMNS: usize = 5;

#[derive(Clone, Copy)]
pub enum CardTone {
    Own,
    Ally,
    Opponent,
    Neutral,
}

pub fn report_copy(value: impl Into<String>, size: f32, weight: f32, dim: bool) -> El {
    text(value.into())
        .font(TextStyle::new(size, weight))
        .color(if dim { t::secondary() } else { t::primary() })
}

pub fn report_board(key: impl Into<String>) -> El {
    col().key(key.into()).w_full().gap(8.)
}

pub fn team_roster(key: impl Into<String>) -> El {
    row().key(key.into()).w_full().gap(8.)
}

pub fn team_section(
    key: impl Into<String>,
    label: impl Into<String>,
    title: impl Into<String>,
    meta: Option<String>,
    score: Option<String>,
    rows: impl IntoIterator<Item = El>,
) -> El {
    let mut heading = row().h(28.).px(4.).w_full().center_y().gap(10.).child(
        report_copy(title, 11.4, 700., false)
            .role("heading")
            .level(2),
    );
    if let Some(meta) = meta {
        heading = heading.child(report_copy(meta, 9.7, 450., true));
    }
    heading = heading.child(el().grow(1.));
    if let Some(score) = score {
        heading = heading.child(report_copy(score, 12., 720., false));
    }
    rows.into_iter().fold(
        col()
            .key(key.into())
            .role("group")
            .label(label.into())
            .w_full()
            .gap(4.)
            .child(heading),
        |team, roster| team.child(roster),
    )
}

pub fn player_card(key: impl Into<String>, label: impl Into<String>, tone: CardTone) -> El {
    let (fill, frame) = match tone {
        CardTone::Own => (0x112131, 0x223b53),
        CardTone::Ally => (0x0d1d19, 0x1b3731),
        CardTone::Opponent => (0x211417, 0x402729),
        CardTone::Neutral => (0x17181b, 0x2e3036),
    };
    col()
        .key(key.into())
        .role("group")
        .label(label.into())
        .grow(1.)
        .flex_basis(0.)
        .min_w(0.)
        .h(231.)
        .shrink_by(0.)
        .clip_rounded(0.)
        .fill(Color::srgb(fill))
        .border(1., Color::srgb(frame))
}

pub fn player_body() -> El {
    col().w_full().h_full().px(17.).pt(15.).gap(4.)
}

pub fn player_identity(key: impl Into<String>, label: &str) -> El {
    row()
        .key(key.into())
        .label(label.to_owned())
        .h(22.)
        .w_full()
        .center_y()
        .child(
            report_copy(label, 12.5, 700., false)
                .font(
                    TextStyle::new(12.5, 700.)
                        .family(rune::tok::Family::Named(
                            "Bahnschrift, Arial Narrow, Segoe UI",
                        ))
                        .variations("'wdth' 75")
                        .tracking(-0.2),
                )
                .w_full()
                .truncate(),
        )
}

pub fn metric_row(label: &str, global: &str, local: &str, header: bool) -> El {
    let size = if header { 9.5 } else { 11.3 };
    let weight = if header { 400. } else { 660. };
    row()
        .w_full()
        .h(18.5)
        .gap(4.)
        .center_y()
        .child(
            report_copy(label, 9.5, 450., true)
                .grow(1.)
                .min_w(0.)
                .truncate(),
        )
        .child(
            row()
                .w(42.)
                .shrink_by(0.)
                .justify_end()
                .child(report_copy(global, size, weight, header)),
        )
        .child(
            row()
                .w(49.)
                .shrink_by(0.)
                .justify_end()
                .child(report_copy(local, size, weight, header)),
        )
}

pub fn valorant_stats(kda: &str, overall: &str, local: &str, label: Option<String>) -> El {
    let mut strip = stat_cells(
        report_copy("K/D/A", 10., 430., false),
        report_copy(kda, 12.3, 720., false),
    )
    .h(25.);
    if let Some(label) = label {
        strip = strip.label(label);
    }
    col()
        .w_full()
        .gap(1.)
        .child(el().w_full().h(1.).fill(Color::srgba(0xece8e147)))
        .child(strip)
        .child(metric_row("Stats", overall, local, true))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LiveFormat {
    Valorant,
    League,
    Tft,
}

impl LiveFormat {
    pub fn row_height(self) -> f32 {
        match self {
            Self::Valorant => 56.,
            Self::League => 36.,
            Self::Tft => 42.,
        }
    }

    pub fn widths(self) -> &'static [f32] {
        match self {
            Self::Valorant => &[1., 88., 38., 38., 38.],
            Self::League => &[110., 85., 60., 60., 60.],
            Self::Tft => &[42., 64., 62.],
        }
    }

    pub fn team_heading(self) -> f32 {
        if self == Self::Valorant { 48. } else { 42. }
    }

    pub fn metric_heading(self) -> f32 {
        if self == Self::Valorant { 32. } else { 27. }
    }
}

pub fn live_team(key: impl Into<String>, label: &str, tone: Color, heading_height: f32) -> El {
    crate::native_ui::panel()
        .key(key.into())
        .fill(t::card())
        .role("list")
        .label(label.to_owned())
        .child(
            row()
                .w_full()
                .h(heading_height)
                .center_y()
                .px(12.)
                .fill(tone)
                .child(report_copy(label.to_uppercase(), 14., 700., false)),
        )
}

pub fn live_metric_cells(
    values: impl IntoIterator<Item = String>,
    widths: &[f32],
    header: bool,
) -> El {
    values
        .into_iter()
        .zip(widths)
        .fold(row().gap(4.).center_y(), |line, (value, w)| {
            line.child(row().w(*w).px(4.).center_y().child(if header {
                subdued(value)
            } else {
                body(value)
            }))
        })
}

pub fn live_paired(compact: bool) -> El {
    row().w_full().gap(if compact { 12. } else { 20. })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn measures_are_localized_and_preserve_missing_or_zero() {
        let stats = CombatMetrics {
            kills: Some(24.),
            deaths: Some(13.),
            assists: Some(6.),
            combat_score: Some(6678.),
            damage: Some(4977.),
            rounds: Some(21.),
            headshots: Some(19.),
            bodyshots: Some(42.),
            legshots: Some(0.),
        };
        assert_eq!(stats.kda(" / ").as_deref(), Some("24 / 13 / 6"));
        assert_eq!(
            stats.display(CombatMetric::KillDeath, true).as_deref(),
            Some("1,85")
        );
        assert_eq!(
            stats
                .display(CombatMetric::CombatPerRound, false)
                .as_deref(),
            Some("318")
        );
        assert_eq!(
            stats
                .display(CombatMetric::DamagePerRound, false)
                .as_deref(),
            Some("237")
        );
        assert_eq!(
            stats
                .display(CombatMetric::HeadshotPercent, false)
                .as_deref(),
            Some("31%")
        );
        let zero = CombatMetrics {
            kills: Some(0.),
            deaths: Some(0.),
            combat_score: Some(0.),
            rounds: Some(1.),
            ..Default::default()
        };
        assert_eq!(zero.kda("/").as_deref(), Some("0/0/-"));
        assert!(zero.display(CombatMetric::KillDeath, true).is_none());
        assert_eq!(
            zero.display(CombatMetric::CombatPerRound, true).as_deref(),
            Some("0")
        );
        assert!(CombatMetrics::default().kda("/").is_none());
    }
}
