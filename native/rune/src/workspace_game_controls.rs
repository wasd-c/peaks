//! Same split between the account's launch action and the global favorite
//! selector as Electron's WorkspaceBar.
use super::{Action, Dialog, G, GAMES, Locale, MARKS, Page, ReadSurface, favorite, game_slot};
use crate::{
    native_account_grid::artwork, native_lucide::icon, native_ui::action_chrome,
    product_bridge::LaunchPhase, product_game_preferences::LaunchMode, product_reader::Intent,
    theme as t,
};
use rune::{Color, El, Tx, col, el, row};

const MENU: &str = "workspace-favorite-menu";
const OPTIONS: [&str; 3] = ["favorite-valorant", "favorite-league", "favorite-tft"];

fn trigger(key: &'static str, label: impl Into<String>, enabled: bool) -> El {
    let name = label.into();
    action_chrome()
        .key(key)
        .label(name.clone())
        .help(name)
        .size(34., 34.)
        .px(0.)
        .radius(10.)
        .fill(Color::TRANSPARENT)
        .hover_fill(t::muted())
        .press_fill(t::card())
        .focus_ring(2., 2., t::accent())
        .focusable(enabled)
        .aria_disabled(!enabled)
}

fn mode_button(s: &ReadSurface, enabled: bool) -> El {
    let l = s.locale;
    let mode = s.reader.toolbar_mode();
    let (label, glyph, color, current, next) = match mode {
        Some(LaunchMode::Favorite) => (
            l.text([
                "Launch your favorite game when you use an account",
                "Lancer ton jeu favori à la connexion à un compte",
                "계정을 사용할 때 즐겨찾는 게임 실행",
            ]),
            G::Check,
            t::success(),
            "favorite",
            "ask",
        ),
        Some(LaunchMode::Ask) => (
            l.text([
                "Choose a game each time you use an account",
                "Choisir un jeu à chaque connexion à un compte",
                "계정을 사용할 때마다 게임 선택",
            ]),
            G::CircleHelp,
            t::primary(),
            "ask",
            "off",
        ),
        Some(LaunchMode::Off) => (
            l.text([
                "Do not launch a game when you use an account",
                "Ne pas lancer de jeu à la connexion à un compte",
                "계정을 사용할 때 게임을 실행하지 않음",
            ]),
            G::X,
            t::valorant(),
            "off",
            "favorite",
        ),
        None => (
            l.text([
                "Launch mode unavailable",
                "Mode de lancement indisponible",
                "실행 모드 사용 불가",
            ]),
            G::CircleHelp,
            t::secondary(),
            "unavailable",
            "",
        ),
    };
    let enabled = enabled && mode.is_some();
    let tint = if mode == Some(LaunchMode::Off) {
        t::secondary()
    } else {
        t::primary()
    };
    let button = trigger("workspace-launch-mode", label, enabled)
        .child(icon(G::Gamepad2, 18., tint))
        .child(
            row()
                .key(format!("mode-badge-{current}"))
                .absolute(17., 17.)
                .size(14., 14.)
                .radius(7.)
                .fill(t::body())
                .center()
                .child(icon(glyph, 12., color)),
        );
    if !enabled {
        return button;
    }
    button.on_press(move |s: &mut ReadSurface| {
        if !s.reader.dev_busy() && s.reader.toolbar_mode() == mode {
            s.send_dev(Action::Mode(next));
        }
    })
}

fn account_game(s: &ReadSurface) -> (Option<usize>, usize, bool) {
    let active = s.reader.dev_account(None);
    let account = active.as_ref().map(|(i, _, _)| *i);
    let choice = active.as_ref().map_or(0, |(_, card, _)| favorite(card));
    let global = s.reader.dev_game().map_or(0, game_slot);
    (
        account,
        if (1..=3).contains(&choice) {
            choice - 1
        } else {
            global
        },
        choice == 4,
    )
}

fn launch(s: &mut ReadSurface, tx: &mut Tx) {
    if s.reader.dev_busy()
        || s.reader.loading()
        || s.reader
            .game_launch_progress()
            .is_some_and(|p| p.phase == LaunchPhase::Waiting)
    {
        return;
    }
    let (index, game, ask) = account_game(s);
    if let Some(i) = index {
        if ask {
            s.dev.dialog = Dialog::ChooseActive;
            s.dev.index = Some(i);
            tx.focus_when_shown_in(super::super::ROOT, "dev-play-VALORANT", true);
        } else {
            s.send_dev(Action::LaunchActive(i, GAMES[game].1));
        }
    } else {
        for _ in 0..3 {
            if s.reader.page() == Page::Accounts {
                break;
            }
            s.perform(tx, Intent::Back);
        }
        tx.focus_when_shown_in(super::super::ROOT, "product-accounts-heading", false);
    }
}

fn split_button(s: &ReadSurface, enabled: bool) -> El {
    let l = s.locale;
    let (_, slot, ask) = account_game(s);
    let (short, game) = GAMES[slot];
    let label = if ask {
        l.text([
            "Choose a game to launch",
            "Choisir un jeu à lancer",
            "실행할 게임 선택",
        ])
        .to_owned()
    } else {
        match l {
            Locale::En => format!("Launch {game}"),
            Locale::Fr => format!("Lancer {game}"),
            Locale::Ko => format!("{game} 실행"),
        }
    };
    let launchable = enabled
        && s.reader
            .game_launch_progress()
            .is_none_or(|p| p.phase != LaunchPhase::Waiting);
    let mut play = trigger("workspace-launch", label, launchable).child(if ask {
        icon(G::CircleHelp, 20., t::primary())
    } else {
        artwork(s.portraits.mark(MARKS[slot]), 22., short)
    });
    if launchable {
        play = play.on_press(launch);
    }
    let name = l.text([
        "Choose global favorite game",
        "Choisir le jeu favori global",
        "기본 즐겨찾는 게임 선택",
    ]);
    let mut dropdown = trigger(MENU, name, enabled).child(icon(G::ChevronDown, 14., t::primary()));
    if enabled {
        dropdown = dropdown.on_press(|s: &mut ReadSurface, tx: &mut Tx| {
            if s.reader.dev_busy() || s.reader.loading() {
                return;
            }
            s.dev.dialog = Dialog::Favorite;
            let selected = s.reader.dev_game().map_or(0, game_slot);
            tx.focus_when_shown_in(super::super::ROOT, OPTIONS[selected], tx.focus_visible());
        });
    }
    row()
        .role("group")
        .label(l.text(["Favorite game", "Jeu favori", "즐겨찾는 게임"]))
        .center_y()
        .child(play)
        .child(el().w(1.).h(24.).fill(t::edge()))
        .child(dropdown)
}

pub(super) fn view(s: &ReadSurface, width: f32) -> El {
    let enabled = !s.reader.dev_busy() && !s.reader.loading();
    let mut group = row()
        .key("workspace-game-controls")
        .center_y()
        .gap(if width > 832. { 20. } else { 8. });
    if width >= 600. {
        let detected = s.reader.desktop().is_some_and(|d| d.riot_detected);
        let label = if detected {
            s.locale.text([
                "Riot Client detected",
                "Client Riot détecté",
                "라이엇 클라이언트 감지됨",
            ])
        } else {
            s.locale.text([
                "Riot Client offline",
                "Client Riot hors ligne",
                "라이엇 클라이언트 오프라인",
            ])
        };
        group = group.child(
            row()
                .key("workspace-riot-client")
                .role("img")
                .label(label)
                .help(label)
                .size(20., 20.)
                .center()
                .child(artwork(s.portraits.riot(), 20., "").opacity(if detected {
                    0.92
                } else {
                    0.45
                }))
                .child(
                    el().absolute(14., 18.)
                        .size(8., 8.)
                        .radius(4.)
                        .border(1., t::body())
                        .fill(if detected {
                            t::success()
                        } else {
                            t::secondary()
                        }),
                ),
        );
    }
    group
        .child(mode_button(s, enabled))
        .child(split_button(s, enabled))
}

fn dismiss(s: &mut ReadSurface, tx: &mut Tx) {
    s.dev.dismiss();
    tx.focus_when_shown_in(super::super::ROOT, MENU, tx.focus_visible());
}

pub(super) fn favorites(s: &ReadSurface) -> El {
    let l = s.locale;
    let selected = s.reader.dev_game().map(game_slot);
    let title = l.text([
        "Global favorite game",
        "Jeu favori global",
        "기본 즐겨찾는 게임",
    ]);
    let mut options = col()
        .key("workspace-favorites")
        .role("dialog")
        .label(title)
        .w(64.)
        .px(6.)
        .py(6.)
        .gap(4.)
        .radius(16.)
        .fill(t::surface())
        .border(1., t::edge())
        .modal_tx(true, dismiss);
    for (n, (short, game)) in GAMES.into_iter().enumerate() {
        let current = selected == Some(n);
        options = options.child(
            trigger(OPTIONS[n], game, true)
                .size(52., 44.)
                .role("radio")
                .checked(current)
                .fill(if current {
                    t::muted()
                } else {
                    Color::TRANSPARENT
                })
                .hover_fill(if current { t::card() } else { t::muted() })
                .child(artwork(s.portraits.mark(MARKS[n]), 24., short))
                .on_press(move |s: &mut ReadSurface, tx: &mut Tx| {
                    if !current {
                        s.send_dev(Action::DefaultGame(game));
                    }
                    dismiss(s, tx);
                }),
        );
    }
    let (x, y) = rune::memo::layout_with(MENU, |r| (r[0] + r[2] - 64., r[1] + r[3] + 4.))
        .unwrap_or((12., 68.));
    col()
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .child(options.absolute(x.max(0.), y))
}
