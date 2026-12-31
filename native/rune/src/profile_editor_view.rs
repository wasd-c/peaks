//! Profile editing in the daily account library. All fields here are draft
//! values until one Save is acknowledged by the existing account bridge.
use super::super::{ROOT, account_cards_view, collections, watchlist_view};
use super::{
    Action, Dialog, G, GAMES, Game, Locale, MARKS, REMOVE_LABEL, ReadSurface, action,
    action_chrome, artwork, avatar, compact, favorite, game_slot, icon, picture, sign_in, t,
};
use crate::{
    native_ui::WORKSPACE_BODY,
    product_account_card::{AccountCard, PortraitAppearance},
    product_reader::Page,
};
use rune::{
    Color, El, Icon, Image, ScrollSpec, SurfaceFit, Tx, col, el, row, text, tok::TextStyle,
};

const TITLE: [&str; 3] = ["Edit profile", "Modifier le profil", "프로필 편집"];
const CANCEL: [&str; 3] = ["Cancel", "Annuler", "취소"];
const ALIAS: [&str; 3] = ["Nickname", "Surnom", "별명"];
const PORTRAIT: [&str; 3] = [
    "Choose game portrait",
    "Choisir un portrait de jeu",
    "게임 초상화 선택",
];
const AUTOMATIC: [&str; 3] = ["Automatic", "Automatique", "자동"];

#[derive(Default, PartialEq, Eq)]
pub(super) enum SaveState {
    #[default]
    Ready,
    Pending,
    Failed,
}

#[derive(Clone, Copy)]
pub(super) enum Tool {
    Mfa,
    Riot,
    Reconnect,
    Remove,
}

// The overlap is part of the portrait button, not a second click target.
static PORTRAIT_GLYPH: Icon = Icon {
    name: "peaks-game-portraits",
    view: 24.,
    body: concat!(
        r#"<path d="M14 5.9L13.9 5A2 2 0 0 0 11.5 3.6L4.1 5.3A2 2 0 0 0 2.6 7.7L5 18A2 2 0 0 0 7.4 19.5L9.6 19" fill="none" stroke="currentColor" stroke-width="1.85"/>"#,
        r#"<rect x="9.9" y="6.25" width="10.9" height="14.1" rx="2.1" transform="rotate(8 15.4 13.3)" fill="none" stroke="currentColor" stroke-width="1.85"/>"#,
    ),
};

fn copy(value: impl Into<String>, size: f32, weight: f32, tint: Color) -> El {
    text(value.into())
        .font(TextStyle::new(size, weight).family(WORKSPACE_BODY))
        .color(tint)
}

fn caption(value: impl Into<String>) -> El {
    copy(value, 12., 600., t::primary())
}

fn rule() -> El {
    el().w_full().h(1.).min_h(1.).fill(t::edge()).a11y_hidden()
}

fn muted_button(key: &'static str, label: &'static str) -> El {
    action(key, label)
        .h(36.)
        .fill(Color::TRANSPARENT)
        .hover_fill(t::muted())
        .focus_ring(2., 2., t::accent())
        .child(caption(label))
}

fn waiting(s: &ReadSurface) -> bool {
    s.reader.loading() || s.reader.dev_busy() || s.dev.profile_save == SaveState::Pending
}

pub(in crate::product_read_view) fn profile_completed(s: &mut ReadSurface) {
    if !matches!(s.dev.dialog, Dialog::Edit | Dialog::Pick) {
        return;
    }
    // Never carry this draft into a locked session or apply it to a new
    // account at the same roster position after an artwork refresh.
    if s.reader.page() != Page::Accounts || s.reader.aliases() || !collections::profile_current(s) {
        s.dev.dismiss();
        return;
    }
    if s.dev.profile_save == SaveState::Pending && !s.reader.dev_busy() {
        if s.reader.dev_status() == crate::product_bridge::dev::SAVED {
            s.dev.dismiss();
        } else {
            s.dev.profile_save = SaveState::Failed;
        }
    }
}

fn save(s: &mut ReadSurface) {
    if waiting(s) || s.dev.confirm_tool.is_some() {
        return;
    }
    let Some(index) = s.dev.index else { return };
    if !collections::can_save(s) {
        s.dev.dialog = Dialog::Edit;
        return;
    }
    let favorite = match s.dev.favorite {
        0 => None,
        4 => Some("ask"),
        n => Some(GAMES[n - 1].1),
    };
    let request = Action::Save {
        index,
        alias: s.dev.alias.text.clone(),
        favorite,
        icon: s.dev.icon,
        equipped: s.dev.equipped,
        collections: s.dev.collection_draft.changes(),
    };
    if s.reader.dev_action(request) {
        s.dev.profile_save = SaveState::Pending;
        s.dispatch_if_bound();
    } else {
        s.dev.profile_save = SaveState::Failed;
    }
}

fn cancel(s: &mut ReadSurface) {
    if s.dev.profile_save != SaveState::Pending {
        s.dev.dismiss();
    }
}

fn back_to_fields(s: &mut ReadSurface, tx: &mut Tx) {
    s.dev.dialog = Dialog::Edit;
    tx.focus_when_shown_in(ROOT, "dev-avatar", tx.focus_visible());
}

fn escape(s: &mut ReadSurface, tx: &mut Tx) {
    if s.dev.confirm_tool.take().is_some() || s.dev.profile_save == SaveState::Pending {
        return;
    }
    if s.dev.dialog == Dialog::Pick {
        back_to_fields(s, tx);
    } else if !collections::profile_escape(s) {
        cancel(s);
    }
}

fn selected(s: &ReadSurface, card: &AccountCard) -> PortraitAppearance {
    match (s.dev.equipped, s.dev.icon) {
        (Some(game), _) => PortraitAppearance::Equipped(game),
        (_, Some(Some(id))) => PortraitAppearance::Catalogue(id),
        (_, Some(None)) => PortraitAppearance::Automatic,
        _ => card.appearance.portrait,
    }
}

fn tool(s: &mut ReadSurface, item: Tool, confirmed: bool) {
    if waiting(s) || !collections::profile_current(s) {
        return;
    }
    let Some((i, card, _)) = s.reader.dev_account(s.dev.index) else {
        return;
    };
    if !confirmed
        && (s.dev.alias.text != card.alias.as_deref().unwrap_or("")
            || s.dev.favorite != favorite(&card)
            || selected(s, &card) != card.appearance.portrait
            || collections::profile_expanded(s)
            || s.dev.collection_draft.changes().is_some())
    {
        s.dev.confirm_tool = Some(item);
        return;
    }
    s.dev.confirm_tool = None;
    match item {
        Tool::Mfa if card.authenticator_available => s.send_dev(Action::CopyCode(i)),
        Tool::Mfa => s.dev.dialog = Dialog::Mfa,
        Tool::Riot => s.send_dev(Action::Manage(i)),
        Tool::Reconnect => sign_in(s, Some(i)),
        Tool::Remove => s.dev.dialog = Dialog::Remove,
    }
}

fn tool_row(key: &'static str, label: &'static str, glyph: G, item: Tool) -> El {
    let tint = if matches!(item, Tool::Remove) {
        t::valorant()
    } else {
        t::primary()
    };
    action(key, label)
        .w_full()
        .h(34.)
        .px(6.)
        .gap(10.)
        .center_y()
        .fill(Color::TRANSPARENT)
        .hover_fill(t::muted())
        .focus_ring(2., 2., t::accent())
        .child(icon(glyph, 16., tint))
        .child(copy(label, 12., 500., tint).min_w(0.).truncate_fade())
        .child(el().grow(1.))
        .on_press(move |s: &mut ReadSurface| tool(s, item, false))
}

fn tools(locale: Locale, protected: bool) -> El {
    let mut list = col().w_full();
    if protected {
        #[cfg(feature = "daily")]
        {
            list = list.child(tool_row(
                "daily-copy-code",
                locale.text(["Copy MFA code", "Copier le code MFA", "MFA 코드 복사"]),
                G::ShieldCheck,
                Tool::Mfa,
            ));
        }
        #[cfg(not(feature = "daily"))]
        {
            list = list.child(caption(locale.text([
                "Authenticator saved",
                "Authentificateur enregistré",
                "인증 앱 등록됨",
            ])));
        }
    } else {
        list = list.child(tool_row(
            "daily-mfa",
            locale.text(["Enable Riot MFA", "Activer la MFA Riot", "Riot MFA 활성화"]),
            G::ShieldCheck,
            Tool::Mfa,
        ));
    }
    list.child(tool_row(
        "daily-manage-riot",
        locale.text(["Riot account", "Compte Riot", "Riot 계정"]),
        G::ExternalLink,
        Tool::Riot,
    ))
    .child(tool_row(
        "dev-web",
        locale.text(["Reconnect", "Reconnexion", "다시 연결"]),
        G::RefreshCw,
        Tool::Reconnect,
    ))
    .child(tool_row(
        "daily-remove",
        locale.text(REMOVE_LABEL),
        G::Trash2,
        Tool::Remove,
    ))
}

fn confirm_tool(locale: Locale, item: Tool) -> El {
    let label = locale.text([
        "Discard unsaved changes?",
        "Abandonner les modifications ?",
        "저장하지 않은 변경 사항을 버릴까요?",
    ]);
    let resume = locale.text(["Keep editing", "Continuer à modifier", "계속 편집"]);
    let discard = locale.text([
        "Discard and continue",
        "Abandonner et continuer",
        "버리고 계속",
    ]);
    col()
        .w_full()
        .gap(12.)
        .child(caption(label).role("alert").wrap())
        .child(
            muted_button("edit-resume", resume)
                .w_full()
                .fill(t::card())
                .on_press(|s: &mut ReadSurface| s.dev.confirm_tool = None),
        )
        .child(
            action("edit-discard", discard)
                .w_full()
                .h(36.)
                .child(copy(discard, 12., 600., t::valorant()))
                .on_press(move |s: &mut ReadSurface| tool(s, item, true)),
        )
}

fn open_picker(s: &mut ReadSurface, tx: &mut Tx) {
    if s.dev.dialog == Dialog::Pick {
        back_to_fields(s, tx);
        return;
    }
    let Some(i) = s.dev.index else { return };
    s.dev.dialog = Dialog::Pick;
    tx.focus_when_shown_in(ROOT, "dev-icon-filter", tx.focus_visible());
    if !waiting(s)
        && s.dispatcher.is_some()
        && collections::profile_current(s)
        && s.reader.dev_action(Action::RefreshIcons(i))
    {
        s.dispatch_if_bound();
    }
}

fn portrait(s: &ReadSurface, image: Option<&Image>) -> El {
    let label = s.locale.text(PORTRAIT);
    let mut button = action("dev-avatar", label)
        .help(label)
        .size(84., 104.)
        .px(0.)
        .clip_rounded(10.)
        .radius(10.)
        .fill(t::body())
        .border(1., t::edge())
        .hover_border(t::accent())
        .focus_ring(2., 2., t::accent())
        .on_press(open_picker);
    if let Some(pic) = image {
        button = button.pixels_fit(pic.pixels(), SurfaceFit::Fill);
    } else {
        button = button.child(icon(G::UserRound, 36., t::secondary()));
    }
    button.child(
        el().absolute(4., 4.)
            .size(26., 26.)
            .center()
            .radius(7.)
            .fill(Color::srgba(0x121318ee))
            .border(1., t::edge())
            .child(rune::icon(&PORTRAIT_GLYPH, 18.).color(t::primary()))
            .inert()
            .a11y_hidden(),
    )
}

fn preview(s: &ReadSurface, card: &AccountCard, active: bool) -> El {
    let image = match (s.dev.equipped, s.dev.icon) {
        (Some(game), _) => card
            .equipped_for(game)
            .and_then(|id| s.portraits.equipped(id)),
        (_, Some(choice)) => choice.or(card.automatic).and_then(|id| s.portraits.get(id)),
        _ => s.portraits.account(card),
    };
    let name = match s.dev.alias.text.trim() {
        "" => card
            .riot
            .as_deref()
            .and_then(|id| id.split_once('#'))
            .map(|(name, _)| name)
            .unwrap_or_else(|| s.locale.text(["Riot account", "Compte Riot", "Riot 계정"])),
        value => value,
    };
    let mut info = col().min_w(0.).grow(1.).gap(4.).child(
        copy(name, 15., 650., t::primary())
            .key("profile-preview-name")
            .truncate_fade()
            .help(name.to_owned()),
    );
    if let Some(riot) = &card.riot {
        info = info.child(
            copy(riot, 11., 450., t::secondary())
                .truncate_fade()
                .help(riot.clone()),
        );
    }
    for rank in card.ranks.iter().filter(|rank| rank.tier > 0) {
        let Some(n) = MARKS.iter().position(|&game| game == rank.game) else {
            continue;
        };
        let label = watchlist_view::rank_label(
            s.locale,
            &crate::product_watchlist::Rank {
                rating: None,
                leaderboard: None,
                ..*rank
            },
        );
        info = info.child(
            row()
                .w_full()
                .center_y()
                .gap(6.)
                .role("group")
                .label(format!("{} {label}", GAMES[n].1))
                .child(artwork(s.portraits.mark(rank.game), 13., GAMES[n].0))
                .child(
                    copy(label, 11., 500., t::primary())
                        .min_w(0.)
                        .truncate_fade(),
                ),
        );
    }
    let groups = collections::profile_summary(s);
    if !groups.is_empty() {
        info = info.child(
            row()
                .w_full()
                .gap(6.)
                .center_y()
                .child(icon(G::Folder, 13., t::secondary()))
                .child(
                    copy(&groups, 11., 450., t::primary())
                        .min_w(0.)
                        .truncate_fade()
                        .help(groups),
                ),
        );
    }
    let tile = row()
        .key("account-editor-preview")
        .w_full()
        .min_h(132.)
        .px(14.)
        .py(12.)
        .gap(12.)
        .center_y()
        .child(portrait(s, image))
        .child(info);
    account_cards_view::library_chrome(tile, image, active)
}

fn sidebar(s: &ReadSurface, card: &AccountCard, active: bool) -> El {
    let mut tile = preview(s, card, active);
    if s.dev.confirm_tool.is_some() {
        tile = tile.inert();
    }
    col()
        .w(294.)
        .h_full()
        .fill(t::surface())
        .px(18.)
        .py(22.)
        .gap(18.)
        .child(tile)
        .child(rule())
        .child(match s.dev.confirm_tool {
            Some(item) => confirm_tool(s.locale, item),
            None => tools(s.locale, card.authenticator_available),
        })
}

fn favorite_games(s: &ReadSurface) -> El {
    let l = s.locale;
    let title = l.text(["Favorite game", "Jeu favori", "선호 게임"]);
    let labels = [
        l.text(["Global default", "Par défaut", "기본 설정"]),
        GAMES[0].1,
        GAMES[1].1,
        GAMES[2].1,
        l.text(["Ask every time", "Demander à chaque fois", "매번 묻기"]),
    ];
    let context = match (s.dev.favorite, s.reader.dev_game()) {
        (0, Some(game)) => format!("{} ({})", labels[0], GAMES[game_slot(game)].0),
        (n, _) => labels[n].to_owned(),
    };
    let mut rail = row().w_full().gap(8.).role("radiogroup").label(title);
    for (n, label) in labels.into_iter().enumerate() {
        let chosen = s.dev.favorite == n;
        let mark = match n {
            0 => icon(G::Globe, 18., t::primary()),
            4 => icon(G::CircleHelp, 18., t::primary()),
            _ => artwork(s.portraits.mark(MARKS[n - 1]), 20., GAMES[n - 1].0),
        };
        let mut btn = action_chrome()
            .key(format!("dev-fav-{n}"))
            .role("radio")
            .label(label)
            .help(label)
            .checked(chosen)
            .h(44.)
            .w(0.)
            .grow(1.)
            .min_w(0.)
            .px(0.)
            .radius(10.)
            .fill(if chosen {
                Color::srgb(0x303034)
            } else {
                Color::srgb(0x202125)
            })
            .hover_fill(Color::srgb(0x292a2f))
            .hover_border(t::secondary())
            .border(1., if chosen { t::accent() } else { t::edge() })
            .focus_ring(2., 2., t::accent())
            .child(mark)
            .on_press(move |s: &mut ReadSurface| s.dev.favorite = n);
        if chosen {
            btn = btn.child(
                el().absolute(50., -3.)
                    .size(14., 14.)
                    .radius(7.)
                    .center()
                    .fill(t::accent())
                    .child(icon(G::Check, 11., t::body()))
                    .inert()
                    .a11y_hidden(),
            );
        }
        rail = rail.child(btn);
    }
    col()
        .w_full()
        .gap(8.)
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .gap(8.)
                .child(caption(title))
                .child(
                    copy(context.clone(), 11., 450., t::secondary())
                        .min_w(0.)
                        .truncate_fade()
                        .help(context),
                ),
        )
        .child(rail)
}

fn fields(s: &ReadSurface) -> El {
    let label = s.locale.text(ALIAS);
    let hint = s
        .locale
        .text(["Use Riot name", "Nom Riot par défaut", "Riot 이름 사용"]);
    let entry = crate::native_account_grid::find_account(&s.dev.alias, "dev-alias", label, hint)
        .w_full()
        .h(40.)
        .radius(10.)
        .fill(t::surface())
        .max_len(64)
        .on_edit(|s: &mut ReadSurface| &mut s.dev.alias)
        .on_submit(|s: &mut ReadSurface, _: &mut Tx| save(s));
    col()
        .key("account-editor-fields")
        .w_full()
        .gap(20.)
        .child(col().w_full().gap(8.).child(caption(label)).child(entry))
        .child(favorite_games(s))
        .child(collections::profile_fields(s))
}

fn choose_art(s: &mut ReadSurface, tx: &mut Tx, choice: PortraitAppearance) {
    match choice {
        PortraitAppearance::Equipped(game) => {
            s.dev.icon = None;
            s.dev.equipped = Some(game);
        }
        PortraitAppearance::Catalogue(id) => {
            s.dev.icon = Some(Some(id));
            s.dev.equipped = None;
        }
        PortraitAppearance::Automatic => {
            s.dev.icon = Some(None);
            s.dev.equipped = None;
        }
        PortraitAppearance::Unknown => return,
    }
    back_to_fields(s, tx);
}

fn sources(s: &ReadSurface, card: &AccountCard, current: PortraitAppearance) -> El {
    let l = s.locale;
    let mut rail = row().w_full().gap(8.);
    for (key, label, choice) in [
        ("dev-auto", l.text(AUTOMATIC), PortraitAppearance::Automatic),
        (
            "dev-equipped-val",
            l.text(["VALORANT card", "Carte VALORANT", "발로란트 카드"]),
            PortraitAppearance::Equipped(Game::Valorant),
        ),
        (
            "dev-equipped-lol",
            l.text(["League icon", "Icône League", "리그 아이콘"]),
            PortraitAppearance::Equipped(Game::League),
        ),
    ] {
        let (image, available) = if let PortraitAppearance::Equipped(game) = choice {
            let art = card.equipped_for(game);
            (
                picture(art.and_then(|id| s.portraits.equipped(id)), 24.),
                art.is_some(),
            )
        } else {
            (icon(G::Sparkles, 22., t::primary()), true)
        };
        let chosen = choice == current;
        let mut btn = action(key, label)
            .w(0.)
            .min_w(0.)
            .grow(1.)
            .px(2.)
            .h(60.)
            .checked(chosen)
            .aria_disabled(!available)
            .focusable(available)
            .border(1., if chosen { t::accent() } else { t::edge() })
            .fill(Color::srgb(0x202125))
            .hover_fill(t::muted())
            .child(
                col().gap(4.).items_center().min_w(0.).child(image).child(
                    copy(
                        label,
                        11.,
                        500.,
                        if available {
                            t::primary()
                        } else {
                            t::secondary()
                        },
                    )
                    .truncate_fade(),
                ),
            );
        if available {
            btn = btn
                .help(label)
                .on_press(move |s: &mut ReadSurface, tx: &mut Tx| choose_art(s, tx, choice));
        } else {
            btn = btn.help(if waiting(s) {
                l.text([
                    "Refreshing game art",
                    "Actualisation en cours",
                    "이미지 새로 고침 중",
                ])
            } else {
                l.text([
                    "Sign in to this game to load its equipped portrait",
                    "Connectez ce compte en jeu pour récupérer le portrait équipé",
                    "게임에 로그인하면 장착한 초상화를 불러옵니다",
                ])
            });
        }
        rail = rail.child(btn);
    }
    rail
}

fn picker(s: &ReadSurface, card: &AccountCard) -> El {
    let l = s.locale;
    let current = selected(s, card);
    let ids = s.dev.matches();
    let pages = ids.len().div_ceil(super::PORTRAITS_PER_PAGE);
    let page = if s.dev.page < pages { s.dev.page } else { 0 };
    let back = l.text(["Back", "Retour", "뒤로"]);
    let search = l.text([
        "Search agents and champions",
        "Rechercher un agent ou un champion",
        "요원 및 챔피언 검색",
    ]);
    let mut pane = col()
        .key("profile-portrait-picker")
        .w_full()
        .gap(10.)
        .child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .child(caption(l.text([
                    "Game art",
                    "Portrait de jeu",
                    "게임 초상화",
                ])))
                .child(
                    action("dev-picker-close", back)
                        .h(28.)
                        .px(6.)
                        .gap(6.)
                        .fill(Color::TRANSPARENT)
                        .child(icon(G::ArrowLeft, 15., t::primary()))
                        .child(caption(back))
                        .on_press(back_to_fields),
                ),
        )
        .child(sources(s, card, current))
        .child(
            crate::native_account_grid::find_account(
                &s.dev.filter,
                "dev-icon-filter",
                search,
                search,
            )
            .w_full()
            .fill(t::surface())
            .radius(10.)
            .max_len(40)
            .on_edit(|s: &mut ReadSurface| {
                s.dev.page = 0;
                &mut s.dev.filter
            }),
        );
    if let Some(matches) = ids.chunks(super::PORTRAITS_PER_PAGE).nth(page) {
        let mut grid = col().w_full().gap(8.);
        for line in matches.chunks(6) {
            let mut cells = row().w_full().gap(8.).justify_center();
            for &id in line {
                let name = l.text(id.entry().names);
                let choice = PortraitAppearance::Catalogue(id);
                let chosen = choice == current;
                cells = cells.child(
                    action_chrome()
                        .key(format!("dev-icon-{}", id.entry().id))
                        .label(name)
                        .help(name)
                        .checked(chosen)
                        .size(52., 52.)
                        .px(0.)
                        .radius(11.)
                        .border(1., if chosen { t::primary() } else { t::edge() })
                        .hover_border(t::secondary())
                        .focus_ring(2., 2., t::accent())
                        .child(avatar(s, Some(id), 48.))
                        .on_press(move |s: &mut ReadSurface, tx: &mut Tx| {
                            choose_art(s, tx, choice)
                        }),
                );
            }
            grid = grid.child(cells);
        }
        pane = pane.child(grid);
    } else {
        pane = pane.child(caption(l.text([
            "No results",
            "Aucun résultat",
            "검색 결과 없음",
        ])));
    }
    if pages > 1 {
        let mut pager = row().w_full().center_y().justify_center().gap(14.);
        if page > 0 {
            pager = pager.child(
                compact(
                    "dev-prev",
                    l.text(["Previous", "Précédent", "이전"]),
                    G::ChevronLeft,
                )
                .on_press(move |s: &mut ReadSurface| s.dev.page = page - 1),
            );
        }
        pager = pager.child(copy(
            format!("{} / {}", page + 1, pages),
            12.,
            500.,
            t::secondary(),
        ));
        if page + 1 < pages {
            pager = pager.child(
                compact(
                    "dev-next",
                    l.text(["Next", "Suivant", "다음"]),
                    G::ChevronRight,
                )
                .on_press(move |s: &mut ReadSurface| s.dev.page = page + 1),
            );
        }
        pane = pane.child(pager);
    }
    pane
}

fn footer(s: &ReadSurface) -> El {
    let l = s.locale;
    let busy = waiting(s);
    let label = if s.dev.profile_save == SaveState::Pending {
        l.text(["Saving…", "Enregistrement…", "저장 중…"])
    } else {
        l.text(["Save changes", "Enregistrer", "변경 사항 저장"])
    };
    let mut bar = row()
        .key("account-editor-footer")
        .w_full()
        .h(64.)
        .min_h(64.)
        .gap(12.)
        .px(22.)
        .center_y()
        .fill(t::surface());
    if s.dev.profile_save == SaveState::Failed {
        let error = l.text([
            "Couldn’t save changes. Check the fields and try again.",
            "Enregistrement impossible. Vérifiez les champs et réessayez.",
            "저장하지 못했습니다. 입력한 내용을 확인하고 다시 시도하세요.",
        ]);
        bar = bar.child(
            copy(error, 12., 500., t::valorant())
                .key("profile-save-error")
                .min_w(0.)
                .role("alert")
                .wrap(),
        );
    }
    let mut primary = action("dev-save", label)
        .h(36.)
        .radius(9.)
        .px(16.)
        .aria_disabled(busy)
        .focusable(!busy)
        .fill(if busy { t::muted() } else { t::accent() })
        .hover_fill(if busy { t::muted() } else { t::primary() })
        .child(copy(label, 12., 600., t::selected_foreground(!busy)));
    if !busy {
        primary = primary.on_press(save)
    }
    bar.child(el().grow(1.))
        .child(muted_button("dev-cancel", l.text(CANCEL)).on_press(cancel))
        .child(primary)
}

pub(super) fn view(s: &ReadSurface, card: &AccountCard, active: bool) -> El {
    let picking = s.dev.dialog == Dialog::Pick;
    let height = if picking || collections::profile_expanded(s) {
        588.
    } else {
        512.
    };
    let title = s.locale.text(TITLE);
    let close = s.locale.text(["Close", "Fermer", "닫기"]);
    let mut head = row()
        .w_full()
        .px(22.)
        .h(58.)
        .min_h(58.)
        .center_y()
        .justify_between()
        .child(
            copy(title, 16., 650., t::primary())
                .key("account-editor-heading")
                .role("heading")
                .level(2),
        )
        .child(
            action("dev-back", close)
                .help(close)
                .size(34., 34.)
                .px(0.)
                .fill(Color::TRANSPARENT)
                .child(icon(G::X, 17., t::secondary()))
                .on_press(cancel),
        );
    let mut pane = col()
        .min_w(0.)
        .grow(1.)
        .h_full()
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(col().w_full().px(24.).py(22.).child(if picking {
            picker(s, card)
        } else {
            fields(s)
        }));
    let mut foot = footer(s);
    if s.dev.confirm_tool.is_some() {
        head = head.inert();
        pane = pane.inert();
        foot = foot.inert();
    }
    let mut content = row()
        .w_full()
        .min_h(0.)
        .grow(1.)
        .child(sidebar(s, card, active))
        .child(el().w(1.).h_full().fill(t::edge()).a11y_hidden())
        .child(pane);
    if s.dev.profile_save == SaveState::Pending {
        head = head.inert();
        content = content.inert();
        foot = foot.inert();
    }
    let dialog = col()
        .key("account-editor")
        .role("dialog")
        .label(title)
        .modal_tx(false, escape)
        .w_full()
        .max_w(704.)
        .h(height)
        .min_h(0.)
        .fill(t::card())
        .border(1., t::edge())
        .clip_rounded(18.)
        .radius(18.)
        .shadow(16., 40., Color::srgba(0x00000088))
        .transition(super::arrival())
        .child(head)
        .child(rule())
        .child(content)
        .child(rule())
        .child(foot);
    col()
        .key("account-editor-layer")
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .px(16.)
        .py(16.)
        .center()
        .fill(Color::srgba(0x0000009e))
        .child(dialog)
}
