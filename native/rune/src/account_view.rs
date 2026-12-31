//! Accounts page. The preview owns only demo state, with no credential store,
//! launcher or real Riot commands. See docs/rune-reference/{04,05,07,08}-*.png.
use crate::{Shell, action, body, subdued, theme as t};
use crate::preview_account_enrollment::{self as enrollment, Phase as EnrollmentPhase, Source as EnrollmentSource, Outcome as EnrollmentOutcome};
use crate::preview_accounts::{AccountPhase, AccountResult, Operation};
use crate::preview_account_launch::{Choice, Game, Intent, Mode, Outcome, Request, Selection, begin_use};
use rune::tok::type_;
use rune::{El, Image, ImageCache, TextEdit, col, el, row, text, text_input};
use std::sync::Arc;
use peaks_rune::{native_account_carousel as carousel, native_account_grid as grid};

#[path = "account_game_choice_view.rs"]
mod game_choice_view;
#[path="account_detail_view.rs"]
mod detail_view;
#[path="account_context_menu.rs"]
mod context_menu;
pub(crate) use context_menu::overlay as context_overlay;

// In the same order as labels::NAV_LABELS. Keep catalog translations together.
type Lang = [&'static str; 3];
const GRID: Lang = ["Grid view", "Vue en grille", "그리드 보기"];
const CAROUSEL: Lang = ["Carousel view", "Vue en carrousel", "캐러셀 보기"];
const SEARCH: Lang = ["Find an account", "Rechercher un compte", "계정 찾기"];
const HINT: Lang = [
    "Find a name or region…",
    "Rechercher un nom ou une région…",
    "이름 또는 지역 검색…",
];
const CLEAR: Lang = ["Clear search", "Effacer la recherche", "검색 지우기"];
const EMPTY: Lang = [
    "No accounts found",
    "Aucun compte trouvé",
    "계정을 찾지 못했어요",
];
const PRIVACY: Lang = ["Streamer Mode", "Mode streamer", "방송 모드"];
const PREV: Lang = ["Previous account", "Compte précédent", "이전 계정"];
const NEXT: Lang = ["Next account", "Compte suivant", "다음 계정"];
const RETURN: Lang = ["Back", "Retour", "뒤로"];
const CANCEL: Lang = ["Cancel", "Annuler", "취소"];
const START: Lang = ["Start", "Démarrer", "실행"];
const USE: Lang = ["Use", "Utiliser", "사용"];
const CONNECT: Lang = ["Connect", "Connecter", "연결"];
const SIGN_OUT: Lang = ["Sign out", "Se déconnecter", "로그아웃"];
const CONFIRM: Lang = [
    "Sign out of Riot?",
    "Se déconnecter de Riot ?",
    "Riot에서 로그아웃할까요?",
];
const CHOOSE: Lang = [
    "Choose a game to launch",
    "Choisis le jeu à lancer",
    "실행할 게임 선택",
];
const ACTIVE: Lang = ["Active Riot account", "Compte Riot actif", "활성 Riot 계정"];
const AUTH: Lang = ["Authenticator", "Authentificateur", "인증기"];
const LEVEL: Lang = ["Level", "Niveau", "레벨"];
const EDIT: Lang = ["Edit account", "Modifier le compte", "계정 편집"];
const NICKNAME: Lang = ["Nickname", "Surnom", "별명"];
const SAVE: Lang = ["Save", "Enregistrer", "저장"];
const REGION: Lang = ["Region", "Région", "지역"];
const ADD: Lang = ["Add account", "Ajouter un compte", "계정 추가"];

const LIST: Lang = ["Your Riot accounts", "Tes comptes Riot", "내 Riot 계정"];
const DIAMOND: Lang = ["Diamond", "Diamant", "다이아몬드"];
const EMERALD: Lang = ["Emerald", "Émeraude", "에메랄드"];
const GOLD: Lang = ["Gold", "Or", "골드"];
const ASCENDANT: Lang = ["Ascendant", "Ascendant", "초월자"];
const PLATINUM: Lang = ["Platinum", "Platine", "플래티넘"];
const DEMO_ONLY: Lang = [
    "Offline preview. Riot is not connected.",
    "Aperçu hors ligne. Riot n’est pas connecté.",
    "오프라인 미리보기입니다. 라이엇에 연결되지 않았습니다.",
];
const DEMO_LAUNCH: Lang = [
    "Preview only. No game launched.",
    "Aperçu uniquement. Aucun jeu lancé.",
    "미리보기입니다. 게임을 실행하지 않았습니다.",
];
const NONE: Lang = ["Not configured", "Non configuré", "설정 안 됨"];
const CONFIGURED: Lang = ["Configured", "Configuré", "설정됨"];
const GAMES: [Lang; 3] = [
    ["League of Legends", "League of Legends", "리그 오브 레전드"],
    ["VALORANT", "VALORANT", "발로란트"],
    ["Teamfight Tactics", "Teamfight Tactics", "전략적 팀 전투"],
];

#[derive(Clone, Copy)]
struct Rank {
    tier: Lang,
    division: &'static str,
    points: &'static str,
    badge: peaks_rune::native_rank_art::RankArt,
}

macro_rules! rank {
    ($tier:ident, $division:literal, $points:literal, $badge:expr) => {
        Some(Rank {
            tier: $tier,
            division: $division,
            points: $points,
            badge: $badge,
        })
    };
}

struct Account {
    key: &'static str,
    id: &'static str,
    alias: Lang,
    region: &'static str,
    level: u16,
    protected: bool,
    needs_connection: bool,
    portrait: Option<(peaks_rune::native_portrait_catalog::Game, &'static str)>,
    // In the fixture VALORANT is the global favourite, always centred. An
    // unranked game has no slot image, not a guessed or placeholder rank.
    ranks: [Option<Rank>; 3],
}

// Mirrors the three synthetic accounts from the renderer's bridge.ts. Only
// non-sensitive presentation data lives here; keys never contain player names.
const ENROLLED_INDEX: usize = 3;
const ACCOUNTS: [Account; ENROLLED_INDEX + 1] = [
    Account {
        key: "account-a",
        id: "Aurélïne#EUW",
        alias: ["Player 1", "Joueur 1", "플레이어 1"],
        region: "EUW",
        level: 284,
        protected: true,
        needs_connection: false,
        portrait: Some((peaks_rune::native_portrait_catalog::Game::Valorant,
            "8e253930-4c05-31dd-1b6c-968525494517")),
        ranks: [
            rank!(DIAMOND, "IV", "62 LP", peaks_rune::native_rank_art::RankArt::LeagueDiamond),
            rank!(ASCENDANT, "II", "74 RR", peaks_rune::native_rank_art::RankArt::ValAscendant2),
            rank!(EMERALD, "II", "31 LP", peaks_rune::native_rank_art::RankArt::TftEmerald),
        ],
    },
    Account {
        key: "account-b",
        id: "peaks#0001",
        alias: ["Player 2", "Joueur 2", "플레이어 2"],
        region: "EUW",
        level: 117,
        protected: true,
        needs_connection: true,
        portrait: Some((peaks_rune::native_portrait_catalog::Game::League, "Ahri")),
        ranks: [
            rank!(EMERALD, "I", "94 LP", peaks_rune::native_rank_art::RankArt::LeagueEmerald),
            rank!(DIAMOND, "III", "41 RR", peaks_rune::native_rank_art::RankArt::ValDiamond3),
            None,
        ],
    },
    Account {
        key: "account-c",
        id: "serein#quiet",
        alias: ["Player 3", "Joueur 3", "플레이어 3"],
        region: "NA",
        level: 117,
        protected: false,
        needs_connection: false,
        portrait: None,
        ranks: [
            rank!(PLATINUM, "II", "17 LP", peaks_rune::native_rank_art::RankArt::LeaguePlatinum),
            rank!(GOLD, "II", "88 RR", peaks_rune::native_rank_art::RankArt::ValGold2),
            None,
        ],
    },
    Account {
        key: enrollment::NEW_ACCOUNT_ID,
        id: enrollment::NEW_RIOT_ID,
        alias: ["Player 4", "Joueur 4", "플레이어 4"],
        region: "EUW",
        level: 0,
        protected: false,
        needs_connection: true,
        portrait: None,
        ranks: [None, None, None],
    },
];

const ICONS: [peaks_rune::native_preview_art::PreviewArt; 3] = [
    peaks_rune::native_preview_art::PreviewArt::LeagueGameMark,
    peaks_rune::native_preview_art::PreviewArt::ValGameMark,
    peaks_rune::native_preview_art::PreviewArt::TftGameMark,
];

// Decode bounded thumbnails on the boot worker. No remote avatars or
// file/network/decoder work in the input or paint path.
#[derive(Default)]
pub(crate) struct Artwork {
    portraits: [Option<Image>; ACCOUNTS.len()],
    badges: [[Option<Image>; 3]; ACCOUNTS.len()],
    icons: [Option<Image>; 3],
    carousel_splash: Option<Image>,
    smoke: Option<Image>,
    riot_icon: Option<Image>,
}
impl Artwork {
    fn queue_portraits(cache: &ImageCache) -> [Option<Image>; ACCOUNTS.len()] {
        use peaks_rune::native_portrait_catalog::Id;
        ACCOUNTS.each_ref().map(|a| {
            let (game, id) = a.portrait?;
            Some(grid::queue_portrait(cache, Id::resolve(game, id)?.entry().bytes()))
        })
    }

    pub(crate) fn load() -> Self {
        let cache=ImageCache::new(Arc::new(||{}));
        let load = |bytes: &'static [u8], side: f32| cache.load_scaled(bytes, side, 2.0);
        // Queue before waiting so Rune can coalesce identical assets and use its decoder workers.
        let mut art=Self {
            portraits: Self::queue_portraits(&cache),
            badges: ACCOUNTS.each_ref().map(|a| a.ranks.map(|r| r.map(|rank|load(rank.badge.bytes(),t::step(7.0))))),
            icons: ICONS.map(|art|Some(load(art.bytes(),t::step(10.0)))),
            riot_icon: Some(load(include_bytes!("../../../src/renderer/assets/riot-fist.png"),28.0)),
            carousel_splash: Some(load(peaks_rune::native_preview_art::PreviewArt::LeagueAhriSplash.bytes(), 320.0)),
            smoke:Some(load(include_bytes!("../assets/account-smoke.png"),228.)),
        };
        for slot in art.portraits.iter_mut().chain(art.badges.iter_mut().flatten()).chain(art.icons.iter_mut()).chain(std::iter::once(&mut art.carousel_splash)).chain(std::iter::once(&mut art.smoke)).chain(std::iter::once(&mut art.riot_icon)) {
            if slot.as_ref().is_some_and(|im|im.wait().is_err()) { *slot=None; }
        }
        art
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Origin {
    Collection(usize),
    Profile(usize),
}

impl Origin {
    fn panel(self) -> Panel {
        match self {
            Self::Collection(_) => Panel::Browse,
            Self::Profile(i) => Panel::Profile(i),
        }
    }

    fn focus(self, tx: &mut rune::Tx) {
        match self {
            // The grid now gives each card its own action; return to its
            // original control, not the first action with the same local key.
            Self::Collection(account) => tx.focus_in(CARD_KEYS[account], "account-action", true),
            Self::Profile(_) => tx.focus("account-profile-action", true),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Chooser {
    choice: Choice,
    origin: Origin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PendingLaunch {
    request: Request,
    origin: Origin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Panel {
    Browse,
    Profile(usize),
    Edit(usize),
    Choose(Chooser),
    LaunchPending(PendingLaunch),
    SignOut(usize),
    Connect(usize, Origin),
    Add,
    GamePreview(Option<Game>, Origin),
    SignOutPending(usize),
    EnrolledDetails,
}

#[path="account_edit_flow.rs"]
mod account_edit_flow;
pub(crate) use account_edit_flow::{Job as EditJob, overlay as edit_overlay};
use crate::account_nickname::{normalize_nickname,NicknameError};

pub(crate) struct State {
    edit_flow:account_edit_flow::Flow,
    own_history_art:crate::profile_art::Batch<crate::preview_account_history::Art>,
    own_history_return:bool,
    detail_tab:detail_view::Tab,
    context:Option<context_menu::Context>,
    population: crate::preview_accounts::Population,
    add_origin: &'static str,
    filter: TextEdit,
    nick: TextEdit,
    nicknames: [String; ACCOUNTS.len()],
    private: bool,
    carousel: bool,
    focused: usize,
    active: Option<usize>,
    panel: Panel,
    art: Artwork,
    enrolled: Option<enrollment::Source>,
    enrolled_session_saved: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            edit_flow:Default::default(),
            own_history_art:Default::default(),
            own_history_return:false,
            detail_tab:Default::default(),
            context:None,
            population: Default::default(),
            add_origin: "accounts-add",
            filter: TextEdit::new(""),
            nick: TextEdit::new(""),
            nicknames: Default::default(),
            private: false,
            carousel: false,
            focused: 0,
            active: Some(0),
            panel: Panel::Browse,
            art: Artwork::default(),
            enrolled: None,
            enrolled_session_saved: false,
        }
    }
}

impl State {
    pub(crate) fn with_population(population:crate::preview_accounts::Population) -> Self {
        Self {population, active: population.seeded().then_some(0), ..Self::default()}
    }

    pub(crate) fn population(&self) -> crate::preview_accounts::Population {self.population}

    #[cfg(test)]
    pub(crate) fn fixture_favorite(&self,index:usize)->crate::preview_account_edit::Favorite {self.edit_flow.favorite(index)}

    pub(crate) fn observed_account_mask(&mut self,mask:u8) {
        self.edit_flow.retain(mask);
        if self.context.is_some_and(|x|!self.has_account(x.account())) {self.context=None;}
        if self.active.is_some_and(|i|!self.has_account(i)) {self.active=None;}
    }

    pub(crate) fn enrollment_focus(&self) -> Option<&'static str> {
        (self.panel==Panel::Add).then_some(self.add_origin)
    }

    pub(crate) fn install_art(&mut self, art: Artwork) { self.art=art; }

    pub(crate) fn clear_history_return(&mut self) {self.own_history_return=false;}

    pub(crate) fn close_context_menu(&mut self) {self.context=None;}

    pub(crate) fn reset_editors(&mut self) {
        self.close_context_menu();
        self.clear_history_return();
        self.own_history_art=Default::default();
        self.filter = TextEdit::new("");
        self.clear_profile_edit_form();
    }

    fn clear_profile_edit_form(&mut self) {
        self.context=None;
        self.edit_flow.clear();
        self.nick=TextEdit::new("");
        self.panel=Panel::Browse;
    }


    fn identity(&self, i: usize, l: usize) -> &'static str {
        if self.private {
            ACCOUNTS[i].alias[l]
        } else {
            ACCOUNTS[i].id
        }
    }

    fn tile_name(&self, i: usize, l: usize) -> &str {
        if self.private {
            return self.identity(i, l);
        }
        if !self.nicknames[i].is_empty() {
            return &self.nicknames[i];
        }
        ACCOUNTS[i].id.split('#').next().unwrap_or_default()
    }

    fn account_count(&self) -> usize {
        (0..=ENROLLED_INDEX).filter(|i|self.has_account(*i)).count()
    }

    pub(crate) fn has_account(&self, index: usize) -> bool {
        (index < ENROLLED_INDEX && self.population.seeded() && self.edit_flow.has(index))
            || (index == ENROLLED_INDEX && self.enrolled.is_some())
    }

    fn visible(&self, l: usize) -> Vec<usize> {
        let query = self.filter.text.trim().to_lowercase();
        (0..=ENROLLED_INDEX)
            .filter(|&i| self.has_account(i))
            .filter(|&i| {
                [
                    self.identity(i, l),
                    self.tile_name(i, l),
                    ACCOUNTS[i].region,
                ]
                .iter()
                .any(|field| field.to_lowercase().contains(query.as_str()))
            })
            .collect()
    }

    fn move_by(&mut self, l: usize, direction: isize) {
        let ids = self.visible(l);
        if ids.is_empty() {
            return;
        }
        let current = ids.iter().position(|&i| i == self.focused).unwrap_or(0);
        self.focused = ids[(current as isize + direction).rem_euclid(ids.len() as isize) as usize];
    }

    pub(crate) fn private_mode(&self) -> bool {
        self.private
    }

    pub(crate) fn set_private(&mut self, value: bool) {
        if value == self.private {
            return;
        }
        self.private = value;
        // A fresh editor also discards its undo stack, not just its visible text.
        self.reset_editors();
    }

    fn use_account(&mut self, i: usize, mode: Mode) -> Option<Request> {
        if !self.has_account(i){return None;}
        let favorite=self.edit_flow.favorite(i);
        let mode=favorite.launch_mode(Some(mode),false);
        let origin = match self.panel {
            Panel::Browse => Origin::Collection(i),
            Panel::Profile(index) => Origin::Profile(index),
            _ => return None,
        };
        let intent=begin_use(i,self.active,Self::can_connect(i),mode);
        let intent=match (intent, mode, favorite) {
            (Intent::Request(Request::Launch{account,..}),Mode::Favorite,crate::preview_account_edit::Favorite::Game(game))=>
                Intent::Request(Request::Launch{account,game:Some(game)}),
            (Intent::Request(Request::Connect{account,..}),Mode::Favorite,crate::preview_account_edit::Favorite::Game(game))=>
                Intent::Request(Request::Connect{account,game:Some(game)}),
            (intent,_,_)=>intent,
        };
        self.apply_launch_intent(origin,intent)
    }

    fn can_connect(index: usize) -> bool {
        index < ENROLLED_INDEX && ACCOUNTS.get(index).is_some_and(|account| !account.needs_connection)
    }

    fn select_game(&mut self, selection: Selection) -> Option<Request> {
        let Panel::Choose(Chooser { choice, origin }) = self.panel else {
            return None;
        };
        let intent = choice.resolve(selection, self.active, Self::can_connect(choice.account));
        self.apply_launch_intent(origin, intent)
    }

    fn apply_launch_intent(&mut self, origin: Origin, intent: Intent) -> Option<Request> {
        self.panel = match intent {
            Intent::None | Intent::Unavailable => origin.panel(),
            Intent::NeedsSession(i) => Panel::Connect(i, origin),
            Intent::Choose(choice) => Panel::Choose(Chooser { choice, origin }),
            Intent::Request(request) => {
                self.panel = Panel::LaunchPending(PendingLaunch { request, origin });
                return Some(request);
            }
        };
        None
    }

    fn can_open_enrollment(&self, phase: EnrollmentPhase) -> bool {
        !self.private && self.enrolled.is_none() && phase == EnrollmentPhase::Idle
    }

    pub(crate) fn complete_preview_enrollment(&mut self, outcome: EnrollmentOutcome) -> bool {
        if self.panel != Panel::Add || self.enrolled.is_some() {
            return false;
        }
        let EnrollmentOutcome::Added { source, can_connect_qr } = outcome else {
            return true; // Automatic probe only opens the source choices.
        };
        if source == EnrollmentSource::Automatic || can_connect_qr != source.can_connect_qr() {
            return false;
        }
        self.enrolled = Some(source);
        self.focused = ENROLLED_INDEX;
        self.panel = Panel::EnrolledDetails;
        true
    }

    pub(crate) fn finish_preview_enrollment_cancel(&mut self) {
        if self.panel == Panel::Add {
            self.panel = Panel::Browse;
        }
    }

    pub(crate) fn in_preview_enrolled_details(&self) -> bool {
        self.panel == Panel::EnrolledDetails && self.enrolled.is_some() && !self.private
    }

    pub(crate) fn enrolled_reusable(&self) -> bool {
        match self.enrolled {
            Some(EnrollmentSource::Browser) => true,
            Some(EnrollmentSource::LocalClient) => self.enrolled_session_saved,
            _ => false,
        }
    }

    /// The shell calls this only after a correlated synthetic save ACK.
    /// A reusable session permits a later QR request, not an account switch.
    pub(crate) fn complete_preview_saved_session(&mut self) -> bool {
        if self.panel != Panel::EnrolledDetails
            || self.enrolled != Some(EnrollmentSource::LocalClient)
            || self.enrolled_session_saved
            || self.private
        {
            return false;
        }
        self.enrolled_session_saved = true;
        true
    }

    pub(crate) fn complete_preview_new_qr(&mut self) -> bool {
        if self.panel != Panel::EnrolledDetails || !self.enrolled_reusable() || self.private
        {
            return false;
        }
        self.active = Some(ENROLLED_INDEX);
        self.focused = ENROLLED_INDEX;
        true
    }

    pub(crate) fn active_fixture(&self) -> Option<usize> {
        self.active
    }

    /// The caller validates the fixture snapshot, privacy and vault epoch.
    pub(crate) fn set_preview_active(&mut self, account: Option<usize>) {
        if account == Some(ENROLLED_INDEX) && !self.enrolled_reusable() {return;}
        self.active = account.filter(|&index| self.has_account(index));
    }

    /// The shell calls this only with a bridge-correlated outcome. Reject a
    /// result once its panel is closed or if it names a different account.
    pub(crate) fn complete_preview_launch(&mut self, outcome: Outcome) -> bool {
        let Panel::LaunchPending(pending) = self.panel else {
            return false;
        };
        match (pending.request, outcome) {
            (Request::Connect { account, game }, Outcome::Connected { account: ack, launch_unavailable })
                if ack == account && Self::can_connect(account) =>
            {
                self.active = Some(account);
                self.focused = account;
                self.panel = if launch_unavailable {
                    Panel::GamePreview(game, Origin::Collection(account))
                } else {
                    Panel::Browse
                };
                true
            }
            (Request::Launch { account, game }, Outcome::LaunchUnavailable { account: ack })
                if ack == account && self.active == Some(account) =>
            {
                self.panel = Panel::GamePreview(game, pending.origin);
                true
            }
            _ => false,
        }
    }

    fn begin_sign_out(&mut self, index: usize) -> bool {
        if self.panel != Panel::SignOut(index) || self.active != Some(index) {
            return false;
        }
        self.panel = Panel::SignOutPending(index);
        true
    }

    pub(crate) fn complete_preview_sign_out(&mut self, index: usize) -> bool {
        if self.panel != Panel::SignOutPending(index) || self.active != Some(index) {
            return false;
        }
        self.active = None;
        self.panel = Panel::Browse;
        true
    }

    #[cfg(test)]
    fn begin_edit(&mut self, i: usize) {
        if self.private {
            return;
        }
        self.nick = TextEdit::new(&self.nicknames[i]);
        self.panel = Panel::Edit(i);
    }

    #[cfg(test)]
    fn save_nickname(&mut self) {
        if let Panel::Edit(i) = self.panel {
            if !self.private {
                let Ok(nickname) = normalize_nickname(&self.nick.text) else { return; };
                self.nicknames[i] = nickname.to_owned();
            }
            self.nick = TextEdit::new("");
            self.panel = Panel::Browse;
        }
    }
}

fn nickname_error(error: NicknameError, locale: usize) -> &'static str {
    match error {
        NicknameError::UnsupportedCharacter => [
            "Choose a nickname without control characters.",
            "Choisis un surnom sans caractères de contrôle.",
            "제어 문자가 없는 별명을 선택하세요.",
        ][locale],
        NicknameError::TooLong => [
            "Choose a nickname of up to 64 characters.",
            "Choisis un surnom de 64 caractères maximum.",
            "64자 이하의 별명을 선택하세요.",
        ][locale],
    }
}
fn control(key: &'static str, label: &'static str, selected: bool) -> El {
    action(key, label)
        .fill(if selected { t::accent() } else { t::muted() })
        .hover_fill(if selected { t::primary() } else { t::card() })
        .child(
            text(label)
                .font(type_::BODY)
                .color(if selected { t::body() } else { t::primary() }),
        )
}

fn view_icon(key: &'static str, label: &'static str, glyph: peaks_rune::native_shell_glyphs::Glyph, is_selected: bool) -> El {
    action(key, label).size(38.0, 32.0).px(0.0).radius(9.0)
        .fill(if is_selected { t::muted() } else { t::surface() })
        .child(peaks_rune::native_shell_glyphs::icon(glyph,16.,if is_selected {t::primary()} else {t::secondary()}))
}

fn toolbar(s: &Shell, width: f32, in_header: bool) -> El {
    use peaks_rune::native_shell_glyphs::{Glyph,icon};
    let a = &s.accounts;
    let l = s.language;
    let mut bar = row()
        .center_y()
        .gap(4.);
    if !in_header {bar=bar.w_full().child(subdued(a.account_count().to_string())).child(el().grow(1.));}
    let search_w=if width<600. {(width-196.-if a.filter.text.is_empty(){0.}else{36.}).max(96.).min(240.)}else{240.};
    bar=bar.child(row().w(search_w).h(34.)
        .child(grid::find_account(&a.filter,"accounts-filter",SEARCH[l],HINT[l]).w(search_w).pl(30.)
            .on_edit(|s:&mut Shell|&mut s.accounts.filter))
        .child(el().absolute(10.,10.).size(14.,14.)
            .child(icon(Glyph::Search,14.,t::secondary())).a11y_hidden()));
    if !a.filter.text.is_empty() {
        bar = bar.child(
            action("accounts-clear", CLEAR[l]).size(32.,34.).px(0.)
                .child(body("×"))
                .on_press(|s: &mut Shell| s.accounts.filter = TextEdit::new("")),
        );
    }
    bar.child(
        view_icon("accounts-grid", GRID[l], Glyph::Grid, !a.carousel)
            .on_press(|s: &mut Shell| s.accounts.carousel = false),
    )
    .child(
        view_icon("accounts-carousel", CAROUSEL[l], Glyph::Carousel, a.carousel).on_press(|s: &mut Shell| {
            s.accounts.carousel = true;
            s.accounts.focused = s.accounts.active.unwrap_or(s.accounts.focused);
        }),
    )
    .child(
        action("accounts-add", ADD[l]).size(34.0, 34.0).px(0.0).radius(11.0).fill(t::accent()).hover_fill(t::primary())
            .child(icon(Glyph::Plus,18.,t::body()))
            .disabled(!a.can_open_enrollment(s.enrollment.phase()))
            .on_press(start_add),
    )
}

fn artwork(image: Option<&Image>, side: f32, fallback: &str) -> El {
    grid::artwork(image, side, fallback)
}
pub(crate) fn profile_icon(s:&Shell, game:Option<usize>, size:f32)->El {
    let source=match game {
        Some(i)=>s.accounts.art.icons.get(i).and_then(Option::as_ref),
        None=>s.accounts.art.riot_icon.as_ref(),
    };
    artwork(source,size,"").a11y_hidden()
}
pub(crate) fn open_profile_account(s:&mut Shell) {
    if s.is_locked() || s.accounts.private_mode() || !s.accounts.has_account(0) {return;}
    s.navigate(crate::Route::Accounts);
    s.accounts.focused=0;
    s.accounts.panel=Panel::Profile(0);
    load_owned_history(s,0);
}

fn load_owned_history(s:&mut Shell,i:usize){
    if i==0 && !s.is_locked() && !s.accounts.private_mode() {
        s.accounts.detail_tab=detail_view::Tab::Matches;
        crate::profile_art::Batch::request(s,|s|&mut s.accounts.own_history_art,crate::preview_account_history::load_art);
    }
    s.request_account(Operation::Activity(ACCOUNTS[i].key));
}

pub(crate) fn sidebar_account(s: &Shell) -> Option<El> {
    let a = &s.accounts;
    let i = a.active.filter(|_| !s.is_locked())?;
    let l = s.language;
    let label = a.identity(i, l);
    let status = ["Demo session", "Session fictive", "\u{B370}\u{BAA8} \u{C138}\u{C158}"][l];
    let mut summary = row().key("sidebar-current-account").role("button").label(label)
        .focusable(true).press_on_return().fill(t::surface()).hover_fill(t::muted())
        .border(1.0, t::edge()).radius(16.0).w_full().h(60.0).px(12.0).gap(8.0).center_y()
        .child(row().size(26.,26.).center()
            .child(artwork(a.edit_flow.portrait(i).or_else(||a.art.portraits[i].as_ref()),26.,"R").clip_rounded(13.))
            .child(el().absolute(15.,15.).size(11.,11.).radius(6.).fill(rune::Color::srgb(0x7ca48e)).border(2.,t::surface()).a11y_hidden()))
        .on_press(move |s: &mut Shell| {
            if !s.is_locked() {
                s.navigate(crate::Route::Accounts);
                s.accounts.focused = i;
                if i == ENROLLED_INDEX {
                    s.accounts.panel = Panel::EnrolledDetails;
                } else {
                    s.accounts.panel = Panel::Profile(i);
                    load_owned_history(s,i);
                }
            }
        });
    if !s.collapsed {
        summary = summary.child(
            col().grow(1.0).min_w(0.0).gap(3.)
                .child(text(status).font(rune::tok::TextStyle::new(10.,400.)).color(t::secondary()))
                .child(text(label).font(rune::tok::TextStyle::new(12.,650.)).color(t::primary()).w_full().truncate_fade()),
        );
    }
    Some(summary)
}

pub(crate) fn standby_games(s: &Shell) -> El {
    [1, 0, 2].into_iter().fold(row().gap(20.0).center().role("group"), |icons, i| {
        icons.child(artwork(s.accounts.art.icons[i].as_ref(), 28.0, GAMES[i][s.language])
            .role("img").label(GAMES[i][s.language]))
    })
}

fn profile_button(a: &State, i: usize, l: usize) -> El {
    grid::portrait_button(ACCOUNTS[i].key, a.identity(i, l))
        .on_press(move |s: &mut Shell| {
            if !s.is_locked() {
                s.accounts.focused = i;
                if i == ENROLLED_INDEX {
                    if s.accounts.enrolled.is_some() {
                        s.accounts.panel = Panel::EnrolledDetails;
                    }
                    return;
                }
                s.accounts.panel = Panel::Profile(i);
                load_owned_history(s,i);
            }
        })
}

fn portrait(a: &State, i: usize, l: usize) -> El {
    let portrait_id=a.edit_flow.portrait(i).or_else(||a.art.portraits[i].as_ref());
    let button=profile_button(a,i,l);
    let frame=if portrait_id.is_some(){grid::portrait(button,portrait_id)}else{
        button.size(132.,132.).center().gradient(t::card(),t::body()).radius(18.).border(1.,t::edge())
            .hover_fill(t::muted()).child(peaks_rune::native_shell_glyphs::icon(peaks_rune::native_shell_glyphs::Glyph::User,20.,t::primary()))
    };
    let mut field=el().size(132.,132.);
    if a.active==Some(i) && let Some(smoke)=a.art.smoke.as_ref() {
        field=field.child(peaks_rune::native_account_smoke::layer(smoke, a.panel == Panel::Browse));
    }
    field.child(frame.shadow(12.,32.,rune::Color::srgba(0x00000066)))
}

fn ranks(a: &State, i: usize, l: usize, compact: bool) -> El {
    grid::rank_rail(compact, std::array::from_fn(|g| {
        let rank = ACCOUNTS[i].ranks[g]?;
        Some(grid::rank_slot(GAMES[g][l],
            artwork(a.art.icons[g].as_ref(), if compact{12.}else{14.}, ["LoL", "V", "TFT"][g]).layer_opacity(if compact{0.64}else{1.}),
            artwork(a.art.badges[i][g].as_ref(), if compact{32.}else{24.}, "-").label(rank.tier[l]),
            rank.division, compact))
    }))
}

fn card_name(a: &State, i: usize, l: usize, center: bool, large: bool, dim: bool) -> El {
    let mut line=grid::name_line(a.tile_name(i,l),center,large,dim,None);
    if ACCOUNTS[i].protected {
        line=line.child(row().role("image").label(AUTH[l]).size(if large{21.}else{12.},if large{21.}else{12.})
            .child(peaks_rune::native_shell_glyphs::icon(peaks_rune::native_shell_glyphs::Glyph::Shield,if large{21.}else{12.},rune::Color::srgb(0x55ff3f))));
    }
    line
}

fn card_actions(s: &Shell, i: usize, width_limit: f32, carousel: bool) -> El {
    let l = s.language;
    let active = s.accounts.active == Some(i);
    let primary = if active { START[l] } else if ACCOUNTS[i].needs_connection { CONNECT[l] } else { USE[l] };
    use peaks_rune::native_shell_glyphs::{Glyph,icon};
    let mut start = action("account-action", primary)
        .w_full().h(if carousel { 24.0 } else { 34.0 }).radius(12.0)
        .fill(if carousel { rune::Color::srgb(0xccc8c2) } else { t::primary() })
        .hover_fill(t::accent())
        .on_press(move |s: &mut Shell, tx: &mut rune::Tx| activate_account(s, i, tx));
    if active {start=start.child(icon(Glyph::Play,16.,t::body())).gap(6.);}
    start=start.child(text(primary).font(rune::tok::TextStyle::new(13.,650.)).color(t::body()));
    let mut stack = col().key("account-primary-actions").min_w(0.0).grow(1.0).gap(4.0).child(start);
    if active {
        stack = stack.child(action("account-sign-out", SIGN_OUT[l])
            .w_full().h(32.0).fill(rune::Color::srgba(0x00000000))
            .gap(6.).child(icon(Glyph::SignOut,14.,rune::Color::srgb(0xff7081))).child(text(SIGN_OUT[l]).font(type_::LABEL).color(rune::Color::srgb(0xff7081)))
            .on_press(move |s: &mut Shell| s.accounts.panel = Panel::SignOut(i)));
    }
    let mut controls = row().key("account-card-actions").w_full().max_w(width_limit).center_y().gap(8.0).child(stack);
    if !s.accounts.private {
        controls = controls.child(action("account-edit", EDIT[l]).size(if carousel {44.} else {34.}, if carousel {44.} else {34.})
            .radius(10.0).border(1.0,t::edge()).child(icon(Glyph::Edit,16.,t::primary()))
            .on_press(move |s: &mut Shell,tx:&mut rune::Tx| account_edit_flow::open(s,i,tx)));
    }
    controls
}

const CARD_KEYS: [&str; ACCOUNTS.len()] = ["card-a", "card-b", "card-c", "card-new"];

fn grid_card(s: &Shell, i: usize, featured: bool) -> El {
    let a = &s.accounts;
    let l = s.language;
    let mut tile = grid::tile(CARD_KEYS[i], a.identity(i, l), featured)
        .child(grid::face(format!("preview-account-face-{i}"), portrait(a, i, l),
            card_name(a, i, l, true, false, false).pt(8.), ranks(a, i, l, false).pt(4.)));
    if i != ENROLLED_INDEX {
        let actions = card_actions(s, i, 204.0, false);
        // Keep the resting pixels identical to the inactive tile. Hover,
        // keyboard focus or an accessibility action reveal the same controls
        // and reuse the exact same saved-session/Ask/active-account guards.
        tile = tile.child(if featured { actions } else { actions.group_opacity(0.0, 1.0) });
    }
    tile
}

fn carousel_card(s: &Shell, i: usize, featured: bool) -> El {
    let a = &s.accounts;
    let l = s.language;
    let active = a.active == Some(i);
    let art = if i == 1 {
        a.art.carousel_splash.as_ref().map_or(carousel::Art::None, carousel::Art::Banner)
    } else if ACCOUNTS[i].portrait.is_none() {
        carousel::Art::Placeholder
    } else {
        carousel::Art::None
    };
    let cover = carousel::cover(profile_button(a, i, l), featured,
        if i == 0 { rune::Color::srgb(0x2e1065) } else { rune::Color::srgb(0x282828) }, art,
        (featured && active).then_some(["Demo session", "Session fictive", "\u{b370}\u{baa8} \u{c138}\u{c158}"][l]));
    let mut details = carousel::details().gap(if featured {7.} else {5.})
        .child(card_name(a, i, l, false, true, false));
    if !a.private {
        let identity = a.identity(i, l);
        let tag = identity.find('#').map(|at| &identity[at..]).unwrap_or("");
        details = details.child(row().h(18.).center_y().gap(8.)
            .child(text(tag).font(rune::tok::TextStyle::new(12.,400.)).color(t::secondary()))
            .child(row().radius(5.).px(6.).h(18.).center().fill(t::muted())
                .child(text(ACCOUNTS[i].region).font(rune::tok::TextStyle::new(11.,600.)).color(t::secondary()))));
    }
    details = details.child(carousel::divider())
        .child(ranks(a, i, l, true));
    if featured && i != ENROLLED_INDEX {
        details = details.child(card_actions(s, i, 310.0, true).pt(7.));
    }
    let card = carousel::card(CARD_KEYS[i], a.identity(i, l), featured, active)
        .fill(t::card()).child(cover).child(details);
    if featured {card.shadow(2.,6.,rune::Color::srgba(0x00000099)).shadow(12.,28.,rune::Color::srgba(0x00000080))}
    else {card.layer_opacity(0.615).saturate(0.72)}
}

fn browse(s: &Shell) -> El { browse_cards(s,true) }

fn browse_cards(s:&Shell,include_toolbar:bool)->El {
    let a = &s.accounts;
    let l = s.language;
    let ids = a.visible(l);
    let mut page = col()
        .w_full()
        .gap(if a.carousel { 0.0 } else { 4.0 });
    if include_toolbar {page=page.child(toolbar(s,820.,false));}
    if ids.is_empty() {
        return page.child(
            col()
                .w_full()
                .h(t::step(55.0))
                .center()
                .gap(t::step(4.0))
                .child(body(EMPTY[l]))
                .child(
                    control("accounts-reset", CLEAR[l], false)
                        .on_press(|s: &mut Shell| s.accounts.filter = TextEdit::new("")),
                ),
        );
    }
    let focused = ids.iter().position(|&i| i == a.focused).unwrap_or(0);
    if a.carousel {
        let mut group = carousel::track("preview-account-carousel", LIST[l]);
        if ids.len()>1 {group=group.mask_fade_x(0.08,0.08);}
        for (i, featured) in carousel::window(&ids, focused).into_iter().flatten() {
            group = group.child(carousel_card(s, i, featured));
        }
        page = page.child(group);
        if ids.len() > 1 {
            page = page.child(carousel::pager(focused, ids.len(),
                action("accounts-prev", PREV[l]).size(44.0, 44.0).radius(12.0).border(1.0, t::edge())
                    .fill(t::card()).child(el().size(14.,14.).shape(rune::Shape::new().stroke_svg("M10 3 6 8l4 5",1.6,rune::LineCap::Round,t::primary()).view_box(16.,16.)).a11y_hidden()).on_press(|s: &mut Shell| s.accounts.move_by(s.language, -1)),
                action("accounts-next", NEXT[l]).size(44.0, 44.0).radius(12.0).border(1.0, t::edge())
                    .fill(t::card()).child(el().size(14.,14.).shape(rune::Shape::new().stroke_svg("M6 3l4 5-4 5",1.6,rune::LineCap::Round,t::primary()).view_box(16.,16.)).a11y_hidden()).on_press(|s: &mut Shell| s.accounts.move_by(s.language, 1)),
            ));
        }
    } else {
        let mut group = grid::grid("preview-account-grid", LIST[l]);
        let featured = a.active.filter(|i| ids.contains(i)).unwrap_or(ids[focused]);
        for i in ids {
            group = group.child(grid_card(s, i, i == featured))
        }
        page = page.child(group);
    }
    page
}

fn back(l: usize) -> El {
    control("accounts-back", RETURN[l], false).on_press(|s: &mut Shell| {
        if s.accounts.panel == Panel::EnrolledDetails {
            s.stop_session_task();
        }
        s.accounts.close_context_menu();
        s.accounts.nick = TextEdit::new("");
        s.accounts.panel = Panel::Browse;
    })
}

fn open_owned_history(s:&mut Shell,tx:&mut rune::Tx, id:&'static str) {
    if id!="v-1" || s.is_locked() || s.accounts.private_mode() || s.route!=crate::Route::Accounts
        || s.accounts.panel!=Panel::Profile(0) || !s.accounts.has_account(0)
        || !valid_owned_activity(s) {return;}
    s.navigate(crate::Route::ValorantProfile);
    if s.route!=crate::Route::ValorantProfile{return;}
    s.accounts.own_history_return=true;
    s.valorant_profile.open_abyss_report();
    crate::preview_abyss_report::start_art(s);
    tx.focus_when_shown("val-back",true);
}

pub(crate) fn return_to_owned_history(s:&mut Shell,tx:&mut rune::Tx)->bool {
    if !std::mem::take(&mut s.accounts.own_history_return) {return false;}
    if !s.is_locked() && !s.accounts.private_mode() && s.accounts.has_account(0) {
        open_profile_account(s);
        tx.focus_when_shown("account-history-v-1",true);
        return true;
    }
    false
}

fn valid_owned_activity(s:&Shell)->bool {
    matches!(&s.account_phase,AccountPhase::Ready(job,AccountResult::Activity{analytics:Some(owned),..})
        if job.operation==Operation::Activity(ACCOUNTS[0].key) && job.epoch==s.vault_epoch && owned.is_complete_reference())
}

fn activity_note(s: &Shell, i: usize) -> El {
    if i==0 && !s.is_locked() && !s.accounts.private_mode() && valid_owned_activity(s) {
        return crate::preview_account_history::view(s,&s.accounts.own_history_art.images,Some(open_owned_history));
    }
    const TITLE: Lang = ["Match history", "Historique des parties", "경기 기록"];
    const LOADING: Lang = ["Loading demo history…", "Chargement de l’historique fictif…", "가상 기록 불러오는 중…"];
    const UNAVAILABLE: Lang = ["Demo history unavailable", "Historique fictif indisponible", "가상 기록을 확인할 수 없습니다"];
    const EMPTY: Lang = ["No recorded matches", "Aucune partie enregistrée", "기록된 경기가 없습니다"];
    let l = s.language;
    let operation = Operation::Activity(ACCOUNTS[i].key);
    let status = if s.account_phase.operation() != Some(operation) {
        UNAVAILABLE[l].to_owned()
    } else {
        match s.account_phase {
            AccountPhase::Pending(_) => LOADING[l].to_owned(),
            AccountPhase::Ready(_, AccountResult::Activity { matches: 0, .. }) => EMPTY[l].to_owned(),
            AccountPhase::Ready(_, AccountResult::Activity { matches, days, .. }) => match l {
                1 => format!("{matches} parties sur {days} jours actifs"),
                2 => format!("활동 {days}일, 경기 {matches}회"),
                _ => format!("{matches} matches across {days} active days"),
            },
            _ => UNAVAILABLE[l].to_owned(),
        }
    };
    col().key("account-history").w_full().gap(t::step(2.0))
        .child(body(TITLE[l]))
        .child(row().role("status").child(subdued(status)))
}

fn profile(s: &Shell, i: usize) -> El {
    let a = &s.accounts;
    let l = s.language;
    let entry = &ACCOUNTS[i];
    let mut header = row()
        .w_full()
        .center_y()
        .gap(t::step(3.0))
        .child(back(l))
        .child(artwork(a.art.portraits[i].as_ref(), t::step(12.0), "○"))
        .child(body(a.identity(i, l)))
        .child(row().gap(8.).center_y().flex_wrap().min_w(0.)
            .child(subdued(format!("{} : {}", REGION[l], entry.region)))
            .child(subdued(format!("{} {}", LEVEL[l], entry.level))))
        .child(el().grow(1.0));
    if a.active == Some(i) {
        header = header.child(subdued(ACTIVE[l]))
    }
    let mut page = col().w_full().gap(t::step(3.0)).child(header);
    for (g, r) in entry.ranks.iter().enumerate() {
        let Some(rank) = r else { continue };
        page = page.child(
            row()
                .w_full()
                .h(t::step(15.0))
                .center_y()
                .px(t::step(4.0))
                .gap(t::step(3.0))
                .fill(t::card())
                .radius(t::step(3.0))
                .child(artwork(a.art.icons[g].as_ref(), t::step(5.0), ""))
                .child(body(GAMES[g][l]))
                .child(el().grow(1.0))
                .child(artwork(a.art.badges[i][g].as_ref(), t::step(7.0), ""))
                .child(body(format!("{} {}", rank.tier[l], rank.division)))
                .child(subdued(rank.points)),
        );
    }
    if i == 0 && !a.private_mode() {
        page = page.child(row().gap(8.0).center_y()
            .child(action("open-riot-profile",["Riot profile", "Profil Riot", "라이엇 프로필"][l])
                .child(body(["Riot", "Riot", "라이엇"][l]))
                .on_press(|s:&mut Shell| s.navigate(crate::Route::RiotProfile)))
            .child(action("open-league-profile","League of Legends").child(body("League of Legends"))
                .on_press(|s:&mut Shell| s.navigate(crate::Route::LeagueProfile)))
            .child(action("open-valorant-profile","VALORANT").child(body("VALORANT"))
                .on_press(|s:&mut Shell| s.navigate(crate::Route::ValorantProfile)))
            .child(action("open-tft-profile","Teamfight Tactics").child(body("Teamfight Tactics"))
                .on_press(|s:&mut Shell| s.navigate(crate::Route::TftProfile))));
    }
    let mut buttons = row()
        .w_full()
        .center_y()
        .gap(t::step(2.0))
        .child(subdued(format!(
            "{} : {}",
            AUTH[l],
            if entry.protected {
                CONFIGURED[l]
            } else {
                NONE[l]
            }
        )))
        .child(el().grow(1.0));
    if !a.private {
        if entry.protected {
            buttons = buttons.child(crate::preview_totp_flow::button(s, i));
        }
        buttons = buttons.child(
            context_menu::trigger(s,i,false),
        );
    }
    let label = if a.active == Some(i) {
        START[l]
    } else if entry.needs_connection {
        CONNECT[l]
    } else {
        USE[l]
    };
    let content=page.child(buttons.child(
        control("account-profile-action",label,true)
            .on_press(move|s:&mut Shell,tx:&mut rune::Tx|activate_account(s,i,tx)),
    )).child(activity_note(s,i));
    col().key("account-profile-scroll").w_full().grow(1.0).min_h(0.0)
        .scroll(rune::ScrollSpec{stick_bottom:false}).child(content)
}

const SKIP: Lang = ["Skip", "Ignorer", "건너뛰기"];
const SKIP_LABEL: Lang = ["Use account without launching", "Utiliser le compte sans lancer de jeu", "게임 실행 없이 계정 사용"];
const CLOSE_CHOICE: Lang = ["Close", "Fermer", "닫기"];
const LAUNCH_BUSY: Lang = [
    "Waiting for the local demo response…",
    "En attente de la réponse locale de la démo…",
    "로컬 데모 응답 대기 중…",
];
const LAUNCH_FAILED: Lang = [
    "Demo action not confirmed. No automatic retry.",
    "Action de démo non confirmée. Aucune relance automatique.",
    "데모 작업이 확인되지 않았습니다. 자동으로 다시 시도하지 않습니다.",
];
const SESSION_MISSING: Lang = [
    "This demo account needs a saved session. No account was switched.",
    "Ce compte de démo a besoin d’une session enregistrée. Le compte actif n’a pas changé.",
    "이 데모 계정에는 저장된 세션이 필요합니다. 활성 계정은 변경되지 않았습니다.",
];

fn activate_account(s: &mut Shell, index: usize, tx: &mut rune::Tx) {
    if s.is_locked() {
        return;
    }
    let mode = s.preview_launch_mode();
    if let Some(request) = s.accounts.use_account(index, mode) {
        s.request_preview_game_choice(request);
    } else {
        match s.accounts.panel {
            Panel::Choose(Chooser { choice, .. }) => {
                tx.focus(if choice.can_skip() { "account-skip" } else { "account-choice-close" }, true);
            }
            Panel::Connect(..) => tx.focus("accounts-back", true),
            _ => {}
        }
    }
}

fn choose(s: &mut Shell, selection: Selection, tx: &mut rune::Tx) {
    if s.is_locked() {
        return;
    }
    let Panel::Choose(chooser) = s.accounts.panel else { return };
    if let Some(request) = s.accounts.select_game(selection) {
        s.request_preview_game_choice(request);
    } else {
        if matches!(s.accounts.panel, Panel::Connect(..)) {
            tx.focus("accounts-back", true);
        } else {
            chooser.origin.focus(tx);
        }
    }
}

fn return_to(s: &mut Shell, origin: Origin, tx: &mut rune::Tx) {
    s.accounts.panel = origin.panel();
    origin.focus(tx);
}

fn game_index(game: Game) -> usize {
    match game {
        Game::League => 0,
        Game::Valorant => 1,
        Game::Tft => 2,
    }
}

/// Full-window, focus-trapped synthetic chooser layered over its real origin.
/// As elsewhere in the preview, no OS dialog or Riot launcher is involved.
pub(crate) fn game_choice(s: &Shell) -> Option<El> {
    if s.is_locked() || s.route != crate::Route::Accounts {
        return None;
    }
    let l = s.language;
    let overlay = || game_choice_view::screen(CHOOSE[l]);
    match s.accounts.panel {
        Panel::Choose(Chooser { choice, .. }) => {
            let close = game_choice_view::dismiss(
                if choice.can_skip() { SKIP_LABEL[l] } else { CLOSE_CHOICE[l] },
                choice.can_skip().then_some(SKIP[l]),
            )
            .on_press(move |s: &mut Shell, tx: &mut rune::Tx| choose(s, choice.dismiss(), tx));
            let mut games = game_choice_view::options();
            for game in Game::ALL {
                let index = game_index(game);
                games = games.child(
                    game_choice_view::game(
                        ["play-lol", "play-valorant", "play-tft"][index],
                        GAMES[index][l],
                        [152.0, 120.0, 140.0][index],
                        s.accounts.art.icons[index].as_ref(),
                    )
                    .on_press(move |s: &mut Shell, tx: &mut rune::Tx| choose(s, Selection::Game(game), tx)),
                );
            }
            let cancel = game_choice_view::cancel(CANCEL[l])
                .on_press(|s: &mut Shell, tx: &mut rune::Tx| choose(s, Selection::Cancel, tx));
            Some(overlay()
                .modal_tx(false, move |s: &mut Shell, tx| choose(s, choice.dismiss(), tx))
                .child(game_choice_view::header(close))
                .child(game_choice_view::content(games, cancel)))
        }
        Panel::LaunchPending(pending) => {
            let waiting = matches!(&s.account_phase,
                AccountPhase::Pending(job) if job.operation == Operation::DemoLaunch(pending.request));
            let message = if waiting { LAUNCH_BUSY[l] } else { LAUNCH_FAILED[l] };
            let mut status = col().key("account-choice-feedback").w_full().grow(1.0).center().gap(16.0)
                .child(subdued(message).role("status").key("account-launch-status"));
            let screen = overlay();
            if waiting {
                Some(screen.modal_trap().child(status))
            } else {
                status = status.child(control("accounts-back", RETURN[l], false)
                    .on_press(move |s: &mut Shell, tx: &mut rune::Tx| return_to(s, pending.origin, tx)));
                Some(screen.modal_tx(false, move |s: &mut Shell, tx: &mut rune::Tx| return_to(s, pending.origin, tx))
                    .child(status))
            }
        }
        _ => None,
    }
}


const ADD_RIOT: Lang = ["Add a Riot account", "Ajouter un compte Riot", "Riot 계정 추가"];
const ADD_BROWSER: Lang = [
    "Sign in with Riot in browser",
    "Se connecter à Riot dans le navigateur",
    "브라우저에서 Riot 로그인",
];
const ADD_LOCAL: Lang = [
    "Use the active Riot Client account",
    "Utiliser le compte actif du client Riot",
    "Riot 클라이언트의 활성 계정 사용",
];
const ADD_DEMO_HELP: Lang = [
    "Demo only. No browser or Riot client opens.",
    "Démo uniquement. Aucun navigateur ni client Riot ne s’ouvre.",
    "데모 전용입니다. 브라우저나 Riot 클라이언트를 열지 않습니다.",
];
const ADD_LOOKUP: Lang = ["Checking demo sources…", "Vérification des sources de démo…", "데모 연결 방식 확인 중…"];
const ADD_CONNECTING: Lang = ["Connecting demo account…", "Connexion du compte fictif…", "가상 계정 연결 중…"];
const ADD_CANCELLING: Lang = ["Ending the demo attempt…", "Annulation de la tentative fictive…", "가상 연결 시도 취소 중…"];
const ADD_FAILED: Lang = ["Could not add the demo account.", "Impossible d’ajouter le compte fictif.", "가상 계정을 추가하지 못했어요."];
const ADD_CANCEL_FAILED: Lang = [
    "Cancellation not confirmed. Waiting for the attempt to finish.",
    "Annulation non confirmée. En attente de la fin de la tentative.",
    "취소가 확인되지 않았습니다. 연결 시도가 끝날 때까지 기다리는 중입니다.",
];
const TRY_AGAIN: Lang = ["Try again", "Réessayer", "다시 시도"];
const LOCAL_ONLY: Lang = ["Local demo account", "Compte fictif local", "로컬 가상 계정"];
const BROWSER_ONLY: Lang = ["Browser demo account", "Compte fictif navigateur", "브라우저 가상 계정"];
const ENROLLED_SESSION_MISSING: Lang = [
    "No reusable session. Save a demo session before verifying its demo QR.",
    "Aucune session réutilisable. Enregistre une session de démo avant de vérifier son QR fictif.",
    "재사용 가능한 세션이 없어요. 데모 QR을 확인하기 전에 데모 세션을 저장하세요.",
];

const ENROLLED_SESSION_SAVED: Lang = [
    "Demo session saved. Verify it separately with the demo QR.",
    "Session de démo enregistrée. Vérifie-la ensuite avec le QR fictif.",
    "데모 세션을 저장했어요. 별도로 데모 QR을 확인하세요.",
];

pub(crate) fn enrollment_add_allowed(s: &Shell) -> bool {
    !s.is_locked() && s.accounts.panel==Panel::Browse && s.accounts.can_open_enrollment(s.enrollment.phase())
}

pub(crate) fn owned_detail_page(s:&Shell)->Option<El> {
    let a=&s.accounts;
    if s.is_locked() || a.private_mode() || !a.has_account(0) {return None;}
    let own=match a.panel{
        Panel::Profile(0)=>true,
        Panel::Edit(0)=>a.edit_flow.opened_from_profile(0),
        Panel::Choose(chooser)=>matches!(chooser.origin,Origin::Profile(0)),
        Panel::LaunchPending(pending)=>matches!(pending.origin,Origin::Profile(0)),
        _=>false,
    };
    own.then(||detail_view::view(s))
}

pub(crate) fn zero_account_page(s: &Shell) -> Option<El> {
    (s.accounts.account_count()==0 && matches!(s.accounts.panel, Panel::Browse | Panel::Add))
        .then(||crate::preview_empty_accounts::view(s,start_add,start_first_add))
}

fn start_add(s: &mut Shell, tx: &mut rune::Tx) {
    start_add_at(s,tx,"accounts-add");
}

fn start_first_add(s: &mut Shell, tx: &mut rune::Tx) {
    start_add_at(s,tx,"accounts-add-first");
}

fn start_add_at(s: &mut Shell, tx: &mut rune::Tx, origin:&'static str) {
    if enrollment_add_allowed(s) {
        s.accounts.add_origin=origin;
        s.accounts.panel = Panel::Add;
        s.request_preview_enrollment(EnrollmentSource::Automatic);
        tx.focus_when_shown("account-add-browser", true);
    }
}

fn choose_add(s: &mut Shell, source: EnrollmentSource, tx: &mut rune::Tx) {
    if !s.is_locked() && s.accounts.panel == Panel::Add {
        s.request_preview_enrollment(source);
        tx.focus_when_shown("account-add-cancel", true);
    }
}

fn cancel_add(s: &mut Shell, tx: &mut rune::Tx) {
    if s.accounts.panel != Panel::Add || s.is_locked() {
        return;
    }
    let pending = matches!(s.enrollment.phase(), EnrollmentPhase::Pending(_) | EnrollmentPhase::Cancelling{..});
    s.request_preview_enrollment_cancel();
    if !pending {
        s.accounts.finish_preview_enrollment_cancel();
        tx.focus_when_shown(s.accounts.add_origin, true);
    }
}

fn sources_after_error(s: &mut Shell, tx: &mut rune::Tx) {
    if !s.is_locked() && s.accounts.panel == Panel::Add {
        s.enrollment.back_to_sources();
        tx.focus_when_shown("account-add-browser", true);
    }
}

fn enrollment_details(s: &Shell) -> El {
    let a = &s.accounts;
    let l = s.language;
    let Some(source) = a.enrolled else { return browse(s) };
    let browser = source == EnrollmentSource::Browser;
    let mut details = crate::panel().key("enrolled-account-details").px(16.0).py(16.0).gap(10.0)
        .child(body(a.identity(ENROLLED_INDEX, l)))
        .child(subdued(if browser { BROWSER_ONLY[l] } else { LOCAL_ONLY[l] }));
    if a.enrolled_reusable() {
        if !browser {
            details = details.child(subdued(ENROLLED_SESSION_SAVED[l]).wrap());
        }
        if !a.private {
            details = details.child(crate::preview_enrollment_flow::qr_button(s));
        }
    } else if !browser {
        details = details.child(subdued(ENROLLED_SESSION_MISSING[l]).wrap());
        if !a.private {
            details = details.child(crate::preview_enrollment_flow::save_session_button(s));
        }
    }
    details.child(subdued(DEMO_ONLY[l])).child(row().child(back(l)))
}

/// Attached last to the unlocked workspace. The ordinary grid remains under
/// the scrim, but Rune traps keyboard, pointer and accessibility on the modal.
pub(crate) fn enrollment_overlay(s: &Shell) -> Option<El> {
    if s.is_locked() || s.route != crate::Route::Accounts || s.accounts.panel != Panel::Add {
        return None;
    }
    use crate::account_editor_ui::{self as modal};
    let l = s.language;
    let phase = s.enrollment.phase();
    let blocked = matches!(phase, EnrollmentPhase::Pending(_) | EnrollmentPhase::Cancelling{..});
    let mut header = row().key("account-add-header").w_full().h(42.0).gap(12.0).center_y()
        .child(row().size(40.0,40.0).radius(20.0).border(1.0,t::edge()).center()
            .fill(rune::Color::srgb(0x1d1d1f))
            .child(modal::glyph(modal::FINGERPRINT, 16., t::primary())).a11y_hidden())
        .child(text(ADD_RIOT[l]).font(rune::tok::TextStyle::new(15.,650.)).color(t::primary()).role("heading").level(2))
        .child(el().grow(1.0));
    if !blocked {
        header = header.child(action("account-add-close", CLOSE_CHOICE[l]).size(38.0,36.0).px(0.0)
            .fill(rune::Color::TRANSPARENT).hover_fill(t::muted()).focus_ring(2.,0.,t::accent())
            .child(modal::glyph(modal::CLOSE, 16., t::primary())).on_press(cancel_add));
    }

    let content = match phase {
        EnrollmentPhase::Choosing => col().key("account-add-sources").w_full().px(8.).gap(12.)
            .child(action("account-add-browser", ADD_BROWSER[l]).w_full().h(34.0).radius(12.0).gap(8.).fill(rune::Color::srgb(0xccc8c2)).hover_fill(t::primary()).focus_ring(2.,1.,t::accent())
                .child(modal::glyph(modal::EXTERNAL, 16., t::body()))
                .child(text(ADD_BROWSER[l]).font(type_::BODY).color(t::body()))
                .on_press(|s: &mut Shell, tx: &mut rune::Tx| choose_add(s, EnrollmentSource::Browser, tx)))
            .child(subdued(ADD_DEMO_HELP[l]).font(rune::tok::TextStyle::new(10.,450.)).wrap())
            .child(action("account-add-local", ADD_LOCAL[l]).w_full().h(34.0).radius(12.0).gap(8.).fill(rune::Color::srgb(0x17181b)).border(1.0,rune::Color::srgb(0x3c3d40)).focus_ring(2.,1.,t::accent())
                .child(modal::glyph(modal::GAMEPAD, 16., t::primary()))
                .child(body(ADD_LOCAL[l]))
                .on_press(|s: &mut Shell, tx: &mut rune::Tx| choose_add(s, EnrollmentSource::LocalClient, tx))),
        EnrollmentPhase::Pending(ticket) => col().key("account-add-pending").w_full().gap(10.0)
            .child(subdued(if ticket.source == EnrollmentSource::Automatic { ADD_LOOKUP[l] } else { ADD_CONNECTING[l] })
                .key("account-add-status").role("status"))
            .child(subdued(ADD_DEMO_HELP[l]).font(rune::tok::TextStyle::new(10.,450.)).wrap())
            .child(row().w_full().justify_end().child(action("account-add-cancel", CANCEL[l])
                .child(body(CANCEL[l])).on_press(cancel_add))),
        EnrollmentPhase::Cancelling{ack,..} => col().key("account-add-cancelling").w_full().gap(10.0)
            .child(subdued(if matches!(ack,Some(Err(_))|Some(Ok(false))) { ADD_CANCEL_FAILED[l] } else { ADD_CANCELLING[l] })
                .key("account-add-status").role("status").wrap()),
        EnrollmentPhase::Failed { source, .. } => col().key("account-add-error").w_full().gap(12.0)
            .child(subdued(ADD_FAILED[l]).role("alert").key("account-add-status"))
            .child(row().w_full().justify_end().gap(8.0)
                .child(action("account-add-back", RETURN[l]).child(body(RETURN[l])).on_press(sources_after_error))
                .child(action("account-add-retry", TRY_AGAIN[l]).child(body(TRY_AGAIN[l]))
                    .on_press(move |s: &mut Shell, tx: &mut rune::Tx| choose_add(s, source, tx)))),
        EnrollmentPhase::Idle | EnrollmentPhase::Added(_) => col().key("account-add-idle-fallback").w_full().gap(10.0)
            .child(subdued(ADD_FAILED[l]).role("status").key("account-add-status")),
    };
    let dialog = col().key("account-enrollment").role("dialog").label(ADD_RIOT[l])
        .w_full().max_w(576.0).min_h(276.0).px(40.0).py(40.0).gap(38.0)
        .radius(40.0).border(1.0,rune::Color::srgb(0x656460)).fill(rune::Color::srgb(0x141517))
        .shadow(4.,12.,rune::Color::srgba(0x000000b3)).shadow(24.,52.,rune::Color::srgba(0x00000099))
        .child(header).child(content);
    let dialog = if blocked { dialog.modal_trap() } else { dialog.modal_tx(false, cancel_add) };
    Some(col().key("account-enrollment-layer").absolute(0.0,0.0)
        .w_full().h_full().center().px(16.0)
        .fill(rune::Color::srgba(0x00000080)).child(dialog))
}

fn launch_origin(s: &Shell, origin: Origin) -> El {
    match origin {
        Origin::Collection(_) => browse(s),
        Origin::Profile(i) => profile(s, i),
    }
}

fn panel_content(s: &Shell) -> El {
    let a = &s.accounts;
    let l = s.language;
    let panel = col()
        .w_full()
        .gap(t::step(4.0))
        .items_center()
        .py(t::step(5.0));
    match a.panel {
        Panel::Browse => browse(s),
        Panel::Profile(i) => profile(s, i),
        Panel::Edit(i) => account_edit_flow::background(s,i),
        Panel::Choose(chooser) => launch_origin(s, chooser.origin),
        Panel::LaunchPending(pending) => launch_origin(s, pending.origin),
        Panel::SignOut(i) => panel
            .child(body(CONFIRM[l]))
            .child(subdued(a.identity(i, l)))
            .child(
                row()
                    .gap(t::step(3.0))
                    .child(
                        control("accounts-back", CANCEL[l], false)
                            .on_press(|s: &mut Shell| s.accounts.panel = Panel::Browse),
                    )
                    .child(control("account-confirm-out", SIGN_OUT[l], false).on_press(
                        move |s: &mut Shell| {
                            if !s.is_locked() && s.accounts.begin_sign_out(i) {
                                s.request_preview_sign_out(i);
                            }
                        },
                    )),
            ),
        Panel::SignOutPending(i) => {
            let waiting = matches!(&s.account_phase,
                AccountPhase::Pending(job) if job.operation == Operation::DemoSignOut(i));
            let mut content = panel.child(subdued(if waiting { LAUNCH_BUSY[l] } else { LAUNCH_FAILED[l] })
                .role("status").key("account-sign-out-status"));
            if !waiting {
                content = content.child(back(l));
            }
            content
        }
        Panel::GamePreview(game, origin) => {
            let mut notice = panel;
            if let Some(game) = game {
                let g = game_index(game);
                notice = notice.child(artwork(a.art.icons[g].as_ref(), t::step(10.0), ""))
                    .child(body(GAMES[g][l]));
            }
            notice.child(subdued(DEMO_LAUNCH[l]).role("status"))
                .child(control("accounts-back", RETURN[l], false)
                    .on_press(move |s: &mut Shell, tx: &mut rune::Tx| return_to(s, origin, tx)))
        }
        Panel::Connect(_, origin) => panel
            .child(body(CONNECT[l]))
            .child(subdued(SESSION_MISSING[l]).role("status"))
            .child(control("accounts-back", RETURN[l], false)
                .on_press(move |s: &mut Shell, tx: &mut rune::Tx| return_to(s, origin, tx))),
        Panel::EnrolledDetails => enrollment_details(s),
        Panel::Add => browse(s),
    }
}

/// Desktop collection heading includes the existing count and controls.
/// Modal backdrops retain the same collection geometry.
pub(crate) fn collection_page(s:&Shell,width:f32)->Option<El> {
    let a=&s.accounts;let l=s.language;
    let collection=match a.panel{
        Panel::Browse|Panel::Add=>true,
        Panel::Edit(i)=>!a.edit_flow.opened_from_profile(i),
        Panel::Choose(chooser)=>matches!(chooser.origin,Origin::Collection(_)),
        Panel::LaunchPending(pending)=>matches!(pending.origin,Origin::Collection(_)),
        _=>false,
    };
    if !collection{return None;}
    let mut header=row().key("page-title").w_full().h(64.).px(24.).gap(12.).center_y()
        .child(peaks_rune::native_ui::workspace_heading(crate::labels::NAV_LABELS[l][0],24.,600.)
            .role("heading").level(1))
        .child(row().size(20.,20.).center().radius(10.).fill(t::muted()).child(
            text(a.account_count().to_string()).font(rune::tok::TextStyle::new(12.,400.).family(peaks_rune::native_ui::WORKSPACE_BODY)).color(t::secondary())));
    let wide=width>=580.;
    if wide{header=header.child(el().grow(1.)).child(toolbar(s,width,true));}
    let mut page=crate::panel().key("preview-accounts-page").grow(1.).min_h(0.).min_w(0.).fill(t::surface()).child(header);
    if !wide{page=page.child(row().w_full().px(24.).pb(10.).child(toolbar(s,width,true)));}
    Some(page.child(el().w_full().h(1.).fill(t::edge()))
        .child(col().grow(1.).min_h(0.).px(24.).pt(if a.carousel{58.}else{62.}).pb(8.)
            .scroll(rune::ScrollSpec{stick_bottom:false}).child(browse_cards(s,false)))
        .child(row().w_full().px(24.).pb(24.).justify_end().child(
            control("accounts-private",PRIVACY[l],a.private).on_press(|s:&mut Shell,tx:&mut rune::Tx|{
                tx.instant();s.set_preview_private(!s.accounts.private);
            }))))
}

pub(crate) fn view(shell: &Shell) -> El {
    let a = &shell.accounts;
    let l = shell.language;
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(t::step(2.0))
        .child(panel_content(shell))
        .child(el().grow(1.0))
        .child(
            row().w_full().justify_end().child(
                control("accounts-private", PRIVACY[l], a.private)
                    .on_press(|s: &mut Shell, tx: &mut rune::Tx| {
                        tx.instant();
                        s.set_preview_private(!s.accounts.private);
                    }),
            ),
        )
}

#[cfg(test)]
#[path = "../qa/shared_watchlist_capture.rs"]
mod grid_capture;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_account_grid_preview_captures_equivalent_no_art_faces() {
        preview_grid(Artwork::default(), "PEAKS_QA_ACCOUNT_GRID_DIR");
    }

    #[test]
    fn shared_account_grid_preview_captures_catalogue_portraits() {
        let cache = ImageCache::new(Arc::new(|| {}));
        let portraits = Artwork::queue_portraits(&cache);
        for image in portraits[..2].iter().flatten() {
            assert!(image.wait().is_ok());
        }
        assert!(portraits[0].is_some() && portraits[1].is_some() && portraits[2].is_none());
        preview_grid(Artwork { portraits, ..Artwork::default() }, "PEAKS_QA_ACCOUNT_PORTRAITS_DIR");
    }

    fn preview_grid_runtime(art: Artwork) -> rune::Runtime<Shell> {
        // Use the actual workspace without scheduling its fixture art loader.
        // Artwork, when tested, comes from the exact normal portrait loader.
        let mut rt = crate::preview_boot::preview_app_in_population(
            None,
            crate::preview_updates_flow::Startup::default(),
            crate::preview_accounts::Population::Empty,
        ).headless_runtime(
            (1080.,680.), rune::Env {system_dark:true,scale:1.},
        );
        rt.update(move |s, _| {
            s.route = crate::Route::Accounts;
            s.language=1;
            s.collapsed=false;
            s.accounts=State::default();
            s.accounts.art=art;
        });
        rt.frame(0.);
        rt
    }

    #[test]
    fn preview_smoke_moves_only_on_mounted_active_grid() {
        let cache=ImageCache::new(Arc::new(||{}));
        let smoke=cache.load_scaled(&include_bytes!("../assets/account-smoke.png")[..],228.,2.);
        assert!(smoke.wait().is_ok());
        let mut rt=preview_grid_runtime(Artwork{smoke:Some(smoke),..Artwork::default()});
        let key=peaks_rune::native_account_smoke::KEY;
        let rotation=|r:&rune::Runtime<Shell>|r.presented_pose(key).unwrap().rotation();
        assert_eq!(rt.elements().iter().filter(|e|e.key.as_deref()==Some(key)).count(),1);
        let start=rotation(&rt);
        for _ in 0..32 {rt.frame(0.25);}
        assert!((rotation(&rt)-start).abs()>0.05,"the shown smoke must drift, not remain static");
        rt.update(|s,_|s.app_preferences.reduce_motion=true);
        rt.frame(0.25);
        let reduced=rotation(&rt);
        for _ in 0..4 {rt.frame(0.25);}
        assert_eq!(rotation(&rt),reduced);
        rt.update(|s,_|{s.app_preferences.reduce_motion=false;s.accounts.filter.replace_text("peaks");});
        rt.frame(0.25);
        assert!(rt.presented_pose(key).is_none(),"filtered active account must not leave a loop mounted");
        rt.update(|s,_|s.accounts.filter.replace_text(""));
        rt.frame(0.25);
        assert!(rt.presented_pose(key).is_some());
        rt.update(|s,_|s.accounts.carousel=true);
        rt.frame(0.25);
        assert!(rt.presented_pose(key).is_none());
        rt.update(|s,_|{s.accounts.carousel=false;s.route=crate::Route::Search;});
        rt.frame(0.25);
        assert!(rt.presented_pose(key).is_none());
        rt.update(|s,_|{s.route=crate::Route::Accounts;s.accounts.active=None;});
        rt.frame(0.25);
        assert!(rt.presented_pose(key).is_none(),"signed-out grid must not mount the decoration");
    }

    fn preview_grid(art: Artwork, output: &'static str) {
        let mut rt = preview_grid_runtime(art);
        let tree = rt.accessibility_json().to_string();
        for label in ["Aurélïne", "peaks", "serein", "Diamant", "Ascendant", "Platine"] {
            assert!(tree.contains(label), "missing {label}");
        }
        for (index, file) in ["preview-a.rgba","preview-b.rgba","preview-c.rgba"].into_iter().enumerate() {
            grid_capture::capture_in(&mut rt, &format!("preview-account-face-{index}"), file, output);
        }
    }

    #[test]
    fn shared_account_grid_preview_carousel_captures_common_bounds_and_keyboard() {
        use rune::rune_a11y::Action;
        let mut rt = preview_grid_runtime(Artwork::default());
        assert!(rt.accessibility_action("accounts-carousel", Action::Click, None));
        rt.step_headless(0.017);
        assert_eq!(rt.state.accounts.focused, 0);
        grid_capture::capture_in(&mut rt, "preview-account-carousel", "preview-carousel-first.rgba",
            "PEAKS_QA_ACCOUNT_PORTRAITS_DIR");
        rt.update(|_,tx| tx.focus("accounts-next",true));
        rt.step_headless(0.017);
        rt.key(rune::KeyEvent::from(rune::Key::Enter));
        rt.step_headless(0.017);
        assert_eq!(rt.state.accounts.focused, 1);
        grid_capture::capture_in(&mut rt, "preview-account-carousel", "preview-carousel-next.rgba",
            "PEAKS_QA_ACCOUNT_PORTRAITS_DIR");
    }
    #[test]
    fn filter_and_cycle_use_stable_account_indices() {
        let mut a = State::default();
        a.filter.replace_text(" EUw ");
        assert_eq!(a.visible(1), [0, 1]);
        a.move_by(1, -1);
        assert_eq!(a.focused, 1);
        a.move_by(1, 1);
        assert_eq!(a.focused, 0);
        a.filter.replace_text("nobody");
        a.move_by(1, 1);
        assert!(a.visible(1).is_empty());
    }
    #[test]
    fn nickname_uses_unicode_boundaries_without_mutating_previous_value_on_rejection() {
        let french="Compte principal de la maison";
        let korean="\u{d55c}\u{ae00} \u{ac04}\u{aca9}";
        assert_eq!(normalize_nickname(french), Ok(french));
        assert_eq!(normalize_nickname(&format!("\u{3000}{korean}\u{00a0}")), Ok(korean));
        assert_eq!(normalize_nickname(&"\u{ac00}".repeat(64)).map(str::len), Ok(192));
        assert_eq!(normalize_nickname(&"\u{ac00}".repeat(65)), Err(NicknameError::TooLong));
        for c in ['\u{0085}', '\u{202e}', '\u{e000}', '\u{0378}'] {
            assert_eq!(normalize_nickname(&format!("{c}{french}")), Err(NicknameError::UnsupportedCharacter));
        }
        let mut state = State::default();
        state.begin_edit(0);
        state.nick.replace_text(french);
        state.save_nickname();
        assert_eq!(state.tile_name(0, 0), french);
        state.begin_edit(0);
        state.nick.replace_text(&"\u{ac00}".repeat(65));
        state.save_nickname();
        assert_eq!(state.tile_name(0, 0), french);
        assert!(matches!(state.panel, Panel::Edit(0)));
        assert_eq!(state.nick.text.chars().count(),65);
    }

    #[test]
    fn privacy_resets_editors_and_never_searches_real_identifiers_or_nicknames() {
        let mut a = State::default();
        a.begin_edit(0);
        a.nick.replace_text("  support  ");
        a.save_nickname();
        assert_eq!(a.tile_name(0, 0), "support");
        a.filter.replace_text("support");
        a.begin_edit(0);
        a.set_private(true);
        assert!(a.filter.text.is_empty() && a.nick.text.is_empty());
        assert_eq!(a.panel, Panel::Browse);
        for l in 0..3 {
            assert_eq!(a.tile_name(0, l), ACCOUNTS[0].alias[l]);
            for word in ["support", "Aurélïne", "#0001", "serein"] {
                a.filter.replace_text(word);
                assert!(a.visible(l).is_empty());
            }
        }
        a.filter.replace_text("joueur 2");
        assert_eq!(a.visible(1), [1]);
    }
    #[test]
    fn active_start_has_no_skip_and_closing_it_preserves_profile() {
        let mut a = State { panel: Panel::Profile(0), ..State::default() };
        assert_eq!(a.use_account(0, Mode::Ask), None);
        let Panel::Choose(chooser) = a.panel else { panic!("no chooser"); };
        assert!(!chooser.choice.can_skip());
        assert_eq!(a.select_game(chooser.choice.dismiss()), None);
        assert_eq!(a.panel, Panel::Profile(0));
        assert_eq!(a.active, Some(0));
        assert_eq!(a.use_account(0, Mode::Ask), None);
        assert_eq!(a.select_game(Selection::Game(Game::Valorant)),
            Some(Request::Launch { account: 0, game: Some(Game::Valorant) }));
        assert!(!a.complete_preview_launch(Outcome::Connected { account: 0, launch_unavailable: true }));
        assert!(a.complete_preview_launch(Outcome::LaunchUnavailable { account: 0 }));
        assert_eq!(a.active, Some(0));
    }

    #[test]
    fn saved_inactive_ask_cancel_noops_and_skip_commits_only_confirmed_ack() {
        let mut a = State::default();
        assert_eq!(a.use_account(2, Mode::Ask), None);
        let Panel::Choose(chooser) = a.panel else { panic!("no chooser"); };
        assert!(chooser.choice.can_skip());
        assert_eq!(a.select_game(Selection::Cancel), None);
        assert_eq!((a.panel, a.active, a.focused), (Panel::Browse, Some(0), 0));

        assert_eq!(a.use_account(2, Mode::Ask), None);
        assert_eq!(a.select_game(Selection::Skip), Some(Request::Connect { account: 2, game: None }));
        assert_eq!((a.active, a.focused), (Some(0), 0));
        assert_eq!(a.select_game(Selection::Skip), None);
        assert!(!a.complete_preview_launch(Outcome::Connected { account: 0, launch_unavailable: false }));
        assert!(a.complete_preview_launch(Outcome::Connected { account: 2, launch_unavailable: false }));
        assert_eq!((a.panel, a.active, a.focused), (Panel::Browse, Some(2), 2));
    }

    #[test]
    fn missing_session_and_reset_do_not_switch_account() {
        let mut a = State::default();
        assert_eq!(a.use_account(1, Mode::Ask), None);
        assert_eq!(a.panel, Panel::Connect(1, Origin::Collection(1)));
        assert_eq!(a.active, Some(0));
        a.reset_editors();
        assert_eq!(a.use_account(2, Mode::Off), Some(Request::Connect { account: 2, game: None }));
        a.set_private(true);
        assert!(!a.complete_preview_launch(Outcome::Connected { account: 2, launch_unavailable: false }));
        assert_eq!(a.active, Some(0));
    }

    #[test]
    fn signout_waits_for_matching_ack_and_never_acts_twice() {
        let mut a = State { panel: Panel::SignOut(0), ..State::default() };
        assert!(a.begin_sign_out(0));
        assert!(!a.begin_sign_out(0));
        assert!(!a.complete_preview_sign_out(2));
        assert_eq!(a.active, Some(0));
        assert!(a.complete_preview_sign_out(0));
        assert_eq!(a.active, None);
    }

    #[test]
    fn new_account_appears_only_after_added_ack_and_respects_streamer_filter() {
        let mut a = State::default();
        assert_eq!(a.visible(1), [0,1,2]);
        let added = EnrollmentOutcome::Added { source:EnrollmentSource::Browser, can_connect_qr:true };
        assert!(!a.complete_preview_enrollment(added));
        a.panel = Panel::Add;
        assert!(a.complete_preview_enrollment(EnrollmentOutcome::ChooseSource));
        assert_eq!(a.visible(1), [0,1,2]);
        assert!(!a.complete_preview_enrollment(EnrollmentOutcome::Added { source:EnrollmentSource::LocalClient, can_connect_qr:true }));
        assert!(a.complete_preview_enrollment(added));
        assert_eq!(a.panel, Panel::EnrolledDetails);
        assert_eq!(a.active, Some(0));
        assert_eq!(a.visible(1), [0,1,2,ENROLLED_INDEX]);
        assert!(!a.complete_preview_enrollment(added));
        a.filter.replace_text("signedin#demo");
        assert_eq!(a.visible(1), [ENROLLED_INDEX]);
        a.set_private(true);
        assert!(!a.complete_preview_new_qr());
        a.filter.replace_text("signedin");
        assert!(a.visible(1).is_empty());
        a.filter.replace_text("joueur 4");
        assert_eq!(a.visible(1), [ENROLLED_INDEX]);
    }

    #[test]
    fn local_added_record_never_supports_qr_or_changes_active() {
        let mut a = State { panel:Panel::Add, ..State::default() };
        assert!(a.complete_preview_enrollment(EnrollmentOutcome::Added { source:EnrollmentSource::LocalClient, can_connect_qr:false }));
        assert!(!a.complete_preview_new_qr());
        assert_eq!(a.active, Some(0));
        assert!(!State::can_connect(ENROLLED_INDEX));
        a.set_preview_active(Some(ENROLLED_INDEX));
        assert_eq!(a.active, Some(0));
    }

    #[test]
    fn cancelling_or_locking_rejects_late_display_ack() {
        let mut a = State { panel:Panel::Add, ..State::default() };
        a.finish_preview_enrollment_cancel();
        let reply = EnrollmentOutcome::Added { source:EnrollmentSource::Browser, can_connect_qr:true };
        assert!(!a.complete_preview_enrollment(reply));
        a.panel = Panel::Add;
        a.reset_editors();
        assert!(!a.complete_preview_enrollment(reply));
        assert_eq!(a.visible(1), [0,1,2]);
    }

    #[test]
    fn enrollment_cannot_open_over_an_existing_attempt_or_in_streamer_mode() {
        let mut a = State::default();
        assert!(a.can_open_enrollment(EnrollmentPhase::Idle));
        assert!(!a.can_open_enrollment(EnrollmentPhase::Choosing));
        a.set_private(true);
        assert!(!a.can_open_enrollment(EnrollmentPhase::Idle));
    }

    #[test]
    fn saving_local_session_preserves_origin_and_waits_for_a_separate_qr_ack() {
        let mut a = State { panel:Panel::Add, ..State::default() };
        assert!(a.complete_preview_enrollment(EnrollmentOutcome::Added {
            source: EnrollmentSource::LocalClient,
            can_connect_qr: false,
        }));
        assert!(!a.enrolled_reusable());
        assert!(!a.complete_preview_new_qr());

        a.panel = Panel::Browse;
        assert!(!a.complete_preview_saved_session());
        a.panel = Panel::EnrolledDetails;
        a.private = true;
        assert!(!a.complete_preview_saved_session());
        a.private = false;
        assert!(a.complete_preview_saved_session());
        assert!(a.enrolled_reusable());
        assert_eq!(a.enrolled, Some(EnrollmentSource::LocalClient));
        assert_eq!(a.active_fixture(), Some(0));
        assert!(!a.complete_preview_saved_session());

        assert!(a.complete_preview_new_qr());
        assert_eq!(a.active_fixture(), Some(ENROLLED_INDEX));
        assert_eq!(a.enrolled, Some(EnrollmentSource::LocalClient));
    }
}
