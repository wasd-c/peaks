//! Local ordering for one authorized synthetic roster. The only persisted
//! state in this module is memory owned by the current preview surface.
use std::sync::Arc;

type Order = Vec<Vec<usize>>;

#[derive(Clone, Eq, PartialEq)]
pub(crate) struct Scope {
    pub(crate) match_id: Option<String>,
    pub(crate) map: String,
    pub(crate) mode: String,
    pub(crate) teams: Vec<(String, Vec<(String, bool)>)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Notice {
    Selected(usize),
    Placed(usize),
    Moved(usize, usize),
    Cancelled,
    Reset,
}

#[derive(Clone, Copy)]
pub(crate) enum Step {
    Previous,
    Next,
    First,
    Last,
    Cancel,
}

struct Selection {
    team: usize,
    player: usize,
    original: Order,
}

/// Only board and row coordinates travel in Rune's in-app payload. This is
/// not a card identity, a URI, or an OS data transfer.
#[derive(Clone)]
pub(crate) struct DragSource {
    generation: Arc<()>,
    team: usize,
    player: usize,
}
impl DragSource {
    pub(crate) fn player(&self) -> usize {
        self.player
    }

    fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.generation, &other.generation)
            && self.team == other.team
            && self.player == other.player
    }
}

struct InFlight {
    source: DragSource,
    hover: Option<usize>,
}

struct Board {
    scope: Arc<Scope>,
    generation: Arc<()>,
    drag: Option<InFlight>,
    suggested: Order,
    anchors: Vec<usize>,
    manual: Option<Order>,
    selected: Option<Selection>,
}

impl Board {
    fn current(&self) -> &Order {
        self.manual.as_ref().unwrap_or(&self.suggested)
    }

    fn position(&self, team: usize, player: usize) -> Option<(usize, usize)> {
        let group = self.current().get(team)?;
        Some((group.iter().position(|&id| id == player)?, group.len()))
    }
}

#[derive(Default)]
pub(crate) struct OrderState(Option<Board>);

fn valid(scope: &Scope, suggested: &Order) -> bool {
    if scope.teams.len() != 2 || suggested.len() != scope.teams.len() {
        return false;
    }
    let mut offset = 0;
    for ((_, players), team) in scope.teams.iter().zip(suggested) {
        let count = players.len();
        if !(2..=5).contains(&count) || team.len() != count {
            return false;
        }
        let mut members = team.clone();
        members.sort_unstable();
        if !members.into_iter().eq(offset..offset + count) {
            return false;
        }
        offset += count;
    }
    true
}

impl OrderState {
    pub(crate) fn clear(&mut self) {
        self.0 = None;
    }

    pub(crate) fn sync(&mut self, scope: Option<&Arc<Scope>>, suggested: Order) {
        let Some(scope) = scope.filter(|scope| valid(scope, &suggested)) else {
            return self.clear();
        };
        if let Some(prior) = self
            .0
            .as_mut()
            .filter(|b| b.scope.as_ref() == scope.as_ref())
        {
            prior.suggested = suggested;
            return;
        }
        let anchors = suggested.iter().flatten().copied().collect();
        self.0 = Some(Board {
            scope: scope.clone(),
            generation: Arc::new(()),
            drag: None,
            suggested,
            anchors,
            manual: None,
            selected: None,
        });
    }

    pub(crate) fn matches(&self, scope: Option<&Arc<Scope>>) -> bool {
        self.0
            .as_ref()
            .zip(scope)
            .is_some_and(|(b, s)| b.scope.as_ref() == s.as_ref())
    }

    pub(crate) fn anchor(&self, raw: usize) -> Option<usize> {
        self.0.as_ref()?.anchors.iter().position(|&n| n == raw)
    }

    pub(crate) fn team(&self, team: usize) -> Option<&[usize]> {
        self.0.as_ref()?.current().get(team).map(Vec::as_slice)
    }

    pub(crate) fn position(&self, team: usize, player: usize) -> Option<(usize, usize)> {
        self.0.as_ref()?.position(team, player)
    }

    pub(crate) fn selected(&self, team: usize, player: usize) -> bool {
        self.0
            .as_ref()
            .and_then(|b| b.selected.as_ref())
            .is_some_and(|s| s.team == team && s.player == player)
    }

    pub(crate) fn changed(&self) -> bool {
        self.0.as_ref().is_some_and(|b| b.current() != &b.suggested)
    }

    pub(crate) fn drag_source(&self, team: usize, player: usize) -> Option<DragSource> {
        let b = self.0.as_ref()?;
        b.position(team, player)?;
        Some(DragSource {
            generation: b.generation.clone(),
            team,
            player,
        })
    }

    pub(crate) fn can_start_drag(&self, source: &DragSource) -> bool {
        self.0.as_ref().is_some_and(|b| {
            Arc::ptr_eq(&b.generation, &source.generation)
                && b.drag.is_none()
                && b.position(source.team, source.player).is_some()
        })
    }

    pub(crate) fn start_drag(&mut self, source: &DragSource) {
        if self.can_start_drag(source)
            && let Some(b) = self.0.as_mut()
        {
            // Like Electron: picking up with the pointer ends any keyboard
            // selection but keeps its current visible order.
            b.selected = None;
            b.drag = Some(InFlight {
                source: source.clone(),
                hover: None,
            });
        }
    }

    pub(crate) fn can_drop(&self, source: &DragSource, team: usize, target: usize) -> bool {
        team == source.team
            && target != source.player
            && self.0.as_ref().is_some_and(|b| {
                b.drag.as_ref().is_some_and(|d| d.source.same(source))
                    && b.position(team, target).is_some()
                    && b.position(team, source.player).is_some()
            })
    }

    pub(crate) fn hover_drag(
        &mut self,
        source: &DragSource,
        team: usize,
        target: usize,
        left: bool,
    ) {
        if !self.can_drop(source, team, target) {
            return;
        }
        let Some(drag) = self.0.as_mut().and_then(|b| b.drag.as_mut()) else {
            return;
        };
        if !left {
            drag.hover = Some(target);
        } else if drag.hover == Some(target) {
            drag.hover = None;
        }
    }

    pub(crate) fn is_drag_target(&self, team: usize, target: usize) -> bool {
        self.0
            .as_ref()
            .and_then(|b| b.drag.as_ref())
            .is_some_and(|d| d.source.team == team && d.hover == Some(target))
    }

    pub(crate) fn drop_at(
        &mut self,
        source: &DragSource,
        team: usize,
        target: usize,
    ) -> Option<Notice> {
        if !self.can_drop(source, team, target) {
            return None;
        }
        let b = self.0.as_mut()?;
        let (from, count) = b.position(team, source.player)?;
        let (to, _) = b.position(team, target)?;
        let mut order = b.current().clone();
        order[team].remove(from);
        order[team].insert(to, source.player);
        b.manual = Some(order);
        b.drag = None;
        Some(Notice::Moved(to + 1, count))
    }

    pub(crate) fn finish_drag(&mut self, source: &DragSource) -> bool {
        let Some(b) = self
            .0
            .as_mut()
            .filter(|b| b.drag.as_ref().is_some_and(|d| d.source.same(source)))
        else {
            return false;
        };
        b.drag = None;
        true
    }

    pub(crate) fn toggle(&mut self, team: usize, player: usize) -> Option<Notice> {
        let already = self.selected(team, player);
        let b = self.0.as_mut()?;
        if b.drag.is_some() {
            return None;
        }
        let (position, _) = b.position(team, player)?;
        if already {
            b.selected = None;
            Some(Notice::Placed(position + 1))
        } else {
            b.selected = Some(Selection {
                team,
                player,
                original: b.current().clone(),
            });
            Some(Notice::Selected(position + 1))
        }
    }

    pub(crate) fn step(&mut self, team: usize, player: usize, step: Step) -> Option<Notice> {
        if !self.selected(team, player) {
            return None;
        }
        let b = self.0.as_mut()?;
        let (from, count) = b.position(team, player)?;
        let target = match step {
            Step::Previous => from.checked_sub(1)?,
            Step::Next => from + 1,
            Step::First => 0,
            Step::Last => count - 1,
            Step::Cancel => {
                b.manual = Some(b.selected.take()?.original);
                return Some(Notice::Cancelled);
            }
        };
        if target >= count || target == from {
            return None;
        }
        let mut order = b.current().clone();
        order[team].remove(from);
        order[team].insert(target, player);
        b.manual = Some(order);
        Some(Notice::Moved(target + 1, count))
    }

    pub(crate) fn reset(&mut self) -> Option<Notice> {
        let b = self.0.as_mut()?;
        b.manual = None;
        b.selected = None;
        b.drag = None;
        Some(Notice::Reset)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn seed() -> Arc<Scope> {
        Arc::new(Scope {
            match_id: None,
            map: "Abyss".into(),
            mode: "Competitive".into(),
            teams: (0..2)
                .map(|t| {
                    (
                        format!("team{t}"),
                        (0..5)
                            .map(|p| (format!("test{t}-{p}"), t == 0 && p == 3))
                            .collect(),
                    )
                })
                .collect(),
        })
    }

    fn suggested() -> Order {
        vec![vec![3, 0, 1, 2, 4], vec![6, 5, 8, 9, 7]]
    }

    #[test]
    fn drag_commits_one_same_team_move_at_release_and_consumes_token() {
        let mut s = OrderState::default();
        let badge = seed();
        s.sync(Some(&badge), suggested());
        let source = s.drag_source(0, 3).unwrap();
        assert_eq!(
            s.drop_at(&source, 0, 0),
            None,
            "release requires a real start"
        );
        s.start_drag(&source);
        assert!(s.can_drop(&source, 0, 0));
        s.hover_drag(&source, 0, 0, false);
        assert!(s.is_drag_target(0, 0));
        assert_eq!(
            s.team(0),
            Some(suggested()[0].as_slice()),
            "hover alone never mutates the order"
        );
        assert!(!s.can_drop(&source, 1, 5));
        assert_eq!(s.drop_at(&source, 0, 3), None);
        s.hover_drag(&source, 0, 0, true);
        assert!(!s.is_drag_target(0, 0));
        assert_eq!(s.drop_at(&source, 0, 4), Some(Notice::Moved(5, 5)));
        assert_eq!(s.team(0), Some([0, 1, 2, 4, 3].as_slice()));
        assert_eq!(s.team(1), Some(suggested()[1].as_slice()));
        assert_eq!(s.drop_at(&source, 0, 2), None, "one release only");
    }

    #[test]
    fn drag_cancel_is_local_and_old_board_payload_cannot_target_reopened_roster() {
        let mut s = OrderState::default();
        let badge = seed();
        s.sync(Some(&badge), suggested());
        s.toggle(0, 3);
        s.step(0, 3, Step::Next);
        let source = s.drag_source(0, 3).unwrap();
        s.start_drag(&source);
        assert!(!s.selected(0, 3));
        assert_eq!(s.toggle(0, 4), None, "pointer drag owns the interaction");
        s.hover_drag(&source, 0, 2, false);
        assert!(s.finish_drag(&source));
        assert!(!s.is_drag_target(0, 2));
        assert_eq!(s.team(0), Some([0, 3, 1, 2, 4].as_slice()));
        s.clear();
        s.sync(Some(&badge), suggested());
        let new_source = s.drag_source(0, 3).unwrap();
        s.start_drag(&new_source);
        assert!(!s.can_start_drag(&source));
        assert!(!s.finish_drag(&source));
        assert_eq!(s.drop_at(&source, 0, 4), None);
        assert_eq!(s.drop_at(&new_source, 0, 0), Some(Notice::Moved(2, 5)));
    }

    #[test]
    fn moves_are_bounded_and_never_cross_the_team() {
        let mut s = OrderState::default();
        let badge = seed();
        s.sync(Some(&badge), suggested());
        assert_eq!(s.position(0, 3), Some((0, 5)));
        assert_eq!(s.toggle(0, 3), Some(Notice::Selected(1)));
        assert_eq!(s.step(0, 3, Step::Previous), None);
        assert_eq!(s.step(1, 3, Step::Next), None);
        assert_eq!(s.step(0, 3, Step::Last), Some(Notice::Moved(5, 5)));
        assert_eq!(s.step(0, 3, Step::Next), None);
        assert_eq!(s.anchor(3), Some(0));
        assert_eq!(s.team(0), Some([0, 1, 2, 4, 3].as_slice()));
        assert_eq!(s.team(1), Some([6, 5, 8, 9, 7].as_slice()));
        assert_eq!(s.toggle(0, 3), Some(Notice::Placed(5)));
    }

    #[test]
    fn cancel_restores_pre_pick_order_and_reset_returns_to_the_suggestion() {
        let mut s = OrderState::default();
        let badge = seed();
        s.sync(Some(&badge), suggested());
        s.toggle(0, 3);
        s.step(0, 3, Step::Next);
        s.toggle(0, 3);
        s.toggle(0, 3);
        s.step(0, 3, Step::First);
        assert_eq!(s.step(0, 3, Step::Cancel), Some(Notice::Cancelled));
        assert_eq!(s.team(0), Some([0, 3, 1, 2, 4].as_slice()));
        assert!(s.changed());
        assert_eq!(s.reset(), Some(Notice::Reset));
        assert_eq!(s.team(0), Some([3, 0, 1, 2, 4].as_slice()));
        assert!(!s.changed());
    }

    #[test]
    fn cancelling_after_a_same_scope_suggestion_change_restores_the_original_snapshot() {
        let mut s = OrderState::default();
        let badge = seed();
        s.sync(Some(&badge), suggested());
        s.toggle(0, 3);
        let mut refreshed = suggested();
        refreshed[0].swap(0, 1);
        s.sync(Some(&badge), refreshed);
        assert_eq!(s.team(0), Some([0, 3, 1, 2, 4].as_slice()));
        assert_eq!(s.step(0, 3, Step::Cancel), Some(Notice::Cancelled));
        assert_eq!(s.team(0), Some([3, 0, 1, 2, 4].as_slice()));
    }

    #[test]
    fn stable_scope_retains_arrangement_but_changed_players_or_stale_revoke_it() {
        let mut s = OrderState::default();
        let badge = seed();
        s.sync(Some(&badge), suggested());
        s.toggle(0, 3);
        s.step(0, 3, Step::Last);
        let mut refreshed = suggested();
        refreshed[0].swap(0, 1);
        s.sync(Some(&badge), refreshed);
        assert!(s.selected(0, 3));
        assert_eq!(s.team(0), Some([0, 1, 2, 4, 3].as_slice()));
        let mut changed = badge.clone();
        Arc::make_mut(&mut changed).teams[0].1[0].0 = "replacement".into();
        s.sync(Some(&changed), suggested());
        assert!(s.matches(Some(&changed)) && !s.changed() && !s.selected(0, 3));
        assert!(!s.matches(Some(&badge)));
        s.sync(None, suggested());
        assert_eq!(s.team(0), None);
        let mut invalid = suggested();
        invalid[0][0] = 9;
        s.sync(Some(&badge), invalid);
        assert_eq!(s.team(0), None);
    }
}
