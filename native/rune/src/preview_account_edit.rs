//! Owned demo account metadata only. Wire shape comes from EditAccountDialog
//! and PeaksBridge's set_account_icon / remove_account commands. There is no
//! database, vault, game launch, sign-out, icon-network lookup, or clipboard.
//! A Shell must discard all editors/tickets on a privacy or vault epoch change.

use crate::preview_account_enrollment::NEW_ACCOUNT_ID;
use crate::preview_account_launch::{Game, Mode, parse_account, wire_account};
use peaks_rune::bridge_commands::BridgeCommand;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};

pub(crate) const EQUIPPED: &str = "@equipped";
const MAX_DRAFT_BYTES: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AccountKey(usize);

impl AccountKey {
    pub fn from_index(index: usize) -> Option<Self> {
        (index == 3 || wire_account(index).is_some()).then_some(Self(index))
    }

    pub fn from_wire(wire: &str) -> Option<Self> {
        if wire == NEW_ACCOUNT_ID {
            Some(Self(3))
        } else {
            parse_account(wire).map(Self)
        }
    }

    pub const fn index(self) -> usize {
        self.0
    }

    pub fn wire(self) -> &'static str {
        if self.0 == 3 {
            NEW_ACCOUNT_ID
        } else {
            wire_account(self.0).expect("known fixture key")
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Favorite {
    #[default]
    Global,
    Game(Game),
    Ask,
}

impl Favorite {
    pub const ALL: [Self; 5] = [
        Self::Global,
        Self::Game(Game::Valorant),
        Self::Game(Game::League),
        Self::Game(Game::Tft),
        Self::Ask,
    ];

    pub fn parse(value: &Value) -> Result<Self, Error> {
        match value {
            Value::Null => Ok(Self::Global),
            Value::String(value) if value == "ask" => Ok(Self::Ask),
            Value::String(value) => Game::from_wire(value)
                .map(Self::Game)
                .ok_or(Error::Favorite),
            _ => Err(Error::Favorite),
        }
    }

    pub fn to_wire(self) -> Value {
        match self {
            Self::Global => Value::Null,
            Self::Ask => json!("ask"),
            Self::Game(game) => json!(game.as_wire()),
        }
    }

    pub const fn effective_game(self, global: Game) -> Option<Game> {
        match self {
            Self::Global => Some(global),
            Self::Game(game) => Some(game),
            Self::Ask => None,
        }
    }

    pub fn launch_mode(self, global: Option<Mode>, legacy_auto: bool) -> Mode {
        Mode::from_settings(self == Self::Ask, global, legacy_auto)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Portrait {
    game: Game,
    character_id: String,
}

impl Portrait {
    pub fn new(game: Game, character_id: &str) -> Result<Self, Error> {
        let bytes = character_id.as_bytes();
        let valid = match game {
            Game::Tft => false,
            Game::Valorant => {
                character_id == EQUIPPED
                    || (bytes.len() == 36
                        && bytes.iter().enumerate().all(|(i, b)| {
                            if matches!(i, 8 | 13 | 18 | 23) {
                                *b == b'-'
                            } else {
                                b.is_ascii_hexdigit()
                            }
                        }))
            }
            Game::League => {
                character_id == EQUIPPED
                    || ((1..=64).contains(&bytes.len())
                        && bytes[0].is_ascii_alphabetic()
                        && bytes[1..].iter().all(u8::is_ascii_alphanumeric))
            }
        };
        if !valid {
            return Err(Error::Portrait);
        }
        let character_id = if game == Game::Valorant {
            character_id.to_ascii_lowercase()
        } else {
            character_id.to_owned()
        };
        Ok(Self { game, character_id })
    }

    pub fn equipped(game: Game) -> Result<Self, Error> {
        Self::new(game, EQUIPPED)
    }
    pub const fn game(&self) -> Game {
        self.game
    }
    pub fn character_id(&self) -> &str {
        &self.character_id
    }
    pub fn is_equipped(&self) -> bool {
        self.character_id == EQUIPPED
    }

    pub fn parse(value: &Value) -> Result<Option<Self>, Error> {
        if value.is_null() {
            return Ok(None);
        }
        let object = value.as_object().ok_or(Error::Portrait)?;
        if object.len() != 2 {
            return Err(Error::Portrait);
        }
        let game = object
            .get("game")
            .and_then(Value::as_str)
            .and_then(Game::from_wire)
            .ok_or(Error::Portrait)?;
        let character_id = object
            .get("characterId")
            .and_then(Value::as_str)
            .ok_or(Error::Portrait)?;
        Self::new(game, character_id).map(Some)
    }

    fn to_wire(&self) -> Value {
        json!({"game": self.game.as_wire(), "characterId": self.character_id})
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NicknameIssue {
    UnsupportedCharacter,
    TooLong,
}

/// Inject the existing account_view::normalize_nickname rule. This module
/// deliberately does not maintain a second Unicode category table or trimmer.
pub(crate) type NicknameValidator = for<'a> fn(&'a str) -> Result<&'a str, NicknameIssue>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    Locked,
    Private,
    Missing,
    NotOwned,
    BadSnapshot,
    Nickname(NicknameIssue),
    Favorite,
    Portrait,
    Busy,
    Closed,
    NeedsConfirmation,
    WrongStep,
    Stale,
    BadAck,
    InvalidRequest,
}

#[derive(Clone, Default, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub(crate) struct Preferences {
    nickname: String,
    pub portrait: Option<Portrait>,
    pub favorite: Favorite,
}

impl Preferences {
    pub fn nickname(&self) -> &str {
        &self.nickname
    }

    /// The caller can render the confirmed preferences on the same account
    /// card. Never call this on an unfiltered/real PeaksBridge snapshot.
    pub fn project(
        state: &Value,
        account: AccountKey,
        normalize: NicknameValidator,
    ) -> Result<Self, Error> {
        let accounts = checked_accounts(state)?;
        let row = owned_row(accounts, account)?;
        let nickname = match row.get("nickname") {
            None | Some(Value::Null) => "",
            Some(value) => value.as_str().ok_or(Error::BadSnapshot)?,
        };
        let nickname = normalized_owned(nickname, normalize)?;
        let portrait = Portrait::parse(row.get("accountIcon").unwrap_or(&Value::Null))?;
        let favorite = Favorite::parse(row.get("favoriteGame").unwrap_or(&Value::Null))?;
        Ok(Self {
            nickname,
            portrait,
            favorite,
        })
    }

    fn from_canonical(row: &Value) -> Result<Self, Error> {
        let nickname = match row.get("nickname") {
            None => String::new(),
            Some(Value::String(value)) if !value.is_empty() && value.len() <= 256 => value.clone(),
            _ => return Err(Error::BadAck),
        };
        let portrait = match row.get("accountIcon") {
            None => None,
            Some(value) => {
                let icon = Portrait::parse(value).ok().flatten().ok_or(Error::BadAck)?;
                if icon.to_wire() != *value {
                    return Err(Error::BadAck);
                }
                Some(icon)
            }
        };
        let favorite = match row.get("favoriteGame") {
            None => Favorite::Global,
            Some(value) => {
                let favorite = Favorite::parse(value).map_err(|_| Error::BadAck)?;
                if favorite == Favorite::Global {
                    return Err(Error::BadAck);
                }
                favorite
            }
        };
        Ok(Self {
            nickname,
            portrait,
            favorite,
        })
    }
}

fn normalized_owned(value: &str, normalize: NicknameValidator) -> Result<String, Error> {
    if value.len() > MAX_DRAFT_BYTES {
        return Err(Error::Nickname(NicknameIssue::TooLong));
    }
    normalize(value).map(str::to_owned).map_err(Error::Nickname)
}

fn checked_accounts(state: &Value) -> Result<&Vec<Value>, Error> {
    match state.get("locked").and_then(Value::as_bool) {
        Some(true) => return Err(Error::Locked),
        Some(false) => {}
        None => return Err(Error::BadSnapshot),
    }
    if state
        .pointer("/settings/streamerMode")
        .is_some_and(|v| v.as_bool() != Some(false))
    {
        return Err(Error::Private);
    }
    let rows = state
        .get("accounts")
        .and_then(Value::as_array)
        .ok_or(Error::BadSnapshot)?;
    if rows.len() > 4 {
        return Err(Error::BadSnapshot);
    }
    let mut seen = [false; 4];
    for row in rows {
        let key = row["id"]
            .as_str()
            .and_then(AccountKey::from_wire)
            .ok_or(Error::BadSnapshot)?;
        if std::mem::replace(&mut seen[key.index()], true) {
            return Err(Error::BadSnapshot);
        }
    }
    Ok(rows)
}

fn owned_row(rows: &[Value], account: AccountKey) -> Result<&Value, Error> {
    let row = rows
        .iter()
        .find(|row| row["id"] == account.wire())
        .ok_or(Error::Missing)?;
    if row["owned"] != true {
        return Err(Error::NotOwned);
    }
    Ok(row)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Edit,
    ConfirmDelete,
    Closed,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
enum Operation {
    Save(Preferences),
    Remove,
}

#[derive(Clone)]
#[cfg_attr(test, derive(Debug))]
pub(crate) struct Ticket {
    serial: u64,
    account: AccountKey,
    operation: Operation,
}

fn next_serial() -> Result<u64, Error> {
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    let mut current = SERIAL.load(Ordering::Relaxed);
    loop {
        let next = current.checked_add(1).ok_or(Error::Busy)?;
        match SERIAL.compare_exchange_weak(current, next, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return Ok(next),
            Err(actual) => current = actual,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Debug))]
pub(crate) enum Confirmed {
    Saved(AccountKey, Preferences),
    Removed(AccountKey),
}

enum Patch<'a> {
    Save {
        nickname: Option<&'a str>,
        portrait: Option<&'a Portrait>,
        favorite: Option<Favorite>,
    },
    Remove,
}

fn apply_patch(state: &mut Value, account: AccountKey, change: Patch<'_>) -> Result<(), Error> {
    let rows = checked_accounts(state)?;
    owned_row(rows, account)?;
    let key = account.wire();
    let index = rows
        .iter()
        .position(|row| row["id"] == key)
        .ok_or(Error::Missing)?;
    let rows = state["accounts"].as_array_mut().ok_or(Error::BadSnapshot)?;
    match change {
        Patch::Save {
            nickname,
            portrait,
            favorite,
        } => {
            let row = rows[index].as_object_mut().ok_or(Error::BadSnapshot)?;
            match portrait {
                Some(portrait) => {
                    row.insert("accountIcon".into(), portrait.to_wire());
                }
                None => {
                    row.remove("accountIcon");
                }
            }
            match nickname {
                Some("") => {
                    row.remove("nickname");
                }
                Some(value) => {
                    row.insert("nickname".into(), json!(value));
                }
                None => {}
            }
            match favorite {
                Some(Favorite::Global) => {
                    row.remove("favoriteGame");
                }
                Some(value) => {
                    row.insert("favoriteGame".into(), value.to_wire());
                }
                None => {}
            }
        }
        Patch::Remove => {
            rows.remove(index);
            if state["activeAccountId"] == key {
                state["activeAccountId"] = Value::Null;
            }
            if state["openedAccountId"] == key {
                state
                    .as_object_mut()
                    .ok_or(Error::BadSnapshot)?
                    .remove("openedAccountId");
            }
        }
    }
    Ok(())
}

/// Endpoint for the preview's trusted in-memory NDJSON peer only. The UI
/// owned the confirmation; the wire deliberately carries no extra flag.
/// The caller checks its vault epoch before applying these operations.
pub(crate) fn apply_wire(
    command: &str,
    payload: &Value,
    state: &mut Value,
    locked: bool,
    normalize: NicknameValidator,
) -> Result<(), Error> {
    if locked {
        return Err(Error::Locked);
    }
    let rows = checked_accounts(state)?;
    let object = payload.as_object().ok_or(Error::InvalidRequest)?;
    let account = object
        .get("accountId")
        .and_then(Value::as_str)
        .and_then(|id| AccountKey::from_wire(id.trim()))
        .ok_or(Error::Missing)?;
    owned_row(rows, account)?;
    match BridgeCommand::from_wire(command) {
        Some(BridgeCommand::SetAccountIcon) => {
            if object.len() > 4
                || object.keys().any(|key| {
                    !matches!(
                        key.as_str(),
                        "accountId" | "icon" | "nickname" | "favoriteGame"
                    )
                })
            {
                return Err(Error::InvalidRequest);
            }
            let nickname = object
                .get("nickname")
                .map(|value| {
                    let raw = value
                        .as_str()
                        .ok_or(Error::Nickname(NicknameIssue::TooLong))?;
                    normalized_owned(raw, normalize)
                })
                .transpose()?;
            let favorite = object
                .get("favoriteGame")
                .map(Favorite::parse)
                .transpose()?;
            let portrait = Portrait::parse(object.get("icon").ok_or(Error::Portrait)?)?;
            apply_patch(
                state,
                account,
                Patch::Save {
                    nickname: nickname.as_deref(),
                    portrait: portrait.as_ref(),
                    favorite,
                },
            )
        }
        Some(BridgeCommand::RemoveAccount) if object.len() == 1 => {
            apply_patch(state, account, Patch::Remove)
        }
        _ => Err(Error::InvalidRequest),
    }
}

impl Ticket {
    pub const fn account(&self) -> AccountKey {
        self.account
    }
    pub const fn is_delete(&self) -> bool {
        matches!(self.operation, Operation::Remove)
    }

    /// A synthetic worker may report the same wire contract. Never dispatch
    /// this request to an installed service during the Rune preview.
    pub fn request(&self) -> (BridgeCommand, Value) {
        let account_id = self.account.wire();
        match &self.operation {
            Operation::Save(prefs) => (
                BridgeCommand::SetAccountIcon,
                json!({
                    "accountId": account_id,
                    "icon": prefs.portrait.as_ref().map(Portrait::to_wire),
                    "nickname": prefs.nickname,
                    "favoriteGame": prefs.favorite.to_wire(),
                }),
            ),
            Operation::Remove => (
                BridgeCommand::RemoveAccount,
                json!({"accountId": account_id}),
            ),
        }
    }

    /// Apply only to the same process-local demo AppState. All preconditions
    /// are checked before mutation. The issuer must check its vault epoch.
    pub fn apply_fixture(&self, state: &mut Value) -> Result<(), Error> {
        let change = match &self.operation {
            Operation::Save(prefs) => Patch::Save {
                nickname: Some(&prefs.nickname),
                portrait: prefs.portrait.as_ref(),
                favorite: Some(prefs.favorite),
            },
            Operation::Remove => Patch::Remove,
        };
        apply_patch(state, self.account, change)
    }

    /// Distinct strongly scoped replies: a save must confirm the exact current
    /// account prefs; a removal must not leave the target or any active/opened
    /// selection pointing to it. Never rehydrate stale rows from another app.
    pub fn project(&self, state: &Value) -> Result<Confirmed, Error> {
        let rows = checked_accounts(state)?;
        match &self.operation {
            Operation::Save(expected) => {
                let row = owned_row(rows, self.account).map_err(|_| Error::BadAck)?;
                let saved = Preferences::from_canonical(row)?;
                if &saved != expected {
                    return Err(Error::BadAck);
                }
                Ok(Confirmed::Saved(self.account, saved))
            }
            Operation::Remove
                if rows.iter().any(|row| row["id"] == self.account.wire())
                    || state["activeAccountId"] == self.account.wire()
                    || state["openedAccountId"] == self.account.wire() =>
            {
                Err(Error::BadAck)
            }
            Operation::Remove => Ok(Confirmed::Removed(self.account)),
        }
    }
}

pub(crate) struct Editor {
    account: AccountKey,
    draft: Preferences,
    step: Step,
    flight: Option<u64>,
    error: Option<Error>,
}

impl Editor {
    pub fn open(
        state: &Value,
        account: AccountKey,
        private: bool,
        normalize: NicknameValidator,
    ) -> Result<Self, Error> {
        if private {
            return Err(Error::Private);
        }
        let draft = Preferences::project(state, account, normalize)?;
        Ok(Self {
            account,
            draft,
            step: Step::Edit,
            flight: None,
            error: None,
        })
    }

    pub const fn account(&self) -> AccountKey {
        self.account
    }
    pub const fn step(&self) -> Step {
        self.step
    }
    pub const fn is_pending(&self) -> bool {
        self.flight.is_some()
    }
    pub const fn error(&self) -> Option<Error> {
        self.error
    }
    pub fn draft(&self) -> Option<&Preferences> {
        (self.step != Step::Closed).then_some(&self.draft)
    }

    fn require_idle(&self) -> Result<(), Error> {
        if self.is_pending() {
            return Err(Error::Busy);
        }
        if self.step == Step::Closed {
            return Err(Error::Closed);
        }
        Ok(())
    }

    fn require_edit(&self) -> Result<(), Error> {
        self.require_idle()?;
        if self.step != Step::Edit {
            return Err(Error::WrongStep);
        }
        Ok(())
    }

    pub fn set_nickname(&mut self, value: &str) -> Result<(), Error> {
        self.require_edit()?;
        if value.len() > MAX_DRAFT_BYTES {
            let error = Error::Nickname(NicknameIssue::TooLong);
            self.error = Some(error);
            return Err(error);
        }
        self.draft.nickname.clear();
        self.draft.nickname.push_str(value);
        self.error = None;
        Ok(())
    }

    pub fn set_portrait(&mut self, portrait: Option<Portrait>) -> Result<(), Error> {
        self.require_edit()?;
        self.draft.portrait = portrait;
        Ok(())
    }

    pub fn set_favorite(&mut self, favorite: Favorite) -> Result<(), Error> {
        self.require_edit()?;
        self.draft.favorite = favorite;
        Ok(())
    }

    pub fn confirm_delete(&mut self) -> Result<(), Error> {
        self.require_edit()?;
        self.step = Step::ConfirmDelete;
        self.error = None;
        Ok(())
    }

    pub fn cancel_delete(&mut self) -> Result<(), Error> {
        self.require_idle()?;
        if self.step != Step::ConfirmDelete {
            return Err(Error::WrongStep);
        }
        self.step = Step::Edit;
        self.error = None;
        Ok(())
    }

    fn begin(&mut self, operation: Operation) -> Result<Ticket, Error> {
        let serial = next_serial()?;
        self.flight = Some(serial);
        self.error = None;
        Ok(Ticket {
            serial,
            account: self.account,
            operation,
        })
    }

    pub fn begin_save(&mut self, normalize: NicknameValidator) -> Result<Ticket, Error> {
        self.require_edit()?;
        let nickname = match normalized_owned(&self.draft.nickname, normalize) {
            Ok(nickname) => nickname,
            Err(error) => {
                self.error = Some(error);
                return Err(error);
            }
        };
        self.begin(Operation::Save(Preferences {
            nickname,
            ..self.draft.clone()
        }))
    }

    pub fn begin_delete(&mut self) -> Result<Ticket, Error> {
        self.require_idle()?;
        if self.step != Step::ConfirmDelete {
            return Err(Error::NeedsConfirmation);
        }
        self.begin(Operation::Remove)
    }

    pub fn complete(
        &mut self,
        ticket: &Ticket,
        outcome: Result<&Value, Error>,
    ) -> Result<Confirmed, Error> {
        if self.flight != Some(ticket.serial) || self.account != ticket.account {
            return Err(Error::Stale);
        }
        self.flight = None;
        match outcome.and_then(|state| ticket.project(state)) {
            Ok(confirmed) => {
                self.privacy_clear();
                Ok(confirmed)
            }
            Err(error) => {
                self.error = Some(error);
                Err(error)
            }
        }
    }

    pub fn close(&mut self) -> Result<(), Error> {
        self.require_idle()?;
        self.privacy_clear();
        Ok(())
    }

    /// Discard local draft even while busy, and invalidate its outstanding
    /// acknowledgment. This can't undo an already applied fixture edit.
    pub fn privacy_clear(&mut self) {
        self.draft = Preferences::default();
        self.step = Step::Closed;
        self.flight = None;
        self.error = None;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Label {
    Edit,
    Delete,
    DeleteQuestion,
    DeleteBody,
    ChooseIcon,
    LatestCharacter,
    EquippedIcon,
    UseGlobal,
    Ask,
}

impl Label {
    pub fn text(self, language: usize) -> &'static str {
        let labels = match self {
            Self::Edit => ["Edit account", "Modifier le compte", "계정 편집"],
            Self::Delete => ["Delete account", "Supprimer le compte", "계정 삭제"],
            Self::DeleteQuestion => [
                "Delete account?",
                "Supprimer le compte ?",
                "계정을 삭제할까요?",
            ],
            Self::DeleteBody => [
                "This removes the account from Peaks. Your Riot account will not be deleted.",
                "Le compte sera retiré de Peaks. Ton compte Riot ne sera pas supprimé.",
                "Peaks에서만 계정이 제거돼요. Riot 계정은 삭제되지 않아요.",
            ],
            Self::ChooseIcon => ["Choose an icon", "Choisir une icône", "아이콘 선택"],
            Self::LatestCharacter => [
                "Use latest character",
                "Dernier personnage joué",
                "마지막 플레이 캐릭터 사용",
            ],
            Self::EquippedIcon => ["Equipped icon", "Icône équipée", "장착한 아이콘"],
            Self::UseGlobal => [
                "Use global favorite",
                "Utiliser le jeu favori global",
                "전체 선호 게임 사용",
            ],
            Self::Ask => ["Ask every time", "Demander à chaque fois", "매번 묻기"],
        };
        labels.get(language).copied().unwrap_or(labels[0])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Tiny dependency-injection stub, not production normalization: we check
    // forwarding and error preservation. Account view owns Unicode tests.
    fn normalize_fixture_only(value: &str) -> Result<&str, NicknameIssue> {
        if value.contains('!') {
            return Err(NicknameIssue::UnsupportedCharacter);
        }
        if value.trim().chars().take(65).count() > 64 {
            return Err(NicknameIssue::TooLong);
        }
        Ok(value.trim())
    }

    fn fixture() -> Value {
        json!({
            "locked": false, "settings":{"streamerMode":false},
            "accounts": [
                {"id":"account-a","owned":true,"nickname":"Oriel","favoriteGame":"VALORANT","region":"EUW"},
                {"id":"account-b","owned":true,"region":"EUW"},
                {"id":NEW_ACCOUNT_ID,"owned":true,"region":"NA"},
            ],
            "activeAccountId":"account-a", "openedAccountId":"account-a",
        })
    }

    fn editor(state: &Value, index: usize) -> Editor {
        Editor::open(
            state,
            AccountKey::from_index(index).unwrap(),
            false,
            normalize_fixture_only,
        )
        .unwrap()
    }

    #[test]
    fn exact_save_envelope_ack_and_automatic_reset_on_same_record() {
        let mut state = fixture();
        let mut form = editor(&state, 0);
        assert_eq!(form.account().wire(), "account-a");
        assert_eq!(form.draft().unwrap().nickname(), "Oriel");
        form.set_nickname("  Tacticien  ").unwrap();
        form.set_favorite(Favorite::Ask).unwrap();
        form.set_portrait(Some(Portrait::new(Game::League, "MonkeyKing").unwrap()))
            .unwrap();
        let ticket = form.begin_save(normalize_fixture_only).unwrap();
        assert_eq!(ticket.account().index(), 0);
        assert!(!ticket.is_delete());
        assert_eq!(
            ticket.request(),
            (
                BridgeCommand::SetAccountIcon,
                json!({"accountId":"account-a","icon":{"game":"League of Legends","characterId":"MonkeyKing"},"nickname":"Tacticien","favoriteGame":"ask"})
            )
        );
        assert_eq!(form.complete(&ticket, Ok(&state)), Err(Error::BadAck));
        assert_eq!(form.error(), Some(Error::BadAck));
        assert_eq!(form.draft().unwrap().nickname(), "  Tacticien  ");
        let ticket = form.begin_save(normalize_fixture_only).unwrap();
        let untouched = state["accounts"][1].clone();
        ticket.apply_fixture(&mut state).unwrap();
        let Confirmed::Saved(a, p) = form.complete(&ticket, Ok(&state)).unwrap() else {
            panic!("expected save")
        };
        assert_eq!(a.wire(), "account-a");
        assert_eq!(p.nickname(), "Tacticien");
        assert_eq!(p.favorite, Favorite::Ask);
        assert_eq!(state["accounts"][1], untouched);
        assert_eq!(state["activeAccountId"], "account-a");
        assert_eq!(form.step(), Step::Closed);
        assert!(form.draft().is_none());

        let mut again = editor(&state, 0);
        again.set_nickname("  ").unwrap();
        again.set_favorite(Favorite::Global).unwrap();
        again.set_portrait(None).unwrap();
        let reset = again.begin_save(normalize_fixture_only).unwrap();
        assert_eq!(
            reset.request().1,
            json!({"accountId":"account-a","icon":null,"nickname":"","favoriteGame":null})
        );
        reset.apply_fixture(&mut state).unwrap();
        assert!(
            !state["accounts"][0]
                .as_object()
                .unwrap()
                .contains_key("nickname")
        );
        assert!(
            !state["accounts"][0]
                .as_object()
                .unwrap()
                .contains_key("accountIcon")
        );
        assert!(
            !state["accounts"][0]
                .as_object()
                .unwrap()
                .contains_key("favoriteGame")
        );
        assert_eq!(
            again.complete(&reset, Ok(&state)),
            Ok(Confirmed::Saved(a, Preferences::default()))
        );
    }

    #[test]
    fn portraits_and_favorite_follow_renderer_and_python_shapes() {
        let valorant =
            Portrait::new(Game::Valorant, "8E253930-4C05-31DD-1B6C-968525494517").unwrap();
        assert_eq!(
            valorant.character_id(),
            "8e253930-4c05-31dd-1b6c-968525494517"
        );
        assert_eq!(valorant.game(), Game::Valorant);
        assert!(Portrait::equipped(Game::Valorant).unwrap().is_equipped());
        assert!(Portrait::equipped(Game::League).unwrap().is_equipped());
        assert!(Portrait::equipped(Game::Tft).is_err());
        assert!(Portrait::new(Game::League, "Aatrox1").is_ok());
        for malformed in [
            "",
            "-Ahri",
            "Ahri.png",
            "Ahrï",
            "Ahri/Aphelios",
            "@Equipped",
        ] {
            assert_eq!(Portrait::new(Game::League, malformed), Err(Error::Portrait));
        }
        assert!(Portrait::new(Game::Valorant, "8e253930x4c05-31dd-1b6c-968525494517").is_err());
        assert_eq!(
            Portrait::parse(&json!({"game":"VALORANT","characterId":"@equipped","url":"not-used"})),
            Err(Error::Portrait)
        );
        assert_eq!(Portrait::parse(&Value::Null), Ok(None));
        for favorite in Favorite::ALL {
            assert_eq!(Favorite::parse(&favorite.to_wire()), Ok(favorite));
        }
        for bad in [
            json!("global"),
            json!("ask_every_time"),
            json!(42),
            json!("tft"),
        ] {
            assert_eq!(Favorite::parse(&bad), Err(Error::Favorite));
        }
        assert_eq!(Favorite::Global.effective_game(Game::Tft), Some(Game::Tft));
        assert_eq!(
            Favorite::Game(Game::League).effective_game(Game::Tft),
            Some(Game::League)
        );
        assert_eq!(Favorite::Ask.effective_game(Game::Tft), None);
        assert_eq!(Favorite::Ask.launch_mode(Some(Mode::Off), false), Mode::Ask);
        assert_eq!(
            Favorite::Game(Game::Valorant).launch_mode(Some(Mode::Off), true),
            Mode::Off
        );
        assert_eq!(Favorite::Global.launch_mode(None, true), Mode::Favorite);
    }

    #[test]
    fn confirmation_cancel_retry_and_remove_only_target() {
        let mut state = fixture();
        let mut form = editor(&state, 0);
        assert_eq!(form.begin_delete().unwrap_err(), Error::NeedsConfirmation);
        form.set_nickname("draft remains").unwrap();
        form.confirm_delete().unwrap();
        assert_eq!(form.step(), Step::ConfirmDelete);
        assert_eq!(
            form.begin_save(normalize_fixture_only).unwrap_err(),
            Error::WrongStep
        );
        form.cancel_delete().unwrap();
        assert_eq!(form.draft().unwrap().nickname(), "draft remains");
        form.confirm_delete().unwrap();
        let delete = form.begin_delete().unwrap();
        assert!(delete.is_delete() && form.is_pending());
        assert_eq!(form.close(), Err(Error::Busy));
        assert_eq!(form.cancel_delete(), Err(Error::Busy));
        assert_eq!(form.begin_delete().unwrap_err(), Error::Busy);
        assert_eq!(
            delete.request(),
            (
                BridgeCommand::RemoveAccount,
                json!({"accountId":"account-a"})
            )
        );
        assert_eq!(form.complete(&delete, Ok(&state)), Err(Error::BadAck));
        assert_eq!(form.step(), Step::ConfirmDelete);
        let delete = form.begin_delete().unwrap();
        let surviving = state["accounts"].as_array().unwrap()[1..].to_vec();
        delete.apply_fixture(&mut state).unwrap();
        assert_eq!(state["accounts"].as_array().unwrap(), &surviving);
        assert_eq!(state.get("activeAccountId"), Some(&Value::Null));
        assert!(state.get("openedAccountId").is_none());
        assert_eq!(
            form.complete(&delete, Ok(&state)),
            Ok(Confirmed::Removed(delete.account()))
        );
        assert_eq!(delete.apply_fixture(&mut state), Err(Error::Missing));
        assert!(matches!(
            Editor::open(&state, delete.account(), false, normalize_fixture_only),
            Err(Error::Missing)
        ));
    }

    #[test]
    fn gates_private_locked_unowned_duplicate_real_and_enrollment_keys() {
        let mut state = fixture();
        let a = AccountKey::from_index(0).unwrap();
        assert_eq!(AccountKey::from_wire(NEW_ACCOUNT_ID).unwrap().index(), 3);
        assert_eq!(AccountKey::from_index(8), None);
        assert_eq!(AccountKey::from_wire("account-real"), None);
        assert!(matches!(
            Editor::open(&state, a, true, normalize_fixture_only),
            Err(Error::Private)
        ));
        let enrolled = editor(&state, 3);
        assert_eq!(enrolled.account().wire(), NEW_ACCOUNT_ID);
        let save = editor(&state, 0)
            .begin_save(normalize_fixture_only)
            .unwrap();
        for (changes, error) in [
            (json!({"locked": true}), Error::Locked),
            (json!({"settings":{"streamerMode":true}}), Error::Private),
            (
                json!({"accounts":[{"id":"account-a","owned":false}]}),
                Error::NotOwned,
            ),
            (
                json!({"accounts":[{"id":"account-a","owned":true},{"id":"account-a","owned":true}]}),
                Error::BadSnapshot,
            ),
            (
                json!({"accounts":[{"id":"unknown-id","owned":true},{"id":"account-a","owned":true}]}),
                Error::BadSnapshot,
            ),
        ] {
            let mut mutated = state.clone();
            for (key, value) in changes.as_object().unwrap() {
                mutated[key] = value.clone();
            }
            let original = mutated.clone();
            assert_eq!(save.apply_fixture(&mut mutated), Err(error));
            assert_eq!(mutated, original);
        }
        state["activeAccountId"] = json!("account-b");
        let mut form = editor(&state, 3);
        form.confirm_delete().unwrap();
        let remove = form.begin_delete().unwrap();
        remove.apply_fixture(&mut state).unwrap();
        assert_eq!(state["activeAccountId"], "account-b");
        assert_eq!(
            form.complete(&remove, Ok(&state)),
            Ok(Confirmed::Removed(remove.account()))
        );
    }

    #[test]
    fn nickname_uses_injected_validation_and_failed_ack_never_switches_target() {
        let mut state = fixture();
        let mut first = editor(&state, 0);
        first.set_nickname("not accepted!").unwrap();
        assert_eq!(
            first.begin_save(normalize_fixture_only).unwrap_err(),
            Error::Nickname(NicknameIssue::UnsupportedCharacter)
        );
        assert_eq!(first.draft().unwrap().nickname(), "not accepted!");
        first.set_nickname(&"💜".repeat(65)).unwrap();
        assert_eq!(
            first.begin_save(normalize_fixture_only).unwrap_err(),
            Error::Nickname(NicknameIssue::TooLong)
        );
        first.set_nickname("a").unwrap();
        let old = first.begin_save(normalize_fixture_only).unwrap();
        first.privacy_clear();
        assert_eq!(first.complete(&old, Ok(&state)), Err(Error::Stale));
        assert!(first.draft().is_none());
        let mut second = editor(&state, 1);
        let pending = second.begin_save(normalize_fixture_only).unwrap();
        assert_eq!(second.complete(&old, Ok(&state)), Err(Error::Stale));
        assert!(second.is_pending());
        pending.apply_fixture(&mut state).unwrap();
        assert_eq!(
            second.complete(&pending, Ok(&state)),
            Ok(Confirmed::Saved(pending.account(), Preferences::default()))
        );
    }

    #[test]
    fn wire_handler_preserves_omitted_fields_and_rejects_bad_patch_atomically() {
        let mut state = fixture();
        let save = BridgeCommand::SetAccountIcon.as_wire();
        let remove = BridgeCommand::RemoveAccount.as_wire();
        let ticket = editor(&state, 0)
            .begin_save(normalize_fixture_only)
            .unwrap();
        let mut by_ticket = state.clone();
        ticket.apply_fixture(&mut by_ticket).unwrap();
        apply_wire(
            save,
            &ticket.request().1,
            &mut state,
            false,
            normalize_fixture_only,
        )
        .unwrap();
        assert_eq!(by_ticket, state);

        apply_wire(
            save,
            &json!({"accountId":"account-a","icon":{"game":"VALORANT","characterId":"@equipped"}}),
            &mut state,
            false,
            normalize_fixture_only,
        )
        .unwrap();
        assert_eq!(state["accounts"][0]["nickname"], "Oriel");
        assert_eq!(state["accounts"][0]["favoriteGame"], "VALORANT");
        assert_eq!(
            state["accounts"][0]["accountIcon"]["characterId"],
            "@equipped"
        );
        let before = state.clone();
        for (payload, error) in [
            (
                json!({"accountId":"account-a","nickname":"clear?"}),
                Error::Portrait,
            ),
            (
                json!({"accountId":"account-a","icon":null,"nickname":null}),
                Error::Nickname(NicknameIssue::TooLong),
            ),
            (
                json!({"accountId":"account-a","icon":null,"favoriteGame":"global"}),
                Error::Favorite,
            ),
            (
                json!({"accountId":"account-a","icon":null,"extra":false}),
                Error::InvalidRequest,
            ),
        ] {
            assert_eq!(
                apply_wire(save, &payload, &mut state, false, normalize_fixture_only),
                Err(error)
            );
            assert_eq!(state, before);
        }
        assert_eq!(
            apply_wire(
                remove,
                &json!({"accountId":"account-a"}),
                &mut state,
                true,
                normalize_fixture_only
            ),
            Err(Error::Locked)
        );
        assert_eq!(
            apply_wire(
                remove,
                &json!({"accountId":"account-a","confirmation":true}),
                &mut state,
                false,
                normalize_fixture_only
            ),
            Err(Error::InvalidRequest)
        );
        assert_eq!(state, before);
        apply_wire(
            remove,
            &json!({"accountId":"account-a"}),
            &mut state,
            false,
            normalize_fixture_only,
        )
        .unwrap();
        assert!(state["activeAccountId"].is_null());
        assert_eq!(state["accounts"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn exact_localized_picker_and_confirmation_labels() {
        for label in [
            Label::Edit,
            Label::Delete,
            Label::DeleteQuestion,
            Label::DeleteBody,
            Label::ChooseIcon,
            Label::LatestCharacter,
            Label::EquippedIcon,
            Label::UseGlobal,
            Label::Ask,
        ] {
            for language in 0..3 {
                assert!(!label.text(language).is_empty());
            }
        }
        assert_eq!(Label::ChooseIcon.text(1), "Choisir une icône");
        assert_eq!(Label::DeleteQuestion.text(2), "계정을 삭제할까요?");
        assert!(Label::DeleteBody.text(1).contains("ne sera pas supprimé"));
    }
}
