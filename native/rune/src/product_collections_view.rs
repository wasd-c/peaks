//! Library UI. The selected collection filters both layouts, never the source roster.
//! The same draft is used in Edit Profile and in the card's membership menu.
use super::{Locale, Page, ROOT, ReadSurface};
use crate::{
    native_account_grid::{artwork, find_account},
    native_lucide::{Glyph as G, icon},
    native_ui::{WORKSPACE_BODY, body, selected_action_chrome, subdued},
    product_bridge::{
        MatchGame,
        dev::{
            Action,
            collections::{Catalog, ICONS, Item, MAX_ITEMS, Target, valid_name},
        },
    },
    theme as t,
};
use rune::{Color, El, ScrollSpec, TextEdit, Tx, col, el, row, text, tok::TextStyle};
use serde_json::Value;
use std::{collections::BTreeSet, sync::Arc};

const INPUT: &str = "collection-name";
const RAIL_LIST: &str = "collection-rail-list";

fn collection_label(l: Locale) -> &'static str {
    l.text(["Collections", "Collections", "컬렉션"])
}
fn all_label(l: Locale) -> &'static str {
    l.text(["All accounts", "Tous les comptes", "모든 계정"])
}
fn new_label(l: Locale) -> &'static str {
    l.text(["New collection", "Nouvelle collection", "새 컬렉션"])
}
fn edit_label(l: Locale) -> &'static str {
    l.text(["Edit collection", "Modifier la collection", "컬렉션 편집"])
}
fn remove_label(l: Locale) -> &'static str {
    l.text([
        "Delete collection",
        "Supprimer la collection",
        "컬렉션 삭제",
    ])
}
fn cancel(l: Locale) -> &'static str {
    l.text(["Cancel", "Annuler", "취소"])
}
fn save_label(l: Locale) -> &'static str {
    l.text(["Save", "Enregistrer", "저장"])
}
fn save_error(l: Locale) -> &'static str {
    l.text([
        "Couldn’t save. Check the name and try again.",
        "Enregistrement impossible. Vérifie le nom et réessaie.",
        "저장하지 못했습니다. 이름을 확인하고 다시 시도하세요.",
    ])
}
fn wait_label(l: Locale) -> &'static str {
    l.text([
        "Please wait for the account refresh.",
        "Attends la fin de l’actualisation.",
        "계정 새로 고침이 끝날 때까지 기다리세요.",
    ])
}
fn catalog(s: &ReadSurface) -> Option<&Arc<Catalog>> {
    if !s.reader.is_dev_read_only() || s.reader.aliases() || !s.reader.can_lock() {
        return None;
    }
    s.reader.desktop()?.collections.as_ref()
}

fn visible(s: &ReadSurface) -> bool {
    s.reader.page() == Page::Accounts && catalog(s).is_some()
}

pub(super) fn has_library(s: &ReadSurface) -> bool {
    visible(s)
}

pub(super) fn selected_title(s: &ReadSurface) -> Option<&str> {
    if !visible(s) {
        return None;
    }
    let id = s.collections.selected.as_ref()?;
    catalog(s)?
        .items
        .iter()
        .find(|c| &c.id == id)
        .map(|c| c.name.as_str())
}

// Card controls are rendered inside with_account_cards already. Chrome and
// dialogs live outside that callback and must independently validate the receipt.
fn library(s: &ReadSurface) -> Option<&Catalog> {
    if !visible(s) {
        return None;
    }
    s.reader.with_account_cards(|_, _, _| ())?;
    catalog(s).map(Arc::as_ref)
}

#[derive(Default)]
pub(super) struct State {
    selected: Option<String>,
    session: Option<Session>,
}

impl State {
    pub fn dismiss(&mut self) {
        self.session = None;
    }

    fn inline(&self) -> Option<&Session> {
        self.session.as_ref().filter(|p| p.kind == Kind::Inline)
    }

    pub(super) fn cancel_inline(&mut self) {
        if self.inline().is_some_and(|p| !p.saving) {
            self.dismiss();
        }
    }
}

struct Session {
    draft: Draft,
    kind: Kind,
    saving: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Inline,
    Membership,
    Manage,
    Filters,
    Drop,
}

struct Edit {
    at: Option<usize>,
    name: TextEdit,
    icon: &'static str,
    deleting: bool,
}

#[derive(Default)]
pub(super) struct Draft {
    base: Option<Arc<Catalog>>,
    index: Option<usize>,
    items: Vec<Item>,
    selected: BTreeSet<String>,
    edit: Option<Edit>,
    error: Option<&'static str>,
}

impl Draft {
    pub(super) fn new(s: &ReadSurface, index: Option<usize>) -> Self {
        let base = catalog(s).cloned();
        let items = base.as_ref().map(|c| c.items.clone()).unwrap_or_default();
        let selected = base
            .as_ref()
            .and_then(|c| c.memberships.get(index?))
            .cloned()
            .unwrap_or_default();
        Self {
            base,
            index,
            items,
            selected,
            ..Self::default()
        }
    }

    fn current(&self, s: &ReadSurface) -> bool {
        match (&self.base, catalog(s)) {
            (None, None) => !s.reader.aliases() && s.reader.can_lock(),
            (Some(base), Some(latest)) => {
                base.items == latest.items
                    && self.index.is_none_or(|i| {
                        base.target(i).is_some()
                            && base.target(i) == latest.target(i)
                            && base.memberships.get(i) == latest.memberships.get(i)
                    })
            }
            _ => false,
        }
    }

    pub(super) fn changes(&self) -> Option<Value> {
        self.base
            .as_ref()?
            .changes(&self.items, self.index, &self.selected)
    }

    fn toggle(&mut self, i: usize) {
        if let Some(item) = self.items.get(i)
            && !self.selected.remove(&item.id)
        {
            self.selected.insert(item.id.clone());
        }
    }

    fn begin(&mut self, at: Option<usize>) {
        self.error = None;
        let item = at.and_then(|i| self.items.get(i));
        self.edit = Some(Edit {
            at,
            name: TextEdit::new(item.map_or("", |c| c.name.as_str())),
            icon: item.map_or("folder", |c| c.icon),
            deleting: false,
        });
    }

    fn finish(&mut self, l: Locale, keep_edit: bool) -> bool {
        let Some(edit) = self.edit.as_ref() else {
            return true;
        };
        let name = edit.name.text.trim();
        if edit.deleting {
            return false;
        }
        if !valid_name(name) {
            self.error = Some(l.text([
                "Enter a name of 1–64 characters.",
                "Saisis un nom de 1 à 64 caractères.",
                "이름을 1~64자로 입력하세요.",
            ]));
            return false;
        }
        if self
            .items
            .iter()
            .enumerate()
            .any(|(i, c)| Some(i) != edit.at && c.name.to_lowercase() == name.to_lowercase())
        {
            self.error = Some(l.text([
                "That name is already in use.",
                "Ce nom est déjà utilisé.",
                "이미 사용 중인 이름입니다.",
            ]));
            return false;
        }
        if let Some(i) = edit.at {
            let item = &mut self.items[i];
            item.name = name.to_owned();
            item.icon = edit.icon;
        } else {
            if self.items.len() >= MAX_ITEMS {
                return false;
            }
            let item = Item::folder(name.to_owned());
            if self.index.is_some() {
                self.selected.insert(item.id.clone());
            }
            self.items.push(item);
        }
        self.error = None;
        if !keep_edit {
            self.edit = None;
        }
        true
    }

    fn back(&mut self) -> bool {
        self.error = None;
        if let Some(edit) = self.edit.as_mut()
            && edit.deleting
        {
            edit.deleting = false;
            return true;
        }
        self.edit.take().is_some()
    }
}

pub(super) fn profile_current(s: &ReadSurface) -> bool {
    s.dev.collection_draft.current(s)
}
pub(super) fn profile_expanded(s: &ReadSurface) -> bool {
    s.dev.collection_draft.edit.is_some()
}
pub(super) fn profile_escape(s: &mut ReadSurface) -> bool {
    s.dev.collection_draft.back()
}
pub(super) fn profile_summary(s: &ReadSurface) -> String {
    let d = &s.dev.collection_draft;
    summary(&d.items, &d.selected)
}
pub(super) fn can_save(s: &mut ReadSurface) -> bool {
    if !profile_current(s) {
        return false;
    }
    let d = &mut s.dev.collection_draft;
    if d.edit
        .as_ref()
        .is_some_and(|e| e.at.is_none() && e.name.text.trim().is_empty())
    {
        d.back();
    }
    d.finish(s.locale, false)
}

fn summary(items: &[Item], selected: &BTreeSet<String>) -> String {
    items
        .iter()
        .filter(|i| selected.contains(&i.id))
        .map(|i| i.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

pub(super) fn membership_label(s: &ReadSurface, index: usize) -> Option<String> {
    let c = catalog(s)?;
    let names = summary(&c.items, c.memberships.get(index)?);
    (!names.is_empty()).then_some(names)
}

pub(super) fn matches(s: &ReadSurface, index: usize) -> bool {
    let Some(id) = &s.collections.selected else {
        return true;
    };
    catalog(s).is_none_or(|c| c.memberships.get(index).is_some_and(|m| m.contains(id)))
}

fn select(s: &mut ReadSurface, id: Option<String>) {
    s.collections.selected = id;
    s.collections.dismiss();
    s.dev.clear_grid_hover();
    s.account_carousel = None;
}

pub(super) fn modal_open(s: &ReadSurface) -> bool {
    s.collections
        .session
        .as_ref()
        .is_some_and(|p| p.kind != Kind::Inline)
}

pub(super) fn complete(s: &mut ReadSurface, tx: &mut Tx) {
    let Some(c) = catalog(s) else {
        s.collections = State::default();
        if s.reader.aliases() {
            s.dev.dismiss();
        }
        return;
    };
    let item_count = c.items.len();
    if s.collections
        .selected
        .as_ref()
        .is_some_and(|id| !c.items.iter().any(|it| &it.id == id))
    {
        s.collections.selected = None;
    }
    let Some(popup) = s.collections.session.as_ref() else {
        return;
    };
    if popup.kind == Kind::Inline && popup.saving && visible(s) && !s.reader.dev_busy() {
        if s.reader.dev_status() == crate::product_bridge::dev::SAVED {
            // Saved collections are appended in creation order.
            tx.scroll_to_instant(RAIL_LIST, 0., 38. * item_count as f32);
        } else if popup.draft.current(s) {
            tx.focus_when_shown_in(ROOT, INPUT, true);
        }
    }
    if !visible(s)
        || (popup.saving && s.reader.dev_status() == crate::product_bridge::dev::SAVED)
        || !popup.draft.current(s)
    {
        s.collections.dismiss();
    } else if popup.saving && !s.reader.dev_busy() {
        let popup = s.collections.session.as_mut().unwrap();
        popup.saving = false;
        popup.draft.error = Some(save_error(s.locale));
    }
}

struct Drag {
    index: usize,
    target: Target,
}
fn drag_payload(s: &ReadSurface, index: usize) -> Option<Drag> {
    if !visible(s) || modal_open(s) || s.reader.dev_busy() {
        return None;
    }
    Some(Drag {
        index,
        target: catalog(s)?.target(index)?,
    })
}

// Rune starts a drag at the element that owns the press. Interactive children
// must opt in separately from the space around them.
pub(super) fn drag_source(s: &ReadSurface, index: usize, source: El) -> El {
    if drag_payload(s, index).is_none() {
        return source;
    }
    source
        .cursor(rune::Cursor::Grab)
        .on_drag_payload(move |s: &ReadSurface| drag_payload(s, index).map(rune::DragPayload::new))
        .drag_preview_label(s.locale.text([
            "Add to collection",
            "Ajouter à une collection",
            "컬렉션에 추가",
        ]))
}

fn can_drop(s: &ReadSurface, drag: &Drag, id: &str) -> bool {
    visible(s)
        && !modal_open(s)
        && !s.reader.dev_busy()
        && catalog(s).is_some_and(|c| {
            c.target(drag.index).as_ref() == Some(&drag.target)
                && c.items.iter().any(|item| item.id == id)
        })
}

fn drop_account(s: &mut ReadSurface, drag: &Drag, id: &str, tx: &mut Tx) {
    if !can_drop(s, drag, id) {
        return;
    }
    let mut draft = Draft::new(s, Some(drag.index));
    if !draft.selected.insert(id.to_owned()) {
        tx.announce(
            s.locale.text([
                "Already in collection",
                "Déjà dans la collection",
                "이미 컬렉션에 있습니다",
            ]),
            rune::LiveRegion::Polite,
        );
        return;
    }
    // A failed drop opens the ordinary checklist with the edit still pending.
    s.collections.session = Some(Session {
        draft,
        kind: Kind::Drop,
        saving: false,
    });
    submit(s);
}

fn submit(s: &mut ReadSurface) {
    let Some(p) = s.collections.session.as_ref() else {
        return;
    };
    if p.saving {
        return;
    }
    if !p.draft.current(s) {
        s.collections.dismiss();
        return;
    }
    let p = s.collections.session.as_mut().unwrap();
    let Some(changes) = p.draft.changes() else {
        s.collections.dismiss();
        return;
    };
    // Keep the submitted name and icon in the editor but start any retry
    // from the original catalog. Never append a second copy after a failure.
    if matches!(p.kind, Kind::Manage | Kind::Inline)
        && let Some(base) = &p.draft.base
    {
        p.draft.items.clone_from(&base.items);
    }
    let index = p.draft.index;
    if s.reader.dev_action(Action::Collections { index, changes }) {
        p.saving = true;
        p.draft.error = None;
        s.dispatch_if_bound();
    } else {
        p.draft.error = Some(wait_label(s.locale));
    }
}

fn open(s: &mut ReadSurface, kind: Kind, index: Option<usize>, edit: Option<usize>, tx: &mut Tx) {
    if library(s).is_none() || modal_open(s) || s.collections.inline().is_some_and(|p| p.saving) {
        return;
    }
    if kind == Kind::Inline {
        tx.scroll_to_instant(RAIL_LIST, 0., 0.);
        if s.collections.inline().is_some() {
            tx.focus_when_shown_in(ROOT, INPUT, true);
            return;
        }
    }
    let mut draft = Draft::new(s, index);
    if kind == Kind::Inline || edit.is_some() {
        draft.begin(edit);
        tx.focus_when_shown_in(ROOT, INPUT, true);
    }
    s.collections.session = Some(Session {
        draft,
        kind,
        saving: false,
    });
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Host {
    Profile,
    Session,
}

impl Host {
    fn get(self, s: &ReadSurface) -> &Draft {
        match self {
            Self::Profile => &s.dev.collection_draft,
            Self::Session => &s.collections.session.as_ref().unwrap().draft,
        }
    }
    fn edit(self, s: &mut ReadSurface) -> &mut Draft {
        match self {
            Self::Profile => &mut s.dev.collection_draft,
            Self::Session => &mut s.collections.session.as_mut().unwrap().draft,
        }
    }
    fn begin(self, s: &mut ReadSurface, at: Option<usize>, tx: &mut Tx) {
        if self == Self::Session
            && let Some(p) = s.collections.session.as_mut()
            && p.kind == Kind::Filters
        {
            p.kind = Kind::Manage;
        }
        self.edit(s).begin(at);
        tx.focus_when_shown_in(ROOT, INPUT, true);
    }
    fn finish(self, s: &mut ReadSurface) {
        let l = s.locale;
        let manage = self == Self::Session
            && s.collections
                .session
                .as_ref()
                .is_some_and(|p| matches!(p.kind, Kind::Manage | Kind::Inline));
        if self.edit(s).finish(l, manage) && manage {
            submit(s);
        }
    }
}

fn copy(value: impl Into<String>, active: bool) -> El {
    text(value.into())
        .font(TextStyle::new(13., if active { 600. } else { 500. }).family(WORKSPACE_BODY))
        .color(if active { t::primary() } else { t::secondary() })
        .min_w(0.)
        .truncate_fade()
}
fn press(key: impl Into<String>, label: &str) -> El {
    row()
        .key(key.into())
        .label(label.to_owned())
        .role("button")
        .focusable(true)
        .press_on_return()
        .center_y()
        .radius(9.)
        .hover_fill(t::muted())
        .focus_ring(2., 1., t::accent())
}
fn small(key: impl Into<String>, label: &str, g: G) -> El {
    press(key, label)
        .size(30., 30.)
        .shrink_by(0.)
        .center()
        .help(label.to_owned())
        .child(icon(g, 16., t::secondary()))
}
fn action(key: &'static str, label: &'static str, primary: bool) -> El {
    selected_action_chrome(primary)
        .key(key)
        .h(34.)
        .label(label)
        .child(copy(label, true).color(t::selected_foreground(primary)))
}
fn art(s: &ReadSurface, key: &str, side: f32) -> El {
    let glyph = match key {
        "val" => return artwork(s.portraits.mark(MatchGame::Valorant), side, "V"),
        "tft" => return artwork(s.portraits.mark(MatchGame::Tft), side, "T"),
        "lol" => return artwork(s.portraits.mark(MatchGame::League), side, "L"),
        "trophy" => G::Trophy,
        "duo" => G::UsersRound,
        "star" => G::Star,
        "gamepad" => G::Gamepad2,
        "swords" => G::Swords,
        "crosshair" => G::Crosshair,
        "flame" => G::Flame,
        "global" => G::Globe,
        _ => G::Folder,
    };
    icon(glyph, side, t::primary())
}

fn art_label(l: Locale, key: &str) -> &'static str {
    match key {
        "val" => "VALORANT",
        "tft" => "Teamfight Tactics",
        "lol" => "League of Legends",
        "trophy" => l.text(["Trophy", "Trophée", "트로피"]),
        "duo" => l.text(["Duo", "Duo", "듀오"]),
        "star" => l.text(["Star", "Étoile", "별"]),
        "gamepad" => l.text(["Gamepad", "Manette", "게임패드"]),
        "swords" => l.text(["Swords", "Épées", "검"]),
        "crosshair" => l.text(["Crosshair", "Viseur", "조준선"]),
        "flame" => l.text(["Flame", "Flamme", "불꽃"]),
        "global" => l.text(["Globe", "Globe", "지구"]),
        _ => l.text(["Folder", "Dossier", "폴더"]),
    }
}

pub(super) fn membership_button(s: &ReadSurface, index: usize) -> Option<El> {
    if !visible(s) {
        return None;
    }
    catalog(s)?.target(index)?;
    let key = format!("collection-menu-{index}");
    let label = collection_label(s.locale);
    let button = if s.carousel()
        && let Some(names) = membership_label(s, index)
    {
        let title = format!("{label} ({names})");
        press(key, &title)
            .help(title)
            .shrink()
            .h(30.)
            .px(9.)
            .gap(6.)
            .child(icon(G::Folder, 15., t::primary()).shrink_by(0.))
            .child(copy(names, true).key(format!("product-account-membership-{index}")))
    } else {
        small(key, label, G::Folder)
    };
    Some(button.on_press(move |s: &mut ReadSurface, tx: &mut Tx| {
        open(s, Kind::Membership, Some(index), None, tx)
    }))
}

pub(super) fn empty_filter(s: &ReadSurface) -> Option<El> {
    if !visible(s) || s.collections.selected.is_none() {
        return None;
    }
    Some(
        action("collection-reset", all_label(s.locale), false)
            .on_press(|s: &mut ReadSurface| select(s, None)),
    )
}

fn new_button(s: &ReadSurface, host: Option<Host>) -> El {
    let l = s.locale;
    let label = new_label(l);
    let button = if host.is_some() {
        press("collection-new", label)
            .gap(5.)
            .px(6.)
            .h(28.)
            .child(icon(G::Plus, 14., t::primary()))
            .child(copy(l.text(["New", "Créer", "새로 만들기"]), true))
    } else {
        small("collection-new", label, G::Plus)
    };
    button.on_press(move |s: &mut ReadSurface, tx: &mut Tx| match host {
        Some(h) => h.begin(s, None, tx),
        None => open(s, Kind::Inline, None, None, tx),
    })
}
fn pencil(s: &ReadSurface, i: usize, name: &str, host: Option<Host>) -> El {
    let label = format!("{} {}", edit_label(s.locale), name);
    small(format!("collection-edit-{i}"), &label, G::Pencil).on_press(
        move |s: &mut ReadSurface, tx: &mut Tx| match host {
            Some(h) => h.begin(s, Some(i), tx),
            None => open(s, Kind::Manage, None, Some(i), tx),
        },
    )
}

fn filter_row(s: &ReadSurface, c: &Catalog, at: Option<usize>, compact: bool, popup: bool) -> El {
    let item = at.map(|i| &c.items[i]);
    let name = item.map_or(all_label(s.locale), |it| &it.name);
    let id = item.map(|it| it.id.clone());
    let active = s.collections.selected == id;
    let count = match &id {
        Some(id) => c.memberships.iter().filter(|m| m.contains(id)).count(),
        None => c.memberships.len(),
    };
    let key = at.map_or_else(
        || "collection-all".to_owned(),
        |i| format!("collection-filter-{i}"),
    );
    let mut button = press(key, name)
        .h(36.)
        .grow(1.)
        .min_w(0.)
        .help(name.to_owned())
        .child(if let Some(it) = item {
            art(s, it.icon, 17.)
        } else {
            icon(G::Grid2x2, 17., t::secondary())
        });
    if compact {
        button = button.center();
    } else {
        button = button
            .px(10.)
            .gap(9.)
            .child(copy(name, active).grow(1.))
            .child(subdued(count.to_string()).shrink_by(0.));
    }
    button = button.on_press(move |s: &mut ReadSurface| select(s, id.clone()));
    let mut entry = row()
        .w_full()
        .h(36.)
        .shrink_by(0.)
        .center_y()
        .radius(9.)
        .child(button);
    if active {
        entry = entry.fill(t::muted()).border(1., t::edge());
    }
    if let Some(i) = at {
        if !compact {
            entry = entry.child(pencil(s, i, name, popup.then_some(Host::Session)));
        }
        if !popup {
            let target = c.items[i].id.clone();
            let id = target.clone();
            entry = entry
                .hover_fill(t::card())
                .accepts_payload(move |s: &ReadSurface, payload| {
                    payload
                        .downcast_ref::<Drag>()
                        .is_some_and(|d| can_drop(s, d, &id))
                })
                .on_payload_drop_as(move |s: &mut ReadSurface, d: &Drag, _, tx| {
                    drop_account(s, d, &target, tx)
                });
        }
    }
    entry
}

fn inline_row(s: &ReadSurface, p: &Session, edit: &Edit) -> El {
    let input = name_field(s, Host::Session, edit)
        .w(0.)
        .h(32.)
        .radius(8.)
        .px(8.)
        .on_focus_change(|s: &mut ReadSurface, focused, _| {
            if !focused {
                s.collections.cancel_inline();
            }
        });
    let mut entry = col()
        .key("collection-inline-new")
        .w_full()
        .gap(2.)
        .shrink_by(0.)
        .on_escape(|s: &mut ReadSurface, tx: &mut Tx| {
            s.collections.cancel_inline();
            tx.focus_when_shown_in(ROOT, "collection-new", true);
        })
        .child(
            row()
                .w_full()
                .h(36.)
                .pl(10.)
                .pr(2.)
                .gap(9.)
                .center_y()
                .child(icon(G::Folder, 17., t::primary()).shrink_by(0.))
                .child(input),
        );
    if let Some(message) = p.draft.error {
        entry = entry.child(
            subdued(message)
                .w_full()
                .wrap()
                .color(t::valorant())
                .role("alert"),
        );
    }
    if p.saving { entry.inert() } else { entry }
}

fn filters(s: &ReadSurface, c: &Catalog, compact: bool, popup: bool) -> El {
    let mut list = col()
        .key(if popup {
            "collection-picker-list"
        } else {
            RAIL_LIST
        })
        .w_full()
        .min_h(0.)
        .gap(2.)
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    if popup {
        list = list.h((38. * (c.items.len() + 1) as f32).min(304.));
    } else {
        list = list.grow(1.);
    }
    list = list.child(filter_row(s, c, None, compact, popup));
    if !compact
        && !popup
        && let Some(p) = s.collections.inline()
        && let Some(edit) = &p.draft.edit
    {
        list = list.child(inline_row(s, p, edit));
    }
    for i in 0..c.items.len() {
        list = list.child(filter_row(s, c, Some(i), compact, popup));
    }
    list
}

pub(super) fn compact_filter(s: &ReadSurface) -> Option<El> {
    let c = library(s)?;
    let active = c
        .items
        .iter()
        .find(|it| Some(&it.id) == s.collections.selected.as_ref());
    let label = active.map_or(collection_label(s.locale), |it| &it.name);
    Some(
        press("collection-picker", label)
            .help(label.to_owned())
            .size(36., 34.)
            .center()
            .fill(t::card())
            .child(art(s, active.map_or("folder", |it| it.icon), 17.))
            .on_press(|s: &mut ReadSurface, tx: &mut Tx| open(s, Kind::Filters, None, None, tx)),
    )
}

pub(super) fn sidebar(s: &ReadSurface) -> Option<El> {
    let c = library(s)?;
    let compact = s.workspace_collapsed;
    let mut head = row().h(32.).center_y().w_full().shrink_by(0.);
    if compact {
        head = head.center().child(compact_filter(s)?);
    } else {
        head = head
            .pl(11.)
            .child(copy(collection_label(s.locale), false).grow(1.));
        if c.items.len() < MAX_ITEMS {
            head = head.child(new_button(s, None));
        }
    }
    Some(
        col()
            .key("collection-sidebar")
            .w_full()
            .grow(1.)
            .min_h(0.)
            .gap(4.)
            .pt(12.)
            .child(head)
            .child(filters(s, c, compact, false)),
    )
}

fn checklist(s: &ReadSurface, host: Host) -> El {
    let draft = host.get(s);
    let mut list = col()
        .key("collection-checklist")
        .w_full()
        .gap(2.)
        .h((38. * draft.items.len() as f32).min(if host == Host::Profile { 114. } else { 304. }))
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    for (i, item) in draft.items.iter().enumerate() {
        let checked = draft.selected.contains(&item.id);
        let mut check = row()
            .size(17., 17.)
            .radius(5.)
            .center()
            .shrink_by(0.)
            .border(1., if checked { t::accent() } else { t::secondary() });
        if checked {
            check = check
                .fill(t::accent())
                .child(icon(G::Check, 13., t::body()));
        }
        let entry = press(format!("collection-check-{i}"), &item.name)
            .role("checkbox")
            .checked(checked)
            .h(36.)
            .grow(1.)
            .min_w(0.)
            .px(8.)
            .gap(10.)
            .help(item.name.clone())
            .child(check)
            .child(art(s, item.icon, 17.))
            .child(copy(&item.name, true).grow(1.))
            .on_press(move |s: &mut ReadSurface| host.edit(s).toggle(i));
        list = list.child(
            row()
                .w_full()
                .h(36.)
                .shrink_by(0.)
                .center_y()
                .child(entry)
                .child(pencil(s, i, &item.name, Some(host))),
        );
    }
    list
}

fn icons(s: &ReadSurface, host: Host, current: &str) -> El {
    let mut board = col().key("collection-icons").w_full().gap(6.);
    for line in ICONS.chunks(6) {
        let mut strip = row().w_full().gap(6.);
        for &key in line {
            let label = art_label(s.locale, key);
            let active = current == key;
            strip = strip.child(
                press(format!("collection-icon-{key}"), label)
                    .role("radio")
                    .checked(active)
                    .help(label)
                    .w(0.)
                    .grow(1.)
                    .h(41.)
                    .center()
                    .fill(if active { t::muted() } else { t::card() })
                    .border(1., if active { t::accent() } else { t::edge() })
                    .child(art(s, key, 20.))
                    .on_press(move |s: &mut ReadSurface| {
                        if let Some(e) = &mut host.edit(s).edit {
                            e.icon = key;
                        }
                    }),
            );
        }
        board = board.child(strip);
    }
    board
}

fn close(s: &mut ReadSurface, _: &mut Tx) {
    let Some(p) = s.collections.session.as_mut() else {
        return;
    };
    if p.saving {
        return;
    }
    let standalone = p.kind == Kind::Manage && !p.draft.edit.as_ref().is_some_and(|e| e.deleting);
    if standalone || !p.draft.back() {
        s.collections.dismiss();
    }
}

fn delete(s: &mut ReadSurface) {
    let Some(p) = s.collections.session.as_mut() else {
        return;
    };
    if p.kind != Kind::Manage || p.saving {
        return;
    }
    let Some(i) = p
        .draft
        .edit
        .as_ref()
        .filter(|e| e.deleting)
        .and_then(|e| e.at)
    else {
        return;
    };
    p.draft.items.remove(i);
    submit(s);
}

fn warning(label: &str) -> El {
    copy(label, true)
        .key("collection-error")
        .color(t::valorant())
        .w_full()
        .help(label.to_owned())
        .role("alert")
}
fn name_field(s: &ReadSurface, host: Host, edit: &Edit) -> El {
    let label = s
        .locale
        .text(["Collection name", "Nom de la collection", "컬렉션 이름"]);
    find_account(&edit.name, INPUT, label, "Smurfs")
        .grow(1.)
        .min_w(0.)
        .max_len(64)
        .on_edit(move |s: &mut ReadSurface| &mut host.edit(s).edit.as_mut().unwrap().name)
        .on_submit(move |s: &mut ReadSurface, _: &mut Tx| host.finish(s))
}

fn editor(s: &ReadSurface, host: Host, edit: &Edit) -> El {
    let l = s.locale;
    let d = host.get(s);
    let creating = edit.at.is_none();
    let manage = host == Host::Session
        && s.collections
            .session
            .as_ref()
            .is_some_and(|p| p.kind == Kind::Manage);
    let mut form = col()
        .key(if edit.deleting {
            "collection-confirmation"
        } else {
            "collection-editor"
        })
        .w_full()
        .gap(10.);
    if edit.deleting {
        if let Some(error) = d.error {
            form = form.child(warning(error));
        }
        return form
            .child(
                body(format!(
                    "{} “{}”?",
                    remove_label(l),
                    d.items[edit.at.unwrap()].name
                ))
                .w_full()
                .truncate_fade(),
            )
            .child(subdued(l.text([
                "All accounts stay in your library.",
                "Tous les comptes restent dans ta bibliothèque.",
                "모든 계정이 라이브러리에 유지됩니다.",
            ])))
            .child(
                row()
                    .w_full()
                    .gap(8.)
                    .child(el().grow(1.))
                    .child(action("collection-cancel", cancel(l), false).on_press(close))
                    .child(
                        action("collection-delete-confirm", remove_label(l), false)
                            .on_press(delete),
                    ),
            );
    }
    let input = name_field(s, host, edit);
    form = form.child(
        row()
            .key("collection-input-row")
            .w_full()
            .center_y()
            .gap(12.)
            .child(art(s, edit.icon, 21.).shrink_by(0.))
            .child(input),
    );
    if let Some(error) = d.error {
        form = form.child(warning(error));
    }
    if creating {
        return form;
    }
    let mut footer = row()
        .key("collection-editor-footer")
        .w_full()
        .center_y()
        .gap(8.);
    if manage {
        footer = footer.child(
            small("collection-delete", remove_label(l), G::Trash2).on_press(
                |s: &mut ReadSurface| {
                    let draft = Host::Session.edit(s);
                    draft.error = None;
                    if let Some(e) = &mut draft.edit {
                        e.deleting = true;
                    }
                },
            ),
        );
    }
    let done = if manage {
        save_label(l)
    } else {
        l.text(["Done", "Terminé", "완료"])
    };
    footer = footer
        .child(el().grow(1.))
        .child(action("collection-cancel", cancel(l), false).on_press(
            move |s: &mut ReadSurface, tx: &mut Tx| {
                if host == Host::Profile {
                    profile_escape(s);
                } else {
                    close(s, tx)
                }
            },
        ))
        .child(
            action("collection-done", done, true)
                .on_press(move |s: &mut ReadSurface| host.finish(s)),
        );
    form.child(icons(s, host, edit.icon)).child(footer)
}

fn heading(s: &ReadSurface, host: Host) -> El {
    let draft = host.get(s);
    let mut head = row()
        .key("collection-heading")
        .w_full()
        .h(28.)
        .gap(8.)
        .center_y();
    if host == Host::Session
        && let Some(index) = draft.index
        && let Some((_, card, _)) = s.reader.dev_account(Some(index))
        && let Some(name) = card.title()
    {
        head = head
            .child(artwork(s.portraits.account(&card), 28., "").radius(7.))
            .child(copy(name, true).grow(1.).help(name.to_owned()));
    } else {
        head = head.child(copy(collection_label(s.locale), true).grow(1.));
    }
    if draft.items.len() < MAX_ITEMS && draft.edit.is_none() {
        head = head.child(new_button(s, Some(host)));
    }
    head
}

pub(super) fn profile_fields(s: &ReadSurface) -> El {
    let host = Host::Profile;
    let draft = host.get(s);
    if draft.base.is_none() {
        return el().h(0.);
    }
    let mut content = col().w_full().gap(6.).child(heading(s, host));
    if let Some(edit) = &draft.edit {
        content = content.child(editor(s, host, edit));
    } else if !draft.items.is_empty() {
        content = content.child(checklist(s, host));
    }
    content
}

pub(super) fn overlay(s: &ReadSurface) -> Option<El> {
    let p = s.collections.session.as_ref()?;
    if p.kind == Kind::Inline || (p.kind == Kind::Drop && p.saving) {
        return None;
    }
    let c = library(s)?;
    let l = s.locale;
    let host = Host::Session;
    let mut title = collection_label(l);
    let mut content = col()
        .key("collection-dialog")
        .w(400.)
        .gap(12.)
        .px(22.)
        .py(20.)
        .radius(20.)
        .fill(t::surface())
        .border(1., t::edge());
    if let Some(edit) = &p.draft.edit {
        title = if edit.at.is_none() {
            new_label(l)
        } else {
            edit_label(l)
        };
        if edit.at.is_some() && !edit.deleting {
            content = content.child(body(title).key("collection-editor-title"));
        }
        content = content.child(editor(s, host, edit));
    } else {
        content = content.child(heading(s, host));
        if p.kind == Kind::Filters {
            content = content.child(filters(s, c, false, true));
        } else if !p.draft.items.is_empty() {
            content = content.child(checklist(s, host));
        }
        if let Some(error) = p.draft.error {
            content = content.child(warning(error));
        }
        if matches!(p.kind, Kind::Membership | Kind::Drop) {
            content = content.child(
                row()
                    .w_full()
                    .gap(8.)
                    .child(el().grow(1.))
                    .child(action("collection-cancel", cancel(l), false).on_press(close))
                    .child(action("collection-save", save_label(l), true).on_press(submit)),
            );
        }
    }
    if p.saving {
        content = content.inert();
    }
    Some(
        col()
            .absolute(0., 0.)
            .w_full()
            .h_full()
            .center()
            .fill(Color::srgba(0x00000080))
            .child(content.role("dialog").label(title).modal_tx(true, close)),
    )
}
