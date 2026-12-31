//! Off-line equivalent of the Electron player's search-backed detail panel.
use crate::demo_search::{Query, SearchHit};
use crate::{
    Route, Shell, action, body, live_preview as live, panel, preview_search_view as search,
    subdued, theme as t,
};
use peaks_rune::bridge_client::BridgeError;
use rune::{El, Tx, col, row, text};

const PROFILE_SCOPE: &str = "preview-player-profile";
const BACK_KEY: &str = "player-profile-back";

#[derive(Clone)]
pub(crate) struct Request {
    pub query: Query,
    pub epoch: u64,
}

enum Lookup {
    Loading,
    Ready,
    Missing,
    Unavailable,
}

#[derive(Clone, Copy)]
enum FocusOrigin {
    Search(search::Origin),
    Live(live::Origin),
}

pub(crate) struct PlayerPreview {
    request: Request,
    state: Lookup,
    data: Option<SearchHit>,
    focus_origin: Option<FocusOrigin>,
    pub(crate) history: crate::player_history::Selection,
}

impl PlayerPreview {
    pub(crate) fn new(query: Query, epoch: u64, previous: Option<Self>) -> Self {
        let (data, focus_origin) = previous
            .filter(|old| {
                old.request.epoch == epoch
                    && old.request.query.text.to_lowercase() == query.text.to_lowercase()
            })
            .map(|old| (old.data, old.focus_origin))
            .unwrap_or_default();
        Self {
            request: Request { query, epoch },
            state: Lookup::Loading,
            data,
            focus_origin,
            history: Default::default(),
        }
    }
    pub(crate) fn request(&self) -> Request {
        self.request.clone()
    }
    pub(crate) fn fail(&mut self) {
        self.state = Lookup::Unavailable;
    }

    pub(crate) fn apply(
        &mut self,
        job: &Request,
        result: Result<Vec<SearchHit>, BridgeError>,
    ) -> bool {
        if self.request.query.id != job.query.id
            || self.request.epoch != job.epoch
            || self.request.query.text != job.query.text
            || !matches!(self.state, Lookup::Loading)
        {
            return false;
        }
        let wanted = job.query.text.to_lowercase();
        self.state = match result {
            Ok(hits) => {
                if let Some(hit) = hits.into_iter().find(|p| p.name.to_lowercase() == wanted) {
                    self.data = Some(hit);
                    self.history = Default::default();
                    Lookup::Ready
                } else {
                    Lookup::Missing
                }
            }
            Err(_) => Lookup::Unavailable,
        };
        true
    }

    #[cfg(test)]
    pub(crate) fn ready_for(&self, id: &str) -> bool {
        matches!(self.state, Lookup::Ready) && self.data.as_ref().is_some_and(|hit| hit.name == id)
    }
}

pub(crate) const TITLE: [&str; 3] = ["Riot profile", "Profil Riot", "라이엇 프로필"];
const BACK: [&str; 3] = ["Back", "Retour", "뒤로"];
const REFRESH: [&str; 3] = [
    "Refresh profile",
    "Actualiser le profil",
    "프로필 새로 고침",
];
const LOADING: [&str; 3] = [
    "Looking up the demo player.",
    "Recherche du joueur fictif.",
    "데모 플레이어 검색 중.",
];
const MISSING: [&str; 3] = [
    "No additional demo data.",
    "Aucune information de démo supplémentaire.",
    "추가 데모 정보가 없습니다.",
];
const ERROR: [&str; 3] = [
    "Profile lookup unavailable.",
    "Profil fictif indisponible.",
    "프로필을 불러올 수 없습니다.",
];
const SCOPE: [&str; 3] = [
    "Demo data only",
    "Données fictives uniquement",
    "데모 데이터만 표시",
];

fn metric(label: &str, value: &str) -> El {
    col()
        .grow(1.0)
        .gap(8.0)
        .fill(t::card())
        .radius(12.0)
        .px(12.0)
        .py(12.0)
        .child(subdued(label))
        .child(body(if value.trim().is_empty() {
            "—"
        } else {
            value
        }))
}

pub(crate) fn open_from_search(s: &mut Shell, tx: &mut Tx, name: &str, origin: search::Origin) {
    open_from(s, tx, name, FocusOrigin::Search(origin));
}

pub(crate) fn open_from_live(s: &mut Shell, tx: &mut Tx, name: &str, origin: live::Origin) {
    if origin.focus_key(s, name).is_some() {
        open_from(s, tx, name, FocusOrigin::Live(origin));
    }
}

fn open_from(s: &mut Shell, tx: &mut Tx, name: &str, origin: FocusOrigin) {
    let previous = s.player_profile_serial;
    let ring = tx.focus_visible();
    s.open_player_preview(name);
    if s.player_profile_serial != previous
        && let Some(profile) = &mut s.player_profile
    {
        profile.focus_origin = Some(origin);
        tx.focus_when_shown_in(PROFILE_SCOPE, BACK_KEY, ring);
    }
}

pub(crate) fn view(s: &Shell, player: &PlayerPreview) -> El {
    let l = s.language;
    let name = &player.request.query.text;
    let mut bar = row().w_full().gap(8.).center_y().child(
        action(BACK_KEY, BACK[l])
            .child(body(BACK[l]))
            .on_press(|s: &mut Shell, tx: &mut Tx| {
                let ring = tx.focus_visible();
                let popup = s.player_profile.take();
                match popup.as_ref().and_then(|p| p.focus_origin) {
                    Some(FocusOrigin::Search(origin)) if s.route == Route::Search => {
                        tx.focus_when_shown_in(search::SCOPE, origin.focus_key(s), ring);
                    }
                    Some(FocusOrigin::Live(origin))
                        if s.route == Route::Current
                            && !s.is_locked()
                            && !s.accounts.private_mode() =>
                    {
                        if let Some(key) = popup
                            .as_ref()
                            .and_then(|p| origin.focus_key(s, &p.request.query.text))
                        {
                            tx.focus_when_shown_in(live::SCOPE, key, ring);
                        } else {
                            tx.focus_when_shown(live::SCOPE, ring);
                        }
                    }
                    _ => {
                        if let Some(key) = s.abyss_report.return_focus.take() {
                            tx.focus_when_shown(key, true);
                        }
                    }
                }
            }),
    );
    if let Some(key) = crate::preview_follow::player_index(name) {
        bar = bar.child(crate::watchlist_view::follow_control(
            s,
            key,
            "player-profile-follow",
        ));
    }
    if !matches!(player.state, Lookup::Loading) {
        bar = bar.child(
            action("player-profile-refresh", REFRESH[l])
                .child(body(REFRESH[l]))
                .on_press(|s: &mut Shell, tx: &mut Tx| {
                    if let Some((name, restore_focus)) = s
                        .player_profile
                        .as_ref()
                        .map(|p| (p.request.query.text.clone(), p.focus_origin.is_some()))
                    {
                        let previous = s.player_profile_serial;
                        let ring = tx.focus_visible();
                        s.open_player_preview(&name);
                        if restore_focus && s.player_profile_serial != previous {
                            // Refresh unmounts its own button while pending.
                            tx.focus_when_shown_in(PROFILE_SCOPE, BACK_KEY, ring);
                        }
                    }
                }),
        );
    }
    let top = panel()
        .px(20.0)
        .py(20.0)
        .gap(8.0)
        .fill(t::card())
        .child(
            text(name)
                .font(rune::tok::TextStyle::new(25., 700.))
                .color(t::primary()),
        )
        .child(subdued(SCOPE[l]));
    let label = crate::labels::WATCH_LABELS[l];
    let status_line = match player.state {
        Lookup::Loading => Some(LOADING[l]),
        Lookup::Missing => Some(MISSING[l]),
        Lookup::Unavailable => Some(ERROR[l]),
        Lookup::Ready => None,
    };
    let mut group = col()
        .key("player-profile-screen")
        .gap(16.0)
        .w_full()
        .child(top);
    if let Some(message) = status_line {
        group = group.child(status(message));
    }
    if let Some(p) = &player.data {
        group = group
            .child(
                row()
                    .key("player-profile-stats")
                    .gap(12.)
                    .w_full()
                    .child(metric(["Region", "Région", "지역"][l], &p.region))
                    .child(metric(label[1], &p.current))
                    .child(metric(label[2], &p.peak)),
            )
            .child(crate::player_history::view(&p.history, &player.history, l));
    }
    let scroll = col()
        .key("player-profile-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
        .child(group);
    col()
        .key(PROFILE_SCOPE)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(16.0)
        .child(bar)
        .child(scroll)
}

fn status(message: &'static str) -> El {
    row()
        .key("player-profile-status")
        .role("status")
        .h(44.0)
        .px(12.0)
        .center_y()
        .child(subdued(message))
}
