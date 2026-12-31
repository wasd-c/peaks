//! Wiring for the native account editor. The parent owns account collection
//! state, the editor contract owns mutation legality, and the peer owns ACKs.
use super::*;
use crate::preview_account_launch::Game;
use crate::{
    account_editor_ui, preview_account_edit as contract, preview_portrait_catalog as catalog,
};
use peaks_rune::bridge_client::BridgeError;
use serde_json::{Value, json};

pub(crate) struct Job {
    pub epoch: u64,
    pub ticket: contract::Ticket,
}

#[derive(Default)]
pub(super) struct Flow {
    editor: Option<contract::Editor>,
    origin: Option<Origin>,
    direct_delete: bool,
    removed: u8,
    confirmed: [Option<contract::Preferences>; 3],
    rendered: [Option<Image>; 3],
    picker: Option<Picker>,
    draft_image: Option<Image>,
    picker_sequence: u64,
}

struct Picker {
    game: Game,
    query: TextEdit,
    page: usize,
    images: Vec<(&'static str, Image)>,
}

impl Flow {
    pub(super) fn opened_from_profile(&self, index: usize) -> bool {
        self.origin == Some(Origin::Profile(index))
    }
    pub(super) fn clear(&mut self) {
        if let Some(editor) = &mut self.editor {
            editor.privacy_clear();
        }
        self.editor = None;
        self.origin = None;
        self.direct_delete=false;
        self.picker = None;
        self.draft_image = None;
        self.picker_sequence = self.picker_sequence.wrapping_add(1);
    }
    pub(super) fn has(&self, i: usize) -> bool {
        i < 3 && self.removed & (1 << i) == 0
    }
    pub(super) fn retain(&mut self, mask: u8) {
        for i in 0..3 {
            if mask & (1 << i) == 0 {
                self.removed |= 1 << i;
                self.confirmed[i] = None;
                self.rendered[i] = None;
            }
        }
    }
    pub(super) fn favorite(&self, i: usize) -> contract::Favorite {
        self.confirmed
            .get(i)
            .and_then(Option::as_ref)
            .map(|p| p.favorite)
            .unwrap_or_default()
    }
    pub(super) fn portrait(&self, i: usize) -> Option<&Image> {
        self.rendered.get(i).and_then(Option::as_ref)
    }
    fn edit_error(&self) -> Option<contract::Error> {
        self.editor.as_ref().and_then(contract::Editor::error)
    }
}

pub(super) fn background(s: &Shell, index: usize) -> El {
    match s.accounts.edit_flow.origin {
        Some(Origin::Profile(i)) if i == index => profile(s, index),
        _ => browse(s),
    }
}

pub(super) fn open(s: &mut Shell, i: usize, tx: &mut rune::Tx) {
    if s.is_locked() || s.accounts.private || !s.accounts.has_account(i) || i >= 3 {
        return;
    }
    let origin = match s.accounts.panel {
        Panel::Browse => Origin::Collection(i),
        Panel::Profile(i) => Origin::Profile(i),
        _ => return,
    };
    let Some(key) = contract::AccountKey::from_index(i) else {
        return;
    };
    let saved = s.accounts.edit_flow.confirmed[i].as_ref();
    let icon = saved.and_then(|p| p.portrait.as_ref()).map(
        |portrait| json!({"game":portrait.game().as_wire(),"characterId":portrait.character_id()}),
    );
    let state = json!({"locked":false,"accounts":[{"id":key.wire(),"owned":true,
        "nickname":s.accounts.nicknames[i],"accountIcon":icon,
        "favoriteGame":saved.map(|p|p.favorite.to_wire()).unwrap_or_default()}]});
    let Ok(editor) = contract::Editor::open(&state, key, s.accounts.private, normalize_nickname)
    else {
        return;
    };
    s.accounts.edit_flow.clear();
    s.accounts.edit_flow.origin = Some(origin);
    s.accounts.edit_flow.editor = Some(editor);
    s.accounts.nick = TextEdit::new(&s.accounts.nicknames[i]);
    s.accounts.panel = Panel::Edit(i);
    tx.focus_when_shown("account-nickname", true);
}

pub(super) fn open_delete(s:&mut Shell,index:usize,tx:&mut rune::Tx) {
    if s.accounts.panel!=Panel::Profile(index) {return;}
    open(s,index,tx);
    if let Some(editor)=&mut s.accounts.edit_flow.editor && editor.confirm_delete().is_ok() {
        s.accounts.edit_flow.direct_delete=true;
        tx.focus_when_shown("account-delete-cancel",true);
    }
}

fn restore(s: &mut Shell, tx: &mut rune::Tx) {
    let origin = s.accounts.edit_flow.origin;
    s.accounts.clear_profile_edit_form();
    if let Some(Origin::Profile(i)) = origin {
        s.accounts.panel = Panel::Profile(i);
    }
    if let Some(Origin::Collection(i)) = origin {
        tx.focus_in(CARD_KEYS[i], "account-edit", true);
    } else {
        tx.focus_when_shown(context_menu::TRIGGER, true);
    }
}

fn close(s: &mut Shell, tx: &mut rune::Tx) {
    let Some(editor) = &mut s.accounts.edit_flow.editor else {
        return;
    };
    if editor.is_pending() {
        return;
    }
    if s.accounts.edit_flow.picker.is_some() {
        s.accounts.edit_flow.picker = None;
        tx.focus_when_shown("account-edit-portrait", true);
        return;
    }
    if editor.step() == contract::Step::ConfirmDelete {
        if s.accounts.edit_flow.direct_delete {
            if editor.close().is_ok() {restore(s,tx);}
        } else if editor.cancel_delete().is_ok() {
            tx.focus_when_shown("account-edit-remove", true);
        }
    } else if editor.close().is_ok() {
        restore(s, tx);
    }
}

fn submit(s: &mut Shell, tx: &mut rune::Tx) {
    if s.is_locked() || s.accounts.private || s.route != crate::Route::Accounts {
        return;
    }
    let Some(editor) = &mut s.accounts.edit_flow.editor else {
        return;
    };
    let ticket = if editor.step() == contract::Step::ConfirmDelete {
        editor.begin_delete()
    } else {
        if editor.set_nickname(&s.accounts.nick.text).is_err() {
            return;
        }
        editor.begin_save(normalize_nickname)
    };
    if let Ok(ticket) = ticket {
        let job = Job {
            epoch: s.vault_epoch,
            ticket: ticket.clone(),
        };
        if let Err(error) = s.dispatch(crate::demo_search::Job::Edit(job)) {
            s.complete_preview_editor(
                Job {
                    epoch: s.vault_epoch,
                    ticket,
                },
                Err(error),
                tx,
            );
        }
    }
}

impl Shell {
    pub(crate) fn complete_preview_editor(
        &mut self,
        job: Job,
        reply: Result<Value, BridgeError>,
        tx: &mut rune::Tx,
    ) -> bool {
        if self.is_locked()
            || self.accounts.private
            || self.route != crate::Route::Accounts
            || job.epoch != self.vault_epoch
        {
            return false;
        }
        let Some(editor) = &mut self.accounts.edit_flow.editor else {
            return false;
        };
        let answer = editor.complete(
            &job.ticket,
            reply.as_ref().map_err(|_| contract::Error::BadAck),
        );
        match answer {
            Ok(contract::Confirmed::Saved(key, preferences)) if key.index() < 3 => {
                let i = key.index();
                self.accounts.nicknames[i] = preferences.nickname().to_string();
                let portrait = preferences.portrait.as_ref().and_then(catalog::resolve);
                self.accounts.edit_flow.confirmed[i] = Some(preferences);
                self.accounts.edit_flow.rendered[i] = None;
                restore(self, tx);
                if let (Some(row), Some(handle)) = (portrait, self.app_handle.clone()) {
                    let epoch = self.vault_epoch;
                    let _ = std::thread::Builder::new()
                        .name("peaks-edited-portrait".into())
                        .spawn(move || {
                            let mut result = catalog::page_art(&[row]);
                            handle.update_if(move |s, _| {
                                if s.is_locked()
                                    || s.accounts.private
                                    || s.vault_epoch != epoch
                                    || !s.accounts.has_account(i)
                                    || s.accounts.edit_flow.confirmed[i]
                                        .as_ref()
                                        .and_then(|p| p.portrait.as_ref())
                                        .is_none_or(|p| {
                                            p.game() != catalog::game(row)
                                                || p.character_id() != row.id
                                        })
                                {
                                    return false;
                                }
                                s.accounts.edit_flow.rendered[i] =
                                    result.pop().map(|(_, image)| image);
                                true
                            });
                        });
                }
                true
            }
            Ok(contract::Confirmed::Removed(key)) if key.index() < 3 => {
                let i = key.index();
                self.accounts.edit_flow.retain(!(1u8 << i));
                self.accounts.nicknames[i].clear();
                if self.accounts.active == Some(i) {
                    self.accounts.active = None;
                }
                self.accounts.clear_profile_edit_form();
                self.account_projection_dirty = true;
                tx.focus_when_shown(
                    if self.accounts.account_count() == 0 {
                        "accounts-add-first"
                    } else {
                        "accounts-add"
                    },
                    true,
                );
                true
            }
            Err(contract::Error::Stale) => false,
            _ => true,
        }
    }
}

fn select_favorite(s: &mut Shell, favorite: contract::Favorite) {
    if let Some(editor) = &mut s.accounts.edit_flow.editor {
        let _ = editor.set_favorite(favorite);
    }
}

fn start_picker(s: &mut Shell, tx: &mut rune::Tx) {
    let Some(editor) = &s.accounts.edit_flow.editor else {
        return;
    };
    if editor.is_pending() {
        return;
    }
    let game = editor
        .draft()
        .and_then(|p| p.portrait.as_ref())
        .map(|item| item.game())
        .unwrap_or(Game::Valorant);
    s.accounts.edit_flow.picker = Some(Picker {
        game,
        query: TextEdit::new(""),
        page: 0,
        images: Vec::new(),
    });
    load_picker(s);
    tx.focus_when_shown("account-portrait-query", true);
}

fn load_picker(s: &mut Shell) {
    let (Some(picker), Some(handle)) = (&mut s.accounts.edit_flow.picker, s.app_handle.clone())
    else {
        return;
    };
    let all = catalog::matches(picker.game, &picker.query.text);
    picker.page = picker.page.min(all.len().saturating_sub(1) / catalog::PAGE);
    let offset = picker.page * catalog::PAGE;
    let entries = all
        .into_iter()
        .skip(offset)
        .take(catalog::PAGE)
        .collect::<Vec<_>>();
    picker.images.clear();
    s.accounts.edit_flow.picker_sequence = s.accounts.edit_flow.picker_sequence.wrapping_add(1);
    let sequence = s.accounts.edit_flow.picker_sequence;
    let epoch = s.vault_epoch;
    let _ = std::thread::Builder::new()
        .name("peaks-portrait-page".into())
        .spawn(move || {
            let images = catalog::page_art(&entries);
            handle.update_if(move |s, _| {
                if s.is_locked()
                    || s.accounts.private
                    || s.vault_epoch != epoch
                    || sequence != s.accounts.edit_flow.picker_sequence
                {
                    return false;
                }
                let Some(picker) = &mut s.accounts.edit_flow.picker else {
                    return false;
                };
                picker.images = images;
                true
            });
        });
}

fn apply_portrait(s: &mut Shell, tx: &mut rune::Tx, game: Option<(Game, &'static str)>) {
    let image = game.and_then(|(_, id)| {
        s.accounts
            .edit_flow
            .picker
            .as_ref()?
            .images
            .iter()
            .find(|(key, _)| *key == id)
            .map(|(_, image)| image.clone())
    });
    if let Some(editor) = &mut s.accounts.edit_flow.editor {
        let picked = game.and_then(|(game, id)| contract::Portrait::new(game, id).ok());
        if editor.set_portrait(picked).is_ok() {
            s.accounts.edit_flow.draft_image = image;
            s.accounts.edit_flow.picker = None;
        }
    }
    tx.focus_when_shown("account-edit-portrait", true);
}

fn show_picker(s: &Shell, p: &Picker) -> El {
    let l = s.language;
    let title = contract::Label::ChooseIcon.text(l);
    let query = [
        "Search characters",
        "Rechercher un personnage",
        "캐릭터 검색",
    ][l];
    let entries = catalog::matches(p.game, &p.query.text);
    let last = entries.len().saturating_sub(1) / catalog::PAGE;
    let page = p.page.min(last);
    let mut roster = col().key("account-portrait-results").gap(8.);
    let visible = entries
        .iter()
        .skip(page * catalog::PAGE)
        .take(catalog::PAGE)
        .collect::<Vec<_>>();
    for set in visible.chunks(4) {
        let mut line = row().w_full().gap(8.);
        for entry in set {
            let game = catalog::game(entry);
            let id = entry.id;
            let name = entry.names[l];
            let art = artwork(
                p.images
                    .iter()
                    .find(|(row, _)| *row == id)
                    .map(|(_, img)| img),
                40.,
                "",
            );
            line = line.child(
                el().key(format!("account-portrait-{id}"))
                    .label(name)
                    .role("button")
                    .focusable(true)
                    .press_on_return()
                    .grow(1.)
                    .min_w(0.)
                    .h(60.)
                    .center()
                    .hover_fill(t::muted())
                    .child(
                        col()
                            .center()
                            .gap(3.)
                            .child(art)
                            .child(subdued(name).truncate()),
                    )
                    .on_press(move |s: &mut Shell, tx: &mut rune::Tx| {
                        apply_portrait(s, tx, Some((game, id)))
                    }),
            );
        }
        roster = roster.child(line);
    }
    if visible.is_empty() {
        roster = roster.child(
            subdued(
                [
                    "No characters found",
                    "Aucun personnage trouvé",
                    "캐릭터 없음",
                ][l],
            )
            .role("status"),
        );
    }
    let mut tabs = row().gap(8.);
    for game in [Game::Valorant, Game::League] {
        let name = game.as_wire();
        let key = if game == Game::Valorant {
            "account-portrait-valorant"
        } else {
            "account-portrait-league"
        };
        tabs = tabs.child(
            control(key, name, game == p.game).on_press(move |s: &mut Shell| {
                if let Some(p) = &mut s.accounts.edit_flow.picker {
                    p.game = game;
                    p.page = 0;
                    p.query.replace_text("");
                }
                load_picker(s);
            }),
        );
    }
    el().key("account-portrait-layer")
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .center()
        .fill(rune::Color::srgba(0x00000080))
        .child(
            col()
                .key("account-portrait-picker")
                .role("dialog")
                .label(title)
                .modal_tx(false, close)
                .w(440.)
                .max_w(440.)
                .gap(11.)
                .px(18.)
                .py(16.)
                .radius(20.)
                .fill(t::card())
                .child(
                    row()
                        .w_full()
                        .justify_between()
                        .center_y()
                        .child(body(title))
                        .child(
                            control(
                                "account-portrait-close",
                                ["Close", "Fermer", "닫기"][l],
                                false,
                            )
                            .on_press(close),
                        ),
                )
                .child(tabs)
                .child(
                    text_input(&p.query, type_::BODY)
                        .key("account-portrait-query")
                        .label(query)
                        .placeholder(query, t::secondary())
                        .w_full()
                        .h(32.)
                        .px(8.)
                        .fill(t::surface())
                        .radius(6.)
                        .on_edit(|s: &mut Shell| {
                            &mut s
                                .accounts
                                .edit_flow
                                .picker
                                .as_mut()
                                .expect("visible picker")
                                .query
                        })
                        .on_submit(|s: &mut Shell, _| load_picker(s)),
                )
                .child(
                    control("account-portrait-search-submit", query, false)
                        .on_press(|s: &mut Shell| load_picker(s)),
                )
                .child(
                    control(
                        "account-portrait-equipped",
                        contract::Label::EquippedIcon.text(l),
                        false,
                    )
                    .disabled(true),
                )
                .child(roster)
                .child(
                    row()
                        .w_full()
                        .justify_between()
                        .center_y()
                        .child(
                            control(
                                "account-portrait-prev",
                                ["Previous", "Précédent", "이전"][l],
                                false,
                            )
                            .disabled(page == 0)
                            .on_press(|s: &mut Shell| {
                                if let Some(p) = &mut s.accounts.edit_flow.picker {
                                    p.page = p.page.saturating_sub(1);
                                }
                                load_picker(s);
                            }),
                        )
                        .child(subdued(format!("{} / {}", page + 1, last + 1)))
                        .child(
                            control(
                                "account-portrait-next",
                                ["Next", "Suivant", "다음"][l],
                                false,
                            )
                            .disabled(page == last)
                            .on_press(|s: &mut Shell| {
                                if let Some(p) = &mut s.accounts.edit_flow.picker {
                                    p.page += 1;
                                }
                                load_picker(s);
                            }),
                        ),
                )
                .child(
                    control(
                        "account-portrait-latest",
                        contract::Label::LatestCharacter.text(l),
                        false,
                    )
                    .on_press(|s: &mut Shell, tx: &mut rune::Tx| apply_portrait(s, tx, None)),
                ),
        )
}

pub(crate) fn overlay(s: &Shell) -> Option<El> {
    let a = &s.accounts;
    let l = s.language;
    if s.is_locked() || a.private || s.route != crate::Route::Accounts {
        return None;
    }
    let Panel::Edit(i) = a.panel else {
        return None;
    };
    let editor = a.edit_flow.editor.as_ref()?;
    if editor.account().index() != i {
        return None;
    }
    let draft = editor.draft()?;
    if let Some(picker) = &a.edit_flow.picker {
        return Some(show_picker(s, picker));
    }
    let pending = editor.is_pending();
    let confirming_delete = editor.step() == contract::Step::ConfirmDelete;
    let nickname_problem = normalize_nickname(&a.nick.text).err();
    let avatar = action("account-edit-portrait", contract::Label::ChooseIcon.text(l))
        .size(96., 96.)
        .px(0.)
        .radius(16.)
        .clip_rounded(16.)
        .disabled(pending)
        .child(artwork(
            a.edit_flow
                .draft_image
                .as_ref()
                .or_else(|| {
                    (draft.portrait.is_some())
                        .then(|| a.edit_flow.portrait(i))
                        .flatten()
                })
                .or_else(|| a.art.portraits[i].as_ref()),
            96.,
            "R",
        ))
        .on_press(start_picker);
    // Match the web nickname field: one visual/a11y line, with a
    // readable placeholder that never becomes the committed value.
    let nickname = text_input(&a.nick, type_::BODY)
        .key("account-nickname")
        .single_line()
        .label(NICKNAME[l])
        .placeholder(
            a.identity(i, l).split('#').next().unwrap_or_default(),
            t::secondary(),
        )
        .color(t::primary())
        .w_full()
        .h(34.)
        .px(11.)
        .py(7.)
        .radius(11.)
        .fill(t::card())
        .border(1., rune::Color::srgb(0x3c3d40))
        .focus_ring(2., 0., t::accent())
        .disabled(pending)
        .on_edit(|s: &mut Shell| &mut s.accounts.nick)
        .on_submit(submit);
    let mut favorites = row().key("account-edit-favorites").role("group").gap(8.);
    for (n, item) in contract::Favorite::ALL.into_iter().enumerate() {
        let key = [
            "account-favorite-global",
            "account-favorite-valorant",
            "account-favorite-league",
            "account-favorite-tft",
            "account-favorite-ask",
        ][n];
        let name = match item {
            contract::Favorite::Global => contract::Label::UseGlobal.text(l),
            contract::Favorite::Ask => contract::Label::Ask.text(l),
            contract::Favorite::Game(g) => g.as_wire(),
        };
        let child = match item {
            contract::Favorite::Game(g) => profile_icon(
                s,
                Some(match g {
                    Game::League => 0,
                    Game::Valorant => 1,
                    Game::Tft => 2,
                }),
                24.,
            ),
            contract::Favorite::Global => {
                account_editor_ui::glyph(account_editor_ui::GLOBAL, 16., t::primary())
            }
            contract::Favorite::Ask => {
                account_editor_ui::glyph(account_editor_ui::ASK, 16., t::primary())
            }
        };
        let selected = draft.favorite == item;
        let tile = action(key, name)
            .size(44., 44.)
            .px(0.)
            .radius(12.)
            .border(
                1.,
                if selected {
                    t::accent()
                } else {
                    rune::Color::srgb(0x3c3d40)
                },
            )
            .focus_ring(2., 1., t::accent())
            .checked(draft.favorite == item)
            .fill(if draft.favorite == item {
                t::muted()
            } else {
                t::card()
            })
            .disabled(pending)
            .child(child)
            .on_press(move |s: &mut Shell| select_favorite(s, item));
        let tile = if selected {
            tile.child(
                row()
                    .absolute(30., -3.)
                    .size(16., 16.)
                    .radius(8.)
                    .center()
                    .fill(t::accent())
                    .a11y_hidden()
                    .child(account_editor_ui::glyph(
                        account_editor_ui::CHECK,
                        14.,
                        t::body(),
                    )),
            )
        } else {
            tile
        };
        favorites = favorites.child(tile);
    }
    let favorite_context = match draft.favorite {
        contract::Favorite::Global => Some(
            row().gap(6.).center_y().flex_wrap()
                .child(subdued(["Global favorite:", "Jeu favori global :", "전역 즐겨찾기:"][l])
                    .font(rune::tok::TextStyle::new(10.,450.)))
                .child(subdued("VALORANT").font(rune::tok::TextStyle::new(10.,600.))),
        ),
        contract::Favorite::Ask => Some(subdued(contract::Label::Ask.text(l))),
        _ => None,
    };
    let status = if let Some(error) = nickname_problem {
        Some(subdued(nickname_error(error, l)).role("alert").wrap())
    } else if a.edit_flow.edit_error().is_some() {
        Some(
            subdued(
                [
                    "Could not confirm the change. Try again.",
                    "Impossible de confirmer la modification. Réessaie.",
                    "변경을 확인할 수 없습니다. 다시 시도하세요.",
                ][l],
            )
            .role("alert")
            .wrap(),
        )
    } else {
        None
    };
    let delete = contract::Label::Delete.text(l);
    let primary = if confirming_delete {
        action("account-delete-confirm",delete)
            .child(text(delete).font(type_::BODY).color(t::primary()))
    } else {
        control("account-save",SAVE[l],true)
    }
    .w_full()
    .h(34.)
    .disabled(pending || (nickname_problem.is_some() && !confirming_delete))
    .on_press(submit);
    let secondary = if confirming_delete {
        control(
            "account-delete-cancel",
            ["Cancel", "Annuler", "취소"][l],
            false,
        )
        .w_full()
        .h(34.)
        .disabled(pending)
        .on_press(close)
    } else {
        control("account-edit-remove", delete, false)
            .w_full()
            .h(34.)
            .disabled(pending)
            .on_press(|s: &mut Shell, tx: &mut rune::Tx| {
                if let Some(editor) = &mut s.accounts.edit_flow.editor
                    && editor.confirm_delete().is_ok()
                {
                    tx.focus_when_shown("account-delete-cancel", true);
                }
            })
    };
    let close_action = action("account-edit-close", ["Close", "Fermer", "닫기"][l])
        .size(30., 30.)
        .px(0.)
        .fill(rune::Color::TRANSPARENT)
        .hover_fill(t::muted())
        .focus_ring(2., 0., t::accent())
        .child(account_editor_ui::glyph(
            account_editor_ui::CLOSE,
            16.,
            t::primary(),
        ))
        .disabled(pending)
        .on_press(close);
    Some(account_editor_ui::view(
        account_editor_ui::Form {
            locale: l,
            avatar,
            identity: a.identity(i, l).into(),
            nickname: Some(nickname),
            favorites,
            favorite_context,
            status,
            primary,
            secondary,
            close: close_action,
            confirming_delete,
        },
        close,
    ))
}
