//! Authorized match snapshots. The daily host owns refresh and privacy settings.
use super::{Locale, ReadSurface, status};
use crate::{
    native_match_view::{self as shared, CombatMetric, LiveFormat},
    native_ui::{action_chrome, panel, subdued},
    product_live_snapshot::{Board, LiveState, Player, Stats, Team, TeamKind},
    theme as t,
};
use rune::{Color, El, Pixels, ScrollSpec, SurfaceFit, Tx, col, el, row, text, tok::TextStyle};
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
    sync::OnceLock,
};

#[cfg(feature="daily")]
#[path="product_lobby_view.rs"]
mod lobby;

#[cfg(feature = "daily")]
pub(super) fn game_mode(l: Locale, name: &str) -> &str {
    lobby::mode(l, name)
}

#[cfg(feature = "daily")]
#[path = "daily_live_stats.rs"]
mod daily_stats;

#[cfg(feature = "daily")]
#[path = "daily_live_profile.rs"]
mod profile;
#[cfg(feature = "daily")]
pub(super) use profile::overlay as profile_overlay;

pub(super) const ENTRY: &str = "product-live-entry";
pub(super) const HEADING: &str = "product-live-heading";

pub(super) fn label(l: Locale) -> &'static str {
    l.text(["Current match", "Partie en cours", "현재 경기"])
}

#[cfg(feature = "daily")]
fn privacy(s: &ReadSurface) -> El {
    use crate::native_lucide::{Glyph, icon};
    use crate::product_bridge::dev::Action;
    if !s.reader.is_dev_read_only() { return el().w(0.); }
    let enabled = s.reader.aliases();
    let label = s.locale.text(["Streamer Mode", "Mode streamer", "스트리머 모드"]);
    let disabled = s.reader.dev_busy() || s.reader.loading();
    let mut rail = row().size(32., 18.).px(3.).radius(10.).center_y()
        .fill(if enabled { t::success() } else { t::muted() }).border(1.,t::edge());
    if enabled { rail = rail.child(el().grow(1.)); }
    let control = action_chrome().key("live-streamer").role("switch").label(label).help(label)
        .checked(enabled).aria_disabled(disabled).focusable(!disabled)
        .h(34.).px(6.).gap(8.).fill(Color::TRANSPARENT)
        .child(icon(if enabled {Glyph::EyeOff} else {Glyph::Eye}, 16.,
            if enabled {t::success()} else {t::secondary()}))
        .child(rail.child(el().size(12.,12.).radius(6.).fill(if enabled {t::body()} else {t::primary()})));
    if disabled { return control; }
    control.on_press(|s: &mut ReadSurface| {
        s.send_dev(Action::Preference("streamerMode", !s.reader.aliases()));
    })
}

// UI-only state. It contains no identities, measurements, or cached receipts.
// A view-generation token makes queued callbacks from a previous snapshot inert.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Sort {
    #[default]
    Source,
    Kills,
    Acs,
    Adr,
    Cs,
    Gold,
    Standing,
    Health,
    Units,
}
impl Sort {
    fn choices(format: LiveFormat) -> &'static [Self] {
        match format {
            LiveFormat::Valorant => &[Self::Source, Self::Kills, Self::Acs, Self::Adr],
            LiveFormat::League => &[Self::Source, Self::Kills, Self::Cs, Self::Gold],
            LiveFormat::Tft => &[Self::Source, Self::Standing, Self::Health, Self::Units],
        }
    }
    fn key(self) -> &'static str {
        match self {
            Self::Source => "source",
            Self::Kills => "kills",
            Self::Acs => "acs",
            Self::Adr => "adr",
            Self::Cs => "cs",
            Self::Gold => "gold",
            Self::Standing => "standing",
            Self::Health => "health",
            Self::Units => "units",
        }
    }
    fn name(self, l: Locale) -> &'static str {
        match self {
            Self::Source => l.text(["Original", "Ordre initial", "원래 순서"]),
            Self::Kills => l.text(["Kills", "Kills", "처치"]),
            Self::Acs => "ACS",
            Self::Adr => "ADR",
            Self::Cs => "CS",
            Self::Gold => l.text(["Gold", "Or", "골드"]),
            Self::Standing => l.text(["Standing", "Classement", "순위"]),
            Self::Health => l.text(["HP", "PV", "체력"]),
            Self::Units => l.text(["Board", "Plateau", "필드"]),
        }
    }
    fn value(self, p: &Player, _recent: bool) -> Option<f64> {
        if p.hidden {
            return None;
        }
        #[cfg(feature = "daily")]
        if _recent {
            let profile = p.profile.as_ref()?;
            let Stats::Valorant(v) = &profile.history else { return None; };
            return match self {
                Self::Kills => Some(v.kills? / f64::from(profile.games?)),
                Self::Acs => average(v.combat_score, v.rounds),
                Self::Adr => average(v.damage, v.rounds),
                _ => None,
            };
        }
        match (self, &p.stats) {
            (Self::Kills, Stats::Valorant(v)) => v.kills,
            (Self::Kills, Stats::League { kda, .. }) => kda[0],
            (Self::Acs, Stats::Valorant(v)) => average(v.combat_score, v.rounds),
            (Self::Adr, Stats::Valorant(v)) => average(v.damage, v.rounds),
            (Self::Cs, Stats::League { cs, .. }) => cs.map(f64::from),
            (Self::Gold, Stats::League { gold, .. }) => gold.map(f64::from),
            (Self::Standing, Stats::Tft { standing, .. }) => standing.map(f64::from),
            (Self::Health, Stats::Tft { health, .. }) => *health,
            (Self::Units, Stats::Tft { units, .. }) => units.map(f64::from),
            _ => None,
        }
    }
}
fn average(total: Option<f64>, rounds: Option<f64>) -> Option<f64> {
    let (t, r) = (total?, rounds?);
    (r > 0.).then(|| t / r).filter(|n| n.is_finite())
}

#[derive(Default)]
pub(super) struct Interaction {
    generation: u64,
    sort: Sort,
    #[cfg(feature = "daily")]
    prefer_recent: bool,
    #[cfg(feature = "daily")]
    profile: Option<u8>,
    expanded: BTreeSet<u8>,
    // Numeric display ordinals only. A receipt change calls clear().
    manual_order: BTreeMap<usize, Vec<u8>>,
    move_state: MoveState,
}
#[derive(Default)]
enum MoveState {
    #[default]
    Idle,
    Keyboard {
        team: usize,
        player: u8,
        previous: Option<Vec<u8>>,
    },
    Dragging(DragSource),
}
#[derive(Clone, Copy, PartialEq, Eq)]
struct DragSource {
    generation: u64,
    format: LiveFormat,
    team: usize,
    player: u8,
}
impl Interaction {
    fn cancel_move(&mut self) {
        if let MoveState::Keyboard { team, previous, .. } = std::mem::take(&mut self.move_state) {
            match previous {
                Some(order) => {
                    self.manual_order.insert(team, order);
                }
                None => {
                    self.manual_order.remove(&team);
                }
            }
        }
    }
    fn reset_order(&mut self) {
        self.manual_order.clear();
        self.move_state = MoveState::Idle;
    }
}
impl Interaction {
    pub(super) fn clear(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        #[cfg(feature = "daily")]
        { self.prefer_recent = false; self.profile = None; }
        self.sort = Sort::Source;
        self.expanded.clear();
        self.reset_order();
    }
}
#[cfg(feature = "daily")]
pub(super) fn profile_open(s: &ReadSurface) -> bool {
    profile::visible(s)
}

#[cfg(feature = "daily")]
pub(super) fn drop_expired_profile(s: &mut ReadSurface) {
    if s.live_interaction.profile.is_some() && !profile::visible(s) {
        s.live_interaction.profile = None;
    }
}
#[derive(Clone, Copy)]
struct StatSource {
    current: bool,
    recent: bool,
    #[cfg(feature = "daily")]
    history: bool,
}
impl StatSource {
    fn for_board(board: &Board, _ui: &Interaction) -> Self {
        let current = board.teams.iter().flat_map(|t| &t.players).any(|p| p.stats.valorant_present());
        #[cfg(feature = "daily")]
        let history = board.format == LiveFormat::Valorant && board.phase == "live"
            && board.teams.iter().flat_map(|t| &t.players).any(|p| {
                !p.hidden && p.profile.as_ref().is_some_and(|v| v.loading || v.history.valorant_present())
            });
        Self {
            current,
            #[cfg(feature = "daily")]
            history,
            #[cfg(feature = "daily")]
            recent: history && (!current || _ui.prefer_recent),
            #[cfg(not(feature = "daily"))]
            recent: false,
        }
    }

    fn visible(self) -> bool { self.current || self.recent }
}
fn roster(team: &Team, sort: Sort, recent: bool) -> Vec<&Player> {
    let mut players = team.players.iter().collect::<Vec<_>>();
    if sort != Sort::Source {
        players.sort_by(|a, b| match (sort.value(a, recent), sort.value(b, recent)) {
            (Some(a), Some(b)) => {
                if sort == Sort::Standing {
                    a.total_cmp(&b)
                } else {
                    b.total_cmp(&a)
                }
            }
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        });
    }
    players
}
fn displayed_roster<'a>(team: &'a Team, index: usize, ui: &Interaction) -> Vec<&'a Player> {
    ordered_roster(team, index, ui, false)
}
fn ordered_roster<'a>(team: &'a Team, index: usize, ui: &Interaction, recent: bool) -> Vec<&'a Player> {
    let mut players = roster(team, ui.sort, recent);
    if let Some(order) = ui.manual_order.get(&index) {
        if order.len() == players.len() && players.iter().all(|p| order.contains(&p.number)) {
            players.sort_by_key(|p| order.iter().position(|&n| n == p.number));
        }
    }
    players
}
fn can_order(team: &Team, stale: bool) -> bool {
    !stale
        && team.kind != TeamKind::Unassigned
        && team.players.iter().filter(|p| !p.hidden).count() >= 2
}
fn order_for(s: &ReadSurface, source: DragSource) -> Option<(Vec<u8>, Vec<u8>)> {
    if !s.transport_available || s.live_interaction.generation != source.generation {
        return None;
    }
    s.reader
        .with_live(|state| {
            let board = match state {
                LiveState::Ready(board) => board,
                #[cfg(feature="daily")]
                LiveState::Lobby(board) => board,
                _ => return None,
            };
            let team = board.teams.get(source.team)?;
            if board.format != source.format || !can_order(team, board.stale) {
                return None;
            }
            let recent = StatSource::for_board(board, &s.live_interaction).recent;
            let players = ordered_roster(team, source.team, &s.live_interaction, recent);
            let visible = players
                .iter()
                .filter(|p| !p.hidden)
                .map(|p| p.number)
                .collect::<Vec<_>>();
            if !visible.contains(&source.player) {
                return None;
            }
            Some((players.iter().map(|p| p.number).collect(), visible))
        })
        .flatten()
}
fn move_to(s: &mut ReadSurface, source: DragSource, destination: usize, tx: &mut Tx) -> bool {
    let Some((mut all, mut visible)) = order_for(s, source) else {
        return false;
    };
    let Some(from) = visible.iter().position(|&p| p == source.player) else {
        return false;
    };
    if from == destination || destination >= visible.len() {
        return false;
    }
    // Hidden rows remain at their existing visual slots, and there is no
    // operation to move a row between groups or to identify any participant.
    let slots = all
        .iter()
        .enumerate()
        .filter(|(_, n)| visible.contains(n))
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    visible.remove(from);
    visible.insert(destination, source.player);
    for (slot, player) in slots.into_iter().zip(&visible) {
        all[slot] = *player;
    }
    s.live_interaction.manual_order.insert(source.team, all);
    let label = match s.locale {
        Locale::Fr => format!("Position {} sur {}", destination + 1, visible.len()),
        Locale::Ko => format!("{}명 중 {}번째 위치", visible.len(), destination + 1),
        _ => format!("Position {} of {}", destination + 1, visible.len()),
    };
    tx.announce(label, rune::LiveRegion::Polite);
    tx.instant();
    tx.focus_when_shown_in(
        super::ROOT,
        format!("product-live-reorder-{}", source.player),
        tx.focus_visible(),
    );
    true
}
fn order_selected(ui: &Interaction, source: DragSource) -> bool {
    matches!(ui.move_state, MoveState::Keyboard {team, player, ..} if team==source.team && player==source.player)
}
static ORDER_ICON: rune::Icon = rune::Icon {
    name: "peaks-product-live-order-grip",
    view: 24.,
    body: r#"<path d="M9 5h.02M15 5h.02M9 12h.02M15 12h.02M9 19h.02M15 19h.02" fill="none" stroke="currentColor" stroke-width="3.3" stroke-linecap="round"/>"#,
};
fn order_control(
    l: Locale,
    format: LiveFormat,
    team: usize,
    p: &Player,
    ui: &Interaction,
    allowed: bool,
    width: f32,
) -> El {
    if !allowed || p.hidden {
        return el().w(width).h(24.).shrink_by(0.).a11y_hidden();
    }
    let source = DragSource {
        generation: ui.generation,
        format,
        team,
        player: p.number,
    };
    let selected = order_selected(ui, source);
    action_chrome().key(format!("product-live-reorder-{}",p.number))
        .label(format!("{} {}", l.text(["Reorder", "Réordonner", "순서 변경"]), player_name(l,p)))
        .help(l.text(["Drag within the same team, or press Enter to select, arrows to move, Enter to place, Escape to cancel.",
            "Glisser dans la même équipe, ou Entrée pour sélectionner, flèches pour déplacer, Entrée pour placer, Échap pour annuler.",
            "같은 팀에서 드래그하거나 Enter로 선택, 방향키로 이동, Enter로 완료, Esc로 취소."]))
        .w(width).h(24.).px(0.).shrink_by(0.).checked(selected).cursor(rune::Cursor::Grab)
        .fill(if selected {t::muted()} else {Color::srgba(0)})
        .child(rune::icon(&ORDER_ICON,13.).color(if selected {t::accent()} else {t::secondary()}).a11y_hidden())
        .on_press(move |s:&mut ReadSurface,tx:&mut Tx| {
            if order_for(s,source).is_none() {return;}
            if order_selected(&s.live_interaction,source) {
                s.live_interaction.move_state=MoveState::Idle;
                tx.announce(s.locale.text(["Order confirmed", "Ordre confirmé", "순서 확정"]), rune::LiveRegion::Polite);
            } else {
                s.live_interaction.move_state=MoveState::Keyboard{team,player:source.player,previous:s.live_interaction.manual_order.get(&team).cloned()};
                tx.announce(s.locale.text(["Player selected; use arrows to move", "Joueur sélectionné ; utiliser les flèches", "플레이어 선택됨. 방향키로 이동"]), rune::LiveRegion::Polite);
            }
            tx.focus_when_shown_in(super::ROOT,format!("product-live-reorder-{}",source.player),tx.focus_visible());
        })
        .on_key(move |s:&mut ReadSurface,ev:&rune::KeyEvent,tx:&mut Tx| {
            if !order_selected(&s.live_interaction,source) || ev.mods.shift || ev.mods.alt || ev.mods.ctrl || ev.mods.cmd {return false;}
            let Some((_,visible))=order_for(s,source) else{return false;};
            let Some(from)=visible.iter().position(|&n|n==source.player) else{return false;};
            let target=match ev.key {
                rune::Key::Left | rune::Key::Up => from.saturating_sub(1),
                rune::Key::Right | rune::Key::Down => (from+1).min(visible.len()-1),
                rune::Key::Home=>0,
                rune::Key::End=>visible.len()-1,
                rune::Key::Escape=>{
                    s.live_interaction.cancel_move();tx.instant();
                    tx.announce(s.locale.text(["Move cancelled", "Déplacement annulé", "이동 취소됨"]),rune::LiveRegion::Polite);
                    tx.focus_when_shown_in(super::ROOT,format!("product-live-reorder-{}",source.player),true);
                    return true;
                }
                _=>return false,
            };
            move_to(s,source,target,tx);
            true
        })
        .on_drag_payload(move |s:&ReadSurface| order_for(s,source).map(|_|rune::DragPayload::new(source)))
        .drag_preview_label(l.text(["Move within team", "Déplacer dans l'équipe", "팀 내 이동"]))
        .on_payload_drag_start(|s:&mut ReadSurface,payload,_|{
            if let Some(source)=payload.downcast_ref::<DragSource>() && order_for(s,*source).is_some() {
                s.live_interaction.move_state=MoveState::Dragging(*source);
            }
        })
        .on_payload_drag_end(move |s:&mut ReadSurface,_,_|{
            if matches!(s.live_interaction.move_state,MoveState::Dragging(current) if current==source) {
                s.live_interaction.move_state=MoveState::Idle;
            }
        })
}
fn drop_position(s: &ReadSurface, source: DragSource, team: usize, target: u8) -> Option<usize> {
    if team != source.team
        || target == source.player
        || !matches!(s.live_interaction.move_state,MoveState::Dragging(current) if current==source)
    {
        return None;
    }
    let (_, visible) = order_for(s, source)?;
    visible.iter().position(|&n| n == target)
}
fn drop_target(el: El, team: usize, target: u8, allowed: bool) -> El {
    if !allowed {
        return el;
    }
    el.accepts_payload(move |s: &ReadSurface, payload| {
        payload
            .downcast_ref::<DragSource>()
            .is_some_and(|source| drop_position(s, *source, team, target).is_some())
    })
    .on_payload_drop_as(move |s: &mut ReadSurface, source: &DragSource, _, tx| {
        if let Some(position) = drop_position(s, *source, team, target) {
            move_to(s, *source, position, tx);
            s.live_interaction.move_state = MoveState::Idle;
        }
    })
}
fn has_detail(p: &Player) -> bool {
    if p.hidden {
        return false;
    }
    #[cfg(feature = "daily")]
    if p.profile.as_ref().is_some_and(|v| v.history.valorant_present()) { return true; }
    match &p.stats {
        Stats::Valorant(v) => [
            v.kills,
            v.deaths,
            v.assists,
            v.combat_score,
            v.damage,
            v.rounds,
            v.headshots,
            v.bodyshots,
            v.legshots,
        ]
        .iter()
        .any(Option::is_some),
        Stats::League {
            kda,
            level,
            cs,
            gold,
        } => kda.iter().any(Option::is_some) || [level, cs, gold].iter().any(|v| v.is_some()),
        Stats::Tft {
            standing,
            health,
            units,
        } => standing.is_some() || health.is_some() || units.is_some(),
        Stats::Missing => false,
    }
}
fn guarded(
    s: &ReadSurface,
    generation: u64,
    format: LiveFormat,
    test: impl FnOnce(&Board) -> bool,
) -> bool {
    s.transport_available
        && s.live_interaction.generation == generation
        && s.reader.with_live(|state| match state {
            LiveState::Ready(board) if board.format == format => test(board),
            _ => false,
        }) == Some(true)
}
fn sort_bar(l: Locale, data: &Board, ui: &Interaction, compact: bool) -> El {
    let mut buttons = row().gap(4.).center_y().w_full();
    let source = StatSource::for_board(data, ui);
    for &sort in Sort::choices(data.format) {
        let title = sort.name(l);
        let generation = ui.generation;
        let format = data.format;
        let selected = ui.sort == sort;
        let enabled = sort == Sort::Source
            || data
                .teams
                .iter()
                .flat_map(|t| &t.players)
                .any(|p| sort.value(p, source.recent).is_some());
        let chrome = if enabled {
            crate::native_ui::selected_action_chrome(selected)
        } else {
            row().center().aria_disabled(true)
        };
        let mut button = chrome
            .key(format!("product-live-sort-{}", sort.key()))
            .label(title)
            .h(30.)
            .px(if compact { 6. } else { 10. })
            .radius(8.)
            .fill(if selected { t::accent() } else { t::muted() })
            .checked(selected)
            .focusable(enabled)
            .child(copy(
                title,
                12.,
                600.,
                if selected {
                    t::body()
                } else if enabled {
                    t::primary()
                } else {
                    t::secondary()
                },
            ));
        if enabled {
            button = button.on_press(move |s: &mut ReadSurface, tx: &mut Tx| {
                if guarded(s, generation, format, |b| {
                    Sort::choices(b.format).contains(&sort)
                        && (sort == Sort::Source
                            || b.teams
                                .iter()
                                .flat_map(|t| &t.players)
                                .any(|p| sort.value(p, StatSource::for_board(b, &s.live_interaction).recent).is_some()))
                }) {
                    s.live_interaction.sort = sort;
                    s.live_interaction.reset_order();
                    tx.instant();
                    tx.focus_when_shown_in(
                        super::ROOT,
                        format!("product-live-sort-{}", sort.key()),
                        tx.focus_visible(),
                    );
                }
            });
        }
        buttons = buttons.child(button);
    }
    if !ui.manual_order.is_empty() {
        let generation = ui.generation;
        let format = data.format;
        buttons = buttons.child(
            action_chrome()
                .key("product-live-order-reset")
                .label(l.text(["Reset order", "Réinitialiser l'ordre", "순서 초기화"]))
                .h(30.)
                .px(8.)
                .child(copy(
                    l.text(["Reset", "Réinitialiser", "초기화"]),
                    12.,
                    600.,
                    t::primary(),
                ))
                .on_press(move |s: &mut ReadSurface, tx: &mut Tx| {
                    if guarded(s, generation, format, |b| !b.stale) {
                        s.live_interaction.reset_order();
                        tx.instant();
                        tx.focus_when_shown_in(
                            super::ROOT,
                            format!("product-live-sort-{}", s.live_interaction.sort.key()),
                            tx.focus_visible(),
                        );
                    }
                }),
        );
    }
    #[cfg(feature = "daily")]
    if let Some(toggle) = daily_stats::controls(l, source, ui.generation) {
        if compact {
            buttons = col().w_full().gap(6.).child(buttons).child(toggle);
        } else {
            buttons = buttons.child(el().grow(1.)).child(toggle);
        }
    }
    buttons.role("group").label(l.text([
            "Sort within teams",
            "Trier par équipe",
            "팀 안에서 정렬",
        ]))
}
fn expand(l: Locale, format: LiveFormat, p: &Player, ui: &Interaction, size: f32) -> El {
    if !has_detail(p) {
        return el().w(size).h(24.).shrink_by(0.).a11y_hidden();
    }
    let open = ui.expanded.contains(&p.number);
    let number = p.number;
    let generation = ui.generation;
    let label = format!(
        "{} {}",
        if open {
            l.text([
                "Hide statistics for",
                "Masquer les statistiques de",
                "통계 닫기",
            ])
        } else {
            l.text([
                "Show statistics for",
                "Afficher les statistiques de",
                "통계 열기",
            ])
        },
        player_name(l, p)
    );
    action_chrome()
        .key(format!("product-live-expand-{number}"))
        .label(label)
        .w(size)
        .h(24.)
        .px(0.)
        .radius(6.)
        .shrink_by(0.)
        .expanded(open)
        .fill(if open { t::muted() } else { Color::srgba(0) })
        .child(peaks_rune_glyph(open))
        .on_press(move |s: &mut ReadSurface, tx: &mut Tx| {
            if guarded(s, generation, format, |b| {
                b.teams
                    .iter()
                    .flat_map(|t| &t.players)
                    .any(|p| p.number == number && has_detail(p))
            }) {
                if !s.live_interaction.expanded.remove(&number) {
                    // Electron's VAL scoreboard keeps disclosure state per row
                    // so multiple compared players can be visible at once.
                    // TFT scouting and our compact League cards remain single.
                    if format != LiveFormat::Valorant {
                        s.live_interaction.expanded.clear();
                    }
                    s.live_interaction.expanded.insert(number);
                }
                tx.instant();
                tx.focus_when_shown_in(
                    super::ROOT,
                    format!("product-live-expand-{number}"),
                    tx.focus_visible(),
                );
            }
        })
}
fn peaks_rune_glyph(open: bool) -> El {
    use crate::native_shell_glyphs::{Glyph, icon};
    icon(
        if open {
            Glyph::ChevronUp
        } else {
            Glyph::ChevronDown
        },
        13.,
        t::secondary(),
    )
}
fn detail(l: Locale, p: &Player) -> El {
    let mut facts = Vec::<(&'static str, String)>::new();
    let fr = matches!(l, Locale::Fr);
    let num = |n: Option<f64>| display(n).replace('.', if fr { "," } else { "." });
    match &p.stats {
        Stats::Valorant(v) => {
            for (name, value) in [
                (l.text(["Kills", "Kills", "처치"]), v.kills),
                (l.text(["Deaths", "Morts", "사망"]), v.deaths),
                (l.text(["Assists", "Assistances", "도움"]), v.assists),
                (
                    l.text(["Combat score", "Score de combat", "전투 점수"]),
                    v.combat_score,
                ),
                (l.text(["Damage", "Dégâts", "피해"]), v.damage),
                (
                    l.text(["Rounds played", "Manches jouées", "라운드"]),
                    v.rounds,
                ),
                (
                    l.text(["Head hits", "Tirs à la tête", "헤드샷"]),
                    v.headshots,
                ),
                (
                    l.text(["Body hits", "Tirs au corps", "몸통 명중"]),
                    v.bodyshots,
                ),
                (
                    l.text(["Leg hits", "Tirs aux jambes", "다리 명중"]),
                    v.legshots,
                ),
            ] {
                facts.push((name, num(value)));
            }
            for (name, metric) in [
                ("K/D", CombatMetric::KillDeath),
                ("ACS", CombatMetric::CombatPerRound),
                ("ADR", CombatMetric::DamagePerRound),
                ("HS%", CombatMetric::HeadshotPercent),
            ] {
                facts.push((name, v.display(metric, fr).unwrap_or_else(|| "—".into())));
            }
        }
        Stats::League {
            kda,
            level,
            cs,
            gold,
        } => {
            for (name, value) in [
                (l.text(["Kills", "Kills", "처치"]), kda[0]),
                (l.text(["Deaths", "Morts", "사망"]), kda[1]),
                (l.text(["Assists", "Assistances", "도움"]), kda[2]),
            ] {
                facts.push((name, num(value)));
            }
            facts.extend([
                (l.text(["Level", "Niveau", "레벨"]), display(*level)),
                ("CS", display(*cs)),
                (l.text(["Gold", "Or", "골드"]), display(*gold)),
            ]);
        }
        Stats::Tft {
            standing,
            health,
            units,
        } => {
            facts.extend([
                (
                    l.text(["Current standing", "Position actuelle", "현재 순위"]),
                    display(*standing),
                ),
                (l.text(["Health", "Points de vie", "체력"]), num(*health)),
                (
                    l.text(["Board units", "Unités sur le plateau", "필드 유닛"]),
                    display(*units),
                ),
            ]);
        }
        Stats::Missing => {}
    }
    let mut content = col()
        .key(format!("product-live-detail-{}", p.number))
        .role("region")
        .label(player_name(l, p))
        .w_full()
        .fill(t::surface())
        .px(12.)
        .py(10.)
        .gap(6.)
        .child(copy(
            l.text([
                "Current match statistics",
                "Statistiques de la partie",
                "현재 경기 통계",
            ]),
            12.,
            650.,
            t::primary(),
        ));
    // Electron omits detail fields without data. Do not present an arbitrary
    // zero or fill disclosure panels with placeholders; measured zero is retained.
    // Values are still read directly from the authorized snapshot.
    facts.retain(|(_, value)| !matches!(value.as_str(), "-" | "—"));
    for pair in facts.chunks(2) {
        let mut line = row().w_full().gap(8.);
        for (name, value) in pair {
            line = line.child(
                col()
                    .grow(1.)
                    .min_w(0.)
                    .gap(2.)
                    .child(subdued(*name).truncate())
                    .child(copy(value.clone(), 13., 620., t::primary())),
            );
        }
        content = content.child(line);
    }
    content
}

fn metric_names(format: LiveFormat, l: Locale) -> [&'static str; 5] {
    match format {
        LiveFormat::Valorant => ["", "K/D/A", "ACS", "ADR", "HS%"],
        LiveFormat::League => [
            l.text(["Champion", "Champion", "챔피언"]),
            "K/D/A",
            l.text(["Lv.", "Niv.", "레벨"]),
            "CS",
            l.text(["Gold", "Or", "골드"]),
        ],
        LiveFormat::Tft => [
            "#",
            l.text(["HP", "PV", "체력"]),
            l.text(["Board", "Plateau", "전장"]),
            "",
            "",
        ],
    }
}

fn display<T: ToString>(number: Option<T>) -> String {
    number
        .map(|value| value.to_string())
        .unwrap_or_else(|| "—".into())
}

fn cells(stats: &Stats, format: LiveFormat, l: Locale) -> Vec<String> {
    let french = matches!(l, Locale::Fr);
    match stats {
        Stats::Valorant(stats) => {
            let metric = |item| stats.display(item, french).unwrap_or_else(|| "—".into());
            vec![
                String::new(),
                stats.kda("/").unwrap_or_else(|| "—".into()),
                metric(CombatMetric::CombatPerRound),
                metric(CombatMetric::DamagePerRound),
                metric(CombatMetric::HeadshotPercent),
            ]
        }
        Stats::League {
            kda,
            level,
            cs,
            gold,
        } => vec![
            "—".into(),
            shared::kda(*kda, "/").unwrap_or_else(|| "—".into()),
            display(*level),
            display(*cs),
            display(*gold),
        ],
        Stats::Tft {
            standing,
            health,
            units,
        } => {
            let health = display(*health);
            vec![
                display(*standing),
                if french {
                    health.replace('.', ",")
                } else {
                    health
                },
                display(*units),
            ]
        }
        Stats::Missing => vec!["—".into(); format.widths().len()],
    }
}

// Paint only the already projected snapshot; these fixed marks are the same
// immutable assets used by the Electron header, not a player's identity.
pub(super) fn mark(format: LiveFormat, size: f32) -> El {
    static VAL: OnceLock<Pixels> = OnceLock::new();
    static LOL: OnceLock<Pixels> = OnceLock::new();
    static TFT: OnceLock<Pixels> = OnceLock::new();
    let (slot, bytes): (_, &[u8]) = match format {
        LiveFormat::Valorant => (
            &VAL,
            include_bytes!("../../../src/renderer/assets/account-icons/valorant.png"),
        ),
        LiveFormat::League => (&LOL, include_bytes!("../assets/game-marks/league.png")),
        LiveFormat::Tft => (&TFT, include_bytes!("../assets/game-marks/tft.png")),
    };
    let pixels = slot.get_or_init(|| {
        rune::image::png_rgba_bytes(bytes)
            .map(|(w, h, rgba)| Pixels::from_rgba(w, h, rgba))
            .unwrap_or_else(Pixels::new)
    });
    el().size(size, size)
        .shrink_by(0.)
        .a11y_hidden()
        .pixels_fit(pixels, SurfaceFit::Fit)
}

fn copy(value: impl Into<String>, size: f32, weight: f32, color: Color) -> El {
    text(value.into())
        .font(TextStyle::new(size, weight))
        .color(color)
}

fn heading(title: &str) -> El {
    copy(title, 26., 700., t::primary())
        .key(HEADING)
        .role("heading")
        .focusable(true)
        .tab_index(-1)
        .min_w(0.)
        .truncate()
}

fn latest(l: Locale) -> &'static str {
    #[cfg(feature = "dev-vault")]
    {return l.text(["Last received state", "Dernier état reçu", "마지막으로 받은 상태"]);}
    #[cfg(not(feature = "dev-vault"))]
    l.text([
        "Last received state. No automatic updates here.",
        "Dernier état reçu. Pas d'actualisation automatique ici.",
        "마지막으로 받은 상태입니다. 자동 갱신하지 않습니다.",
    ])
}
fn rule() -> El {
    el().w_full()
        .h(1.)
        .fill(Color::srgb(0x28292b))
        .a11y_hidden()
}

const ALLY: u32 = 0x99f6e4;
const ENEMY: u32 = 0xff6776;
const GOLD: u32 = 0xf1d792;
fn team_side(data: &Board, index: usize) -> Option<bool> {
    if data.format == LiveFormat::Tft || data.teams.get(index).is_some_and(|t|t.kind==TeamKind::Standings) {
        return None;
    }
    let own = data
        .teams
        .iter()
        .position(|team| team.players.iter().any(|p| p.own))?;
    if own == index {
        Some(true)
    } else if data.teams.len() == 2 {
        Some(false)
    } else {
        None
    }
}
fn team_name(
    l: Locale,
    team: &crate::product_live_snapshot::Team,
    side: Option<bool>,
    index: usize,
) -> String {
    match team.kind {
        TeamKind::Standings => l.text(["Standings", "Classement", "순위"]).to_owned(),
        TeamKind::Duo(n) => format!("{} {n}", l.text(["Duo", "Duo", "듀오"])),
        TeamKind::Unassigned => l
            .text([
                "Unassigned players",
                "Joueurs non assignés",
                "미배정 플레이어",
            ])
            .to_owned(),
        TeamKind::Team => match side {
            Some(true) => l.text(["Your team", "Ton équipe", "내 팀"]).to_owned(),
            Some(false) => l.text(["Opponents", "Adversaires", "상대 팀"]).to_owned(),
            None => format!("{} {}", l.text(["Team", "Équipe", "팀"]), index + 1),
        },
    }
}
fn player_name(l: Locale, p: &crate::product_live_snapshot::Player) -> String {
    #[cfg(feature="dev-vault")]
    if let Some(id)=p.character{
        let character=id.entry().names[if l==Locale::Fr{1}else if l==Locale::En{0}else{2}];
        return p.display.as_ref().map(|name|format!("{character}  /  {name}")).unwrap_or_else(||character.to_owned());
    }
    #[cfg(feature="dev-vault")]
    if let Some(name)=&p.display{return name.clone();}
    let who = if p.hidden {
        l.text(["Hidden player", "Joueur masqué", "숨긴 플레이어"])
    } else if p.own {
        l.text(["You", "Vous", "나"])
    } else {
        l.text(["Player", "Joueur", "플레이어"])
    };
    format!("{who} {}", p.number)
}
fn team_colors(side: Option<bool>) -> (Color, Color) {
    match side {
        Some(true) => (Color::srgb(ALLY), Color::srgb(0x142824)),
        Some(false) => (Color::srgb(ENEMY), Color::srgb(0x311e23)),
        None => (t::secondary(), t::muted()),
    }
}
fn player_glyph(hidden: bool, color: Color, size: f32) -> El {
    // This is the generic unavailable-player silhouette, not guessed art.
    let glyph = if hidden {
        super::settings_view::Glyph::Eye
    } else {
        super::settings_view::Glyph::Players
    };
    el().size(size, size)
        .center()
        .a11y_hidden()
        .child(super::settings_view::icon(glyph, color))
}

fn header(l: Locale, data: &Board, compact: bool, order: &[usize], locked: bool, controls: Option<El>) -> El {
    let game = match data.format {
        LiveFormat::Valorant => "VALORANT",
        LiveFormat::League => "League of Legends",
        LiveFormat::Tft => "Teamfight Tactics",
    };
    let title = data.map.unwrap_or(game);
    let subtitle = if data.map.is_some() { game } else { label(l) };
    #[cfg(feature="daily")]
    let subtitle = data.mode.as_deref().map(|name|lobby::mode(l,name)).unwrap_or(subtitle);
    let identity = row()
        .min_w(0.)
        .grow(1.)
        .gap(12.)
        .center_y()
        .child(mark(data.format, 36.))
        .child(
            col()
                .grow(1.)
                .min_w(0.)
                .gap(2.)
                .child(heading(title))
                .child(subdued(subtitle)),
        );
    let mut telemetry = row().gap(10.).center_y().justify_end();
    #[cfg(feature="daily")]
    if let Some(time) = &data.elapsed {
        telemetry = telemetry
            .child(crate::native_lucide::icon(crate::native_lucide::Glyph::Clock3, 15., t::secondary()))
            .child(copy(time,14.,600.,t::primary()));
    }
    let players = data.teams.iter().flat_map(|t| t.players.iter());
    let count = players.clone().count();
    let health = players
        .map(|p| {
            if p.hidden {
                None
            } else if let Stats::Tft { health, .. } = &p.stats {
                *health
            } else {
                None
            }
        })
        .collect::<Option<Vec<_>>>();
    let amount = if data.format == LiveFormat::Tft
        && count >= 8
        && let Some(hp) = health
    {
        format!("{}/{}", hp.iter().filter(|v| **v > 0.).count(), count)
    } else {
        count.to_string()
    };
    telemetry = telemetry
        .child(super::settings_view::icon(
            super::settings_view::Glyph::Players,
            t::secondary(),
        ))
        .child(copy(amount, 12., 500., t::secondary()))
        .child(el().w(1.).h(18.).fill(t::edge()));
    let color = Color::srgb(if data.stale { 0xcfb887 } else { 0x8ab7a0 });
    if locked && !data.stale {
        telemetry = telemetry.child(copy(l.text(["Live", "En direct", "진행 중"]), 13., 650., color));
    } else {
        telemetry = telemetry.child(el().size(6., 6.).radius(3.).fill(color).a11y_hidden());
    }
    if data.stale {
        telemetry = telemetry.child(copy(
            l.text([
                "Awaiting update",
                "En attente de mise à jour",
                "업데이트 대기 중",
            ]),
            12.,
            500.,
            color,
        ));
    }
    let daily = controls.is_some();
    if let Some(actions) = controls {
        telemetry = telemetry.child(actions);
    }
    let mut first = row().w_full().center_y().gap(12.).child(identity);
    if let [a, b] = order
        && let (Some(a), Some(b)) = (data.teams[*a].score, data.teams[*b].score)
    {
        first = if daily && team_side(data, order[0]) == Some(true) {
            first.child(row().gap(8.).center_y()
                .child(copy(a.to_string(),28.,800.,Color::srgb(ALLY)))
                .child(copy(":",24.,600.,t::secondary()))
                .child(copy(b.to_string(),28.,800.,Color::srgb(ENEMY))))
        } else {
            first.child(copy(format!("{a} : {b}"), 28., 800., t::primary()))
        };
    }
    if compact {
        col()
            .w_full()
            .px(20.)
            .py(16.)
            .gap(10.)
            .child(first)
            .child(telemetry)
    } else {
        first.child(telemetry.grow(1.)).px(24.).h(80.)
    }
}

fn metric(l: Locale, value: &str, width: f32, head: bool, weight: f32) -> El {
    let mut box_ = row().w(width).shrink_by(0.).center();
    if head {
        let description = match value {
            "K/D/A" => l.text([
                "Kills / Deaths / Assists",
                "Kills / Morts / Assistances",
                "킬 / 데스 / 어시스트",
            ]),
            "ACS" => l.text([
                "Average combat score",
                "Score de combat moyen",
                "평균 전투 점수",
            ]),
            "ADR" => l.text([
                "Average damage per round",
                "Dégâts moyens par manche",
                "라운드당 평균 피해량",
            ]),
            "HS%" => l.text([
                "Headshot percentage",
                "Pourcentage de tirs à la tête",
                "헤드샷 비율",
            ]),
            _ => value,
        };
        box_ = box_.role("columnheader").label(value).help(description);
    }
    box_.child(copy(
        value,
        if head { 11.5 } else { 13. },
        weight,
        if head || value == "—" {
            t::secondary()
        } else {
            t::primary()
        },
    ))
}
fn val_group(
    s: &ReadSurface,
    team: &crate::product_live_snapshot::Team,
    index: usize,
    side: Option<bool>,
    source: StatSource,
    width: f32,
    stale: bool,
    ui: &Interaction,
) -> El {
    let l = s.locale;
    let show_stats = source.visible();
    let reorderable = can_order(team, stale);
    let title = team_name(l, team, side, index);
    let (ink, wash) = team_colors(side);
    let mut group = col()
        .key(format!("product-live-team-{index}"))
        .role("list")
        .label(title.clone())
        .w_full()
        .child(el().w_full().h(1.).fill(ink))
        .child(
            row().w_full().h(47.).center_y().px(16.).fill(wash).child(
                copy(title.to_uppercase(), 22., 800., ink)
                    .font(TextStyle::new(22., 800.).family(rune::tok::Family::Named("Barlow Condensed")))
                    .grow(1.)
                    .min_w(0.)
                    .truncate(),
            ),
        );
    // Hide the same lower-priority columns as the Electron roster. They
    // stay available in each player's expanded current and recent stats.
    let columns = if width > 476. { 4 } else if width > 420. { 3 } else { 2 };
    let widths = [if source.recent { 104. } else { 86. }, 38., 42., 42.];
    let widths = &widths[..columns];
    if show_stats {
        let labels = metric_names(LiveFormat::Valorant, l);
        let mut band = row()
            .w_full()
            .h(32.)
            .center_y()
            .gap(3.)
            .fill(t::surface())
            .child(el().grow(1.));
        for (i, &w) in widths.iter().enumerate() {
            band = band.child(metric(l, labels[i + 1], w, true, 600.));
        }
        group = group.child(band.child(el().w(if reorderable { 47. } else { 24. })));
    }
    for p in ordered_roster(team, index, ui, source.recent) {
        let name = player_name(l, p);
        let avatar = player_glyph(p.hidden, ink, 44.).fill(wash).h(56.);
        #[cfg(feature="daily")]
        let avatar = p.character.and_then(|id|s.portraits.get(id))
            .map(|image| el().size(44., 56.).fill(wash)
                .pixels_fit(image.pixels(), SurfaceFit::Fill))
            .unwrap_or(avatar);
        let identity = copy(name.clone(), 13., 650., t::primary()).min_w(0.).truncate().help(name.clone());
        #[cfg(feature="daily")]
        let identity = if s.reader.is_dev_read_only() && !p.hidden {
            daily_stats::identity(s, team, p, &name, ink, width, stale)
        } else { identity };
        let mut line = row()
            .key(format!("product-live-player-{}", p.number))
            .role("group")
            .label(name.clone())
            .w_full()
            .h(56.)
            .gap(3.)
            .center_y()
            .fill(if p.own {
                Color::srgb(0x182b26)
            } else {
                t::card()
            })
            .child(avatar.shrink_by(0.))
            .child(identity.grow(1.));
        if show_stats && !p.hidden {
            #[cfg(feature = "daily")]
            let values = if source.recent { daily_stats::cells(l, p) }
                else { cells(&p.stats, LiveFormat::Valorant, l) };
            #[cfg(not(feature = "daily"))]
            let values = cells(&p.stats, LiveFormat::Valorant, l);
            for (i, &w) in widths.iter().enumerate() {
                line = line.child(metric(
                    l,
                    &values[i + 1],
                    w,
                    false,
                    if i <= 1 { 760. } else { 500. },
                ));
            }
        }
        if reorderable {
            line = line.child(order_control(
                l,
                LiveFormat::Valorant,
                index,
                p,
                ui,
                true,
                22.,
            ));
        }
        line = line.child(expand(l, LiveFormat::Valorant, p, ui, 22.));
        group =
            group
                .child(rule())
                .child(drop_target(line, index, p.number, reorderable && !p.hidden));
        if ui.expanded.contains(&p.number) && has_detail(p) {
            if p.stats.valorant_present() || !source.recent {
                group = group.child(detail(l, p));
            }
            #[cfg(feature = "daily")]
            if let Some(recent) = daily_stats::breakdown(l, p) {
                group = group.child(recent);
            }
        }
    }
    group.child(rule())
}

// LoL's Electron roster is a responsive grid of team cards (not the VAL table).
// Display only the current measured fields; ranks/portrait/aggregate statistics
// are unavailable in this projection and aren't fabricated as placeholders.
fn league_group(
    s: &ReadSurface,
    team: &crate::product_live_snapshot::Team,
    index: usize,
    side: Option<bool>,
    width: f32,
    stale: bool,
    ui: &Interaction,
) -> El {
    let l = s.locale;
    let reorderable = can_order(team, stale);
    let title = team_name(l, team, side, index);
    let (_, wash) = team_colors(side);
    let mut head = row()
        .w_full()
        .center_y()
        .gap(12.)
        .px(4.)
        .h(28.)
        .child(copy(title.clone(), 16., 650., t::primary()))
        .child(subdued(format!(
            "{} {}",
            team.players.len(),
            l.text(["players", "joueurs", "플레이어"])
        )))
        .child(el().grow(1.));
    if let Some(score) = team.score {
        head = head.child(copy(score.to_string(), 19., 750., t::primary()));
    }
    let mut section = col()
        .key(format!("product-live-team-{index}"))
        .role("list")
        .label(title)
        .w_full()
        .gap(12.)
        .child(head);
    let cols = ((width + 12.) / 192.).floor().max(1.) as usize;
    let cols = cols.min(team.players.len()).min(6);
    let card_width = (width - 12. * cols.saturating_sub(1) as f32) / cols.max(1) as f32;
    let ordered = displayed_roster(team, index, ui);
    for chunk in ordered.chunks(cols.max(1)) {
        let mut cards = row().w_full().gap(12.);
        let mut selected = None;
        for &player in chunk {
            let name = player_name(l, player);
            let (ink, background) = if player.hidden {
                (t::secondary(), t::card())
            } else if player.own {
                (Color::srgb(0x9cc7fc), Color::srgb(0x132635))
            } else {
                let (ink, _) = team_colors(side);
                (ink, wash)
            };
            let identity = copy(name.clone(), 16., 700., t::primary()).w_full().truncate();
            #[cfg(feature = "daily")]
            let identity = profile::link(s, player, identity, stale);
            let mut card = col()
                .key(format!("product-live-player-{}", player.number))
                .role("group")
                .label(name.clone())
                .w(card_width.max(1.))
                .shrink_by(0.)
                .px(14.)
                .py(12.)
                .gap(8.)
                .h(206.)
                .fill(background)
                .border(1., t::edge())
                .child(copy(
                    if player.hidden {
                        l.text(["PRIVATE PLAYER", "JOUEUR MASQUÉ", "숨긴 플레이어"])
                    } else if player.own {
                        l.text(["YOU", "TOI", "나"])
                    } else if side == Some(true) {
                        l.text(["ALLY", "ALLIÉ", "아군"])
                    } else if side == Some(false) {
                        l.text(["OPPONENT", "ADVERSAIRE", "상대"])
                    } else {
                        l.text(["PLAYER", "JOUEUR", "플레이어"])
                    },
                    11.,
                    700.,
                    ink,
                ))
                .child(identity)
                .child(rule());
            if !player.hidden {
                let c = cells(&player.stats, LiveFormat::League, l);
                card = card
                    .child(copy("K/D/A", 11., 550., t::secondary()))
                    .child(copy(c[1].clone(), 19., 760., t::primary()));
                for (i, title) in metric_names(LiveFormat::League, l)
                    .into_iter()
                    .enumerate()
                    .skip(2)
                {
                    card = card.child(
                        row()
                            .w_full()
                            .h(18.)
                            .center_y()
                            .justify_between()
                            .child(copy(title, 12., 500., t::secondary()))
                            .child(copy(c[i].clone(), 13., 650., t::primary())),
                    );
                }
            } else {
                card = card.child(subdued(l.text([
                    "Statistics unavailable",
                    "Statistiques indisponibles",
                    "통계 없음",
                ])));
            }
            // Keep the 206pt card envelope and never cover numeric rows.
            // Its short side-label leaves a reserved upper-right action slot.
            let action = expand(l, LiveFormat::League, player, ui, 24.)
                .absolute((card_width - 36.).max(0.), 6.);
            card = card.child(action);
            if reorderable {
                card = card.child(
                    order_control(l, LiveFormat::League, index, player, ui, true, 22.)
                        .absolute((card_width - 60.).max(0.), 6.),
                );
            }
            cards = cards.child(drop_target(
                card,
                index,
                player.number,
                reorderable && !player.hidden,
            ));
            if ui.expanded.contains(&player.number) && has_detail(player) {
                selected = Some(player);
            }
        }
        section = section.child(cards);
        if let Some(player) = selected {
            section = section.child(detail(l, player));
        }
    }
    section
}

fn tft_group(
    s: &ReadSurface,
    team: &crate::product_live_snapshot::Team,
    index: usize,
    scale: f64,
    width: f32,
    stale: bool,
    ui: &Interaction,
) -> El {
    let l = s.locale;
    let reorderable = can_order(team, stale);
    let title = team_name(l, team, None, index);
    let hp_width = (width * 0.30).clamp(94., 250.);
    let board_width = (width * 0.13).clamp(68., 120.);
    let mut group = col()
        .key(format!("product-live-team-{index}"))
        .role("list")
        .label(title.clone())
        .w_full()
        .radius(8.)
        .border(1., t::edge())
        .clip_rounded(8.)
        .fill(t::surface());
    if team.kind != TeamKind::Standings {
        group = group.child(
            row()
                .w_full()
                .h(34.)
                .px(16.)
                .center_y()
                .fill(t::muted())
                .child(copy(title, 13., 650., t::secondary())),
        );
    }
    group = group.child(
        row()
            .w_full()
            .h(40.)
            .center_y()
            .gap(8.)
            .px(10.)
            .fill(Color::srgb(0x1b1712))
            .child(metric(l, "#", 42., true, 650.))
            .child(
                copy(
                    l.text(["Player", "Joueur", "플레이어"]),
                    12.,
                    650.,
                    t::secondary(),
                )
                .grow(1.)
                .min_w(0.),
            )
            .child(metric(
                l,
                l.text(["HP", "PV", "체력"]),
                hp_width,
                true,
                650.,
            ))
            .child(metric(
                l,
                l.text(["Board", "Plateau", "필드"]),
                board_width,
                true,
                650.,
            ))
            .child(el().w(if reorderable { 54. } else { 24. })),
    );
    for p in displayed_roster(team, index, ui) {
        let name = player_name(l, p);
        let values = cells(&p.stats, LiveFormat::Tft, l);
        let (standing, hp) = match &p.stats {
            Stats::Tft {
                standing, health, ..
            } if !p.hidden => (*standing, *health),
            _ => (None, None),
        };
        let standing_color = Color::srgb(match standing {
            Some(1) => GOLD,
            Some(2) => 0xe9eff6,
            Some(3) => 0xdfaf79,
            _ => 0xa5a8b0,
        });
        let identity = copy(name.clone(), 13., 650., if hp == Some(0.) {
            t::secondary()
        } else {
            t::primary()
        }).min_w(0.).truncate();
        #[cfg(feature = "daily")]
        let identity = profile::link(s, p, identity, stale);
        let mut line = row()
            .key(format!("product-live-player-{}", p.number))
            .role("group")
            .label(name.clone())
            .w_full()
            .h(42.)
            .center_y()
            .gap(8.)
            .px(10.)
            .fill(if p.own {
                Color::srgb(0x232018)
            } else {
                t::surface()
            })
            .child(row().w(42.).shrink_by(0.).center().child(copy(
                if p.hidden { "" } else { &values[0] },
                20.,
                800.,
                standing_color,
            )))
            .child(identity.grow(1.));
        if !p.hidden {
            let mut health = row()
                .w(hp_width)
                .shrink_by(0.)
                .center_y()
                .gap(8.)
                .child(copy(values[1].clone(), 12., 650., t::primary()).w(38.));
            if let Some(hp) = hp {
                let bar_w = (hp_width - 46.).max(1.);
                health = health.child(
                    row()
                        .w(bar_w)
                        .h(6.)
                        .radius(3.)
                        .clip_rounded(3.)
                        .fill(Color::srgb(0x404040))
                        .a11y_hidden()
                        .child(
                            el().w((bar_w * (hp / scale).clamp(0., 1.) as f32).max(0.))
                                .h(6.)
                                .fill(Color::srgb(if hp > 0. && hp <= scale / 4. {
                                    0xcfb887
                                } else {
                                    0x90c9a3
                                })),
                        ),
                );
            }
            line = line
                .child(health)
                .child(metric(l, &values[2], board_width, false, 650.));
        }
        line = line.child(expand(l, LiveFormat::Tft, p, ui, 24.));
        if reorderable {
            line = line.child(order_control(l, LiveFormat::Tft, index, p, ui, true, 22.));
        }
        group =
            group
                .child(rule())
                .child(drop_target(line, index, p.number, reorderable && !p.hidden));
        if ui.expanded.contains(&p.number) && has_detail(p) {
            group = group.child(detail(l, p));
        }
    }
    group
}

fn scoreboard(s: &ReadSurface, data: &Board) -> El {
    let l = s.locale;
    let ui = &s.live_interaction;
    let outer_width = rune::memo::layout_with("product-live-board", |r| r[2]).unwrap_or(820.);
    let compact = outer_width < 630.;
    let pad = if compact { 16. } else { 24. };
    let width = (outer_width - pad * 2.).max(1.);
    let mut order = (0..data.teams.len()).collect::<Vec<_>>();
    // Electron shows the locally owned team first. Only the visual ordering is
    // changed; player ordinal/receipt is preserved.
    if data.format != LiveFormat::Tft {
        order.sort_by_key(|i| team_side(data, *i) != Some(true));
    }
    let mut body = col()
        .w_full()
        .px(pad)
        .py(20.)
        .gap(12.);
    #[cfg(feature = "daily")]
    let controls = s.reader.is_dev_read_only().then(|| privacy(s));
    #[cfg(not(feature = "daily"))]
    let controls = None;
    if controls.is_none() {
        body = body.child(subdued(latest(l)));
    }
    body = body.child(sort_bar(l,data,ui,compact));
    let mut groups = shared::live_paired(width <= 924.);
    let source = StatSource::for_board(data, ui);
    let pair = data.format == LiveFormat::Valorant && data.teams.len() == 2
        && width >= 728.;
    let column_width = if pair {
        (width - if width <= 924. { 12. } else { 20. }) / 2.
    } else { width };
    // Electron uses 100 as the ordinary TFT health scale. Mode is not projected;
    // use its ordinary scale, expanded for measured values >100, and no bar for unknown HP.
    let scale = data
        .teams
        .iter()
        .flat_map(|team| team.players.iter())
        .filter_map(|p| {
            if !p.hidden
                && let Stats::Tft { health, .. } = &p.stats
            {
                *health
            } else {
                None
            }
        })
        .fold(100.0_f64, f64::max);
    for &index in &order {
        let team = &data.teams[index];
        let side = team_side(data, index);
        let group = match data.format {
            LiveFormat::Valorant => val_group(s, team, index, side, source, column_width, data.stale, ui),
            LiveFormat::League => league_group(s, team, index, side, width, data.stale, ui),
            LiveFormat::Tft => tft_group(s, team, index, scale, width, data.stale, ui),
        };
        if pair {
            groups = groups.child(group.w(0.).grow(1.).min_w(0.));
        } else {
            body = body.child(group);
        }
    }
    if pair {
        body = body.child(groups);
    }
    col()
        .key("product-live-board")
        .w_full()
        .child(header(l, data, compact, &order, false, controls))
        .child(rule())
        .child(body)
}

/// A scrollable scoreboard without profile links, sort or drag controls.
/// The protected editor stays mounted in the separate fixed window header.
#[cfg(feature = "daily")]
pub(super) fn locked_board(l: Locale, data: &Board, width: f32) -> El {
    let mut order: Vec<_> = (0..data.teams.len()).collect();
    if data.format != LiveFormat::Tft {
        order.sort_by_key(|i| team_side(data, *i) != Some(true));
    }
    let paired = width >= 1000. && order.len() == 2 && data.format != LiveFormat::Tft;
    let mut groups = if paired { row() } else { col() }.w_full().gap(16.).shrink_by(0.);
    let labels = metric_names(data.format, l);
    let columns: &[(usize, f32)] = match data.format {
        LiveFormat::Valorant => &[(1, 84.), (2, 48.), (3, 48.), (4, 48.)],
        LiveFormat::League => &[(1, 84.), (2, 44.), (3, 46.), (4, 64.)],
        LiveFormat::Tft => &[(0, 52.), (1, 68.), (2, 82.)],
    };
    let teams: Vec<_> = data.teams.iter().map(|team| {
        team.players.iter().map(|p| cells(&p.stats, data.format, l)).collect::<Vec<_>>()
    }).collect();
    let visible: Vec<_> = columns.iter().copied().filter(|(i, _)|
        teams.iter().flatten().any(|c| !matches!(c[*i].as_str(), "" | "—"))
    ).collect();
    for &index in &order {
        let team = &data.teams[index];
        let side = team_side(data, index);
        let (ink, wash) = team_colors(side);
        let title = team_name(l, team, side, index);
        let mut band = row().w_full().h(42.).center_y().px(14.).fill(wash)
            .child(copy(title.clone(), 14., 650., ink).grow(1.));
        for &(i, w) in &visible {
            band = band.child(metric(l, labels[i], w, true, 600.));
        }
        let mut section = col().role("list").label(title).min_w(0.).child(band);
        for (player, values) in team.players.iter().zip(&teams[index]) {
            let name = player_name(l, player);
            let mut line = row().key(format!("locked-player-{}", player.number))
                .role("listitem").label(name.clone()).w_full().h(48.).px(14.).center_y()
                .fill(if player.own { t::muted() } else { t::surface() })
                .child(copy(name, 14., if player.own { 700. } else { 500. },
                    if player.own { t::accent() } else { t::primary() })
                    .min_w(0.).grow(1.).truncate());
            if !player.hidden {
                for &(i, w) in &visible {
                    line = line.child(metric(l, &values[i], w, false, 600.));
                }
            }
            section = section.child(rule()).child(line);
        }
        groups = groups.child(if paired { section.w(0.).grow(1.) } else { section.w_full() });
    }
    col().key("locked-live-board").role("region").label(label(l))
        .grow(1.).min_h(0.).w_full().px(28.)
        .child(header(l, data, width < 650., &order, true, None))
        .child(col().w_full().grow(1.).min_h(0.)
            .scroll(ScrollSpec { stick_bottom: false }).child(groups))
}

fn standby(l: Locale, daily: bool) -> El {
    let content = if daily { col() } else { panel() };
    let content = content
        .w_full()
        .grow(1.)
        .min_h(0.)
        .center()
        .gap(16.)
        .child(
            crate::native_standby_radar::standby_radar(),
        )
        .child(copy(
            l.text([
                "No active session",
                "Aucune session active",
                "활성 세션 없음",
            ]),
            24.,
            650.,
            t::primary(),
        ));
    let content = if daily {
        content.key("product-live-empty").role("status")
    } else {
        content.child(status(
            "product-live-empty",
            l.text([
                "No match in the last state.",
                "Aucune partie dans le dernier état.",
                "마지막 상태에 경기가 없습니다.",
            ]),
        ))
    };
    let content = content.child(
            row()
                .center()
                .gap(20.)
                .child(mark(LiveFormat::Valorant, 32.))
                .child(mark(LiveFormat::League, 32.))
                .child(mark(LiveFormat::Tft, 32.)),
        );
    if daily { content } else { content.child(subdued(latest(l))) }
}

pub(super) fn view(s: &ReadSurface) -> El {
    let l = s.locale;
    #[cfg(feature = "daily")]
    let daily = s.reader.is_dev_read_only();
    #[cfg(not(feature = "daily"))]
    let daily = false;
    let heading_row = || {
        let line = row().w_full().h(80.).px(24.).center_y().child(heading(label(l)));
        #[cfg(feature="daily")]
        let line = line.child(el().grow(1.)).child(privacy(s));
        line
    };
    let page = panel()
        .key("product-live")
        .role("region")
        .label(label(l))
        .grow(1.)
        .min_h(0.)
        .fill(t::surface())
        .clip_rounded(16.)
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    let content = s
        .reader
        .with_live(|live| match live {
            LiveState::Ready(data) => scoreboard(s, data),
            #[cfg(feature="daily")]
            LiveState::Lobby(board) => lobby::view(s, board),
            #[cfg(feature="daily")]
            LiveState::Waiting => col().w_full().grow(1.).center().gap(12.)
                .child(heading_row()).child(el().grow(1.))
                .child(crate::native_standby_radar::standby_radar())
                .child(status("product-live-waiting", l.text([
                    "Waiting for players", "En attente des joueurs", "플레이어 대기 중",
                ])))
                .child(subdued(l.text([
                    "Player details will appear when the game shares the roster.",
                    "Les joueurs apparaîtront dès que le jeu partagera la liste.",
                    "게임에서 명단을 공유하면 플레이어 정보가 표시됩니다.",
                ])).wrap()).child(el().grow(1.)),
            LiveState::Empty => col()
                .w_full()
                .grow(1.)
                .min_h(0.)
                .child(heading_row())
                .child(rule())
                .child(standby(l, daily)),
            LiveState::Unavailable => col()
                .w_full()
                .gap(12.)
                .px(24.)
                .py(16.)
                .child(heading(label(l)))
                .child(subdued(latest(l)))
                .child(unavailable(l)),
        })
        .unwrap_or_else(|| {
            col()
                .w_full()
                .gap(12.)
                .px(24.)
                .py(16.)
                .child(heading(label(l)))
                .child(unavailable(l))
        });
    page.child(content)
}

fn unavailable(l: Locale) -> El {
    status(
        "product-live-unavailable",
        l.text([
            "Match snapshot unavailable.",
            "État de la partie indisponible.",
            "경기 상태를 확인할 수 없습니다.",
        ]),
    )
}
