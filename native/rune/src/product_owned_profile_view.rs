//! The real owned-account heading uses the accepted snapshot and selected
//! history scope, not the demo's identity, ranking, or account actions.
use super::{BACK, Locale, ReadSurface, account_name, history_view, readiness, watchlist_view};
use crate::{
    native_account_grid as grid,
    native_lucide::{Glyph as Lucide,icon as lucide},
    native_profile_visuals::{Glyph as ProfileGlyph, glyph},
    native_shell_glyphs::{Glyph as ShellGlyph, icon},
    native_ui::{action, panel},
    product_account_card::AccountCard,
    product_bridge::{AccountReadiness, ActivitySummary, MatchGame},
    product_reader::Intent,
    theme as t,
};
use rune::{Color, El, SurfaceFit, Tx, col, el, row, text, tok::TextStyle};

fn copy(value: impl Into<String>, size: f32, weight: f32, secondary: bool) -> El {
    text(value.into())
        .font(TextStyle::new(size, weight).family(crate::native_ui::WORKSPACE_BODY))
        .color(if secondary {
            t::secondary()
        } else {
            t::primary()
        })
}

fn back(label: &'static str) -> El {
    action(BACK, label)
        .size(34., 34.)
        .px(0.)
        .radius(10.)
        .fill(t::surface())
        .child(lucide(Lucide::ArrowLeft,18.,t::primary()))
        .on_press(|s: &mut ReadSurface, tx: &mut Tx| s.perform(tx, Intent::Back))
}

fn identity(
    s: &ReadSurface,
    index: usize,
    card: Option<&AccountCard>,
    state: Option<AccountReadiness>,
    active: bool,
) -> El {
    let l = s.locale;
    let name = card
        .and_then(AccountCard::title)
        .map(str::to_owned)
        .unwrap_or_else(|| account_name(l, index));
    #[cfg(feature="dev-vault")]
    let name = if s.reader.aliases() {
        super::private_account_name(l, index)
    } else if s.reader.is_dev_read_only() {
        card.and_then(|c| c.riot.clone()).unwrap_or(name)
    } else {name};
    let mut image = el()
        .size(48., 48.)
        .radius(12.)
        .clip_rounded(12.)
        .fill(t::card())
        .center()
        .shrink_by(0.);
    if let Some(portrait) = card
        .and_then(|card|s.portraits.account(card))
    {
        image = image.pixels_fit(portrait.pixels(), SurfaceFit::Fit);
    } else {
        image = image.child(icon(ShellGlyph::User, 24., t::secondary()));
    }
    image = image.key("product-owned-profile-portrait").a11y_hidden();
    let mut line = row().w_full().min_w(0.).gap(6.).center_y().child(
        copy(name, 22., 700., false)
            .key("product-owned-profile-title")
            .role("heading")
            .level(1)
            .truncate_fade(),
    );
    if card.is_some_and(|card| card.authenticator_available) {
        line = line.child(
            el().size(20., 20.)
                .shrink_by(0.)
                .role("image")
                .label(l.text([
                    "Authenticator configured",
                    "Authentificateur configuré",
                    "\u{C778}\u{C99D}\u{AE30} \u{C124}\u{C815}",
                ]))
                .child(icon(ShellGlyph::Shield, 20., Color::srgb(0x55ff3f))),
        );
    }
    let mut status = row().w_full().min_w(0.).gap(8.).center_y();
    if active {
        status = status
            .child(
                el().size(6., 6.)
                    .radius(3.)
                    .fill(Color::srgb(0x8ab7a0))
                    .a11y_hidden(),
            )
            .child(copy(
                l.text([
                    "Active account",
                    "Compte actif",
                    "\u{D65C}\u{C131} \u{ACC4}\u{C815}",
                ]),
                11.,
                450.,
                true,
            ));
    }
    #[cfg(feature="dev-vault")]
    let dev = s.reader.is_dev_read_only();
    #[cfg(not(feature="dev-vault"))]
    let dev = false;
    #[cfg(feature="dev-vault")]
    if dev && !s.reader.aliases() && let Some(c) = card {
        if let Some(region)=&c.region {status=status.child(copy(region,11.,600.,true));}
        if let Some(level)=c.level {
            let label=l.text(["Level","Niv.","레벨"]);
            status=status.child(copy(format!("{label} {level}"),11.,500.,true));
        }
        if let Some(alias)=&c.alias {status=status.child(copy(alias,11.,500.,true).truncate_fade());}
    }
    if !dev && let Some(label) = state.and_then(|state| readiness(l, state)) {
        status = status.child(copy(label, 11., 450., true).truncate_fade());
    } else if !dev && !active {
        status = status.child(copy(
            l.text([
                "Account status unavailable",
                "État du compte indisponible",
                "\u{ACC4}\u{C815} \u{C0C1}\u{D0DC} \u{C5C6}\u{C74C}",
            ]),
            11.,
            450.,
            true,
        ));
    }
    row()
        .grow(1.)
        .min_w(0.)
        .gap(12.)
        .center_y()
        .child(image)
        .child(col().grow(1.).min_w(0.).gap(5.).child(line).child(status))
}

fn rank_strip(
    s: &ReadSurface,
    card: Option<&AccountCard>,
    selected: Option<MatchGame>,
    width: f32,
) -> El {
    let l = s.locale;
    let mut rail = row()
        .key("product-owned-profile-ranks")
        .role("group")
        .label(l.text([
            "Known ranks",
            "Classements connus",
            "\u{D655}\u{C778}\u{B41C} \u{C21C}\u{C704}",
        ]))
        .w_full()
        .min_w(0.)
        .h(66.)
        .px(if width < 600. { 12. } else { 24. })
        .gap(if width < 600. { 6. } else { 16. })
        .center_y();
    let mut ranks = card
        .into_iter()
        .flat_map(|card| card.ranks.iter().enumerate())
        .filter(|(_, r)| selected.is_none_or(|game| r.game == game))
        .peekable();
    if ranks.peek().is_none() {
        let empty = l.text([
            "No rank data available",
            "Aucun classement disponible",
            "\u{C21C}\u{C704} \u{C815}\u{BCF4} \u{C5C6}\u{C74C}",
        ]);
        let message = selected
            .map(|game| format!("{} · {empty}", watchlist_view::game_title(game)))
            .unwrap_or_else(|| empty.to_owned());
        return rail
            .child(copy(message, 12., 500., true).key("product-owned-profile-rank-unavailable"));
    }
    for (visible_i, (i, rank)) in ranks.enumerate() {
        let game = watchlist_view::game_title(rank.game);
        let label = watchlist_view::rank_label(l, rank);
        if visible_i > 0 {
            rail = rail.child(
                el().size(1., 48.)
                    .fill(t::edge())
                    .a11y_hidden()
                    .shrink_by(0.),
            );
        }
        let unit = if rank.game == MatchGame::Valorant {
            "RR"
        } else {
            "LP"
        };
        // Missing points are not zero. No progress bar: current queue tier
        // and point requirements are not part of this receipt.
        let tier = l.text(crate::product_watchlist::TIERS[rank.tier]);
        let title = rank
            .division
            .map(|division| format!("{tier} {division}"))
            .unwrap_or_else(|| tier.to_owned());
        let mut rank_copy = col().min_w(0.).grow(1.).gap(4.);
        if selected.is_some() {
            rank_copy = rank_copy.child(copy(game, 13., 650., false).truncate_fade());
        }
        rank_copy = rank_copy.child(copy(title, 12., 600., false).truncate_fade());
        if let Some(rating) = rank.rating {
            rank_copy =
                rank_copy.child(copy(format!("{rating} {unit}"), 12., 650., false).truncate_fade());
        } else if let Some(position) = rank.leaderboard {
            rank_copy = rank_copy.child(copy(format!("#{position}"), 12., 650., false));
        }
        let mark = grid::artwork(
            s.portraits.mark(rank.game),
            if width < 600. { 16. } else { 22. },
            game,
        )
        .a11y_hidden();
        let emblem = grid::artwork(
            s.portraits.rank(*rank),
            if width < 600. { 32. } else { 46. },
            "–",
        )
        .a11y_hidden();
        rail = rail.child(
            row()
                .key(format!("product-owned-profile-rank-{i}"))
                .role("group")
                .label(format!("{game} · {label}"))
                .help(format!("{game} · {label}"))
                .min_w(0.)
                .grow(1.)
                .max_w(210.)
                .center_y()
                .gap(if width < 600. { 4. } else { 7. })
                .child(mark)
                .child(emblem)
                .child(rank_copy),
        );
    }
    rail
}

fn metric(label: &'static str, count: usize, mark: ProfileGlyph) -> El {
    row()
        .grow(1.)
        .min_w(0.)
        .gap(6.)
        .center_y()
        .role("group")
        .label(format!("{label}: {count}"))
        .child(glyph(mark, 15., t::secondary()))
        .child(copy(count.to_string(), 13., 650., false))
        .child(copy(label, 11., 450., true).min_w(0.).truncate_fade())
}

fn summary(l: Locale, value: ActivitySummary, selected: Option<MatchGame>, width: f32) -> El {
    let label = l.text([
        "Recorded activity",
        "Activité enregistrée",
        "\u{AE30}\u{B85D}\u{B41C} \u{D65C}\u{B3D9}",
    ]);
    let metric_row = || row().w_full().min_w(0.).gap(12.).center_y();
    let first = metric_row()
        .child(metric(
            l.text([
                "Recorded matches",
                "Parties enregistrées",
                "\u{AE30}\u{B85D}\u{B41C} \u{ACBD}\u{AE30}",
            ]),
            value.matches,
            ProfileGlyph::History,
        ))
        .child(metric(
            l.text([
                "Connection days",
                "Jours de connexion",
                "\u{C811}\u{C18D} \u{C77C}\u{C218}",
            ]),
            value.connection_days,
            ProfileGlyph::Calendar,
        ));
    let second = metric_row()
        .child(metric(
            l.text([
                "Observed identities",
                "Identités observées",
                "\u{AD00}\u{CE21}\u{B41C} \u{C544}\u{C774}\u{B514}",
            ]),
            value.identity_observations,
            ProfileGlyph::User,
        ))
        .child(metric(
            l.text([
                "Rank observations",
                "Relevés de rang",
                "\u{C21C}\u{C704} \u{AD00}\u{CE21}",
            ]),
            value.rank_observations,
            ProfileGlyph::Rank,
        ));
    let mut base = col()
        .key("product-owned-profile-activity")
        .role("group")
        .label(label)
        .w_full()
        .min_w(0.)
        .px(if width < 600. { 12. } else { 24. })
        .py(6.)
        .gap(8.);
    if selected.is_some() {
        // Counts are whole-account observations, not game-specific stats.
        base = base.child(
            copy(
                l.text([
                    "All games: recorded account activity",
                    "Tous les jeux : activité du compte enregistrée",
                    "\u{BAA8}\u{B4E0} \u{AC8C}\u{C784} \u{ACC4}\u{C815} \u{AE30}\u{B85D}",
                ]),
                11.,
                600.,
                true,
            )
            .key("product-owned-profile-activity-scope"),
        );
    }
    if width < 760. {
        base.child(first).child(second)
    } else {
        base.child(
            row()
                .gap(12.)
                .w_full()
                .child(first.grow(1.).flex_basis(0.))
                .child(second.grow(1.).flex_basis(0.)),
        )
    }
}

pub(super) fn view(s: &ReadSurface, width: f32, back_label: &'static str) -> El {
    let l = s.locale;
    let filter = s.reader.history_filter();
    let selected = filter.and_then(history_view::selected_game);
    let heading = |content: El, appearance: bool| {
        let header = row()
            .key("product-owned-profile-header")
            .w_full()
            .h(80.)
            .px(if width < 600. { 12. } else { 24. })
            .gap(12.)
            .center_y()
            .child(back(back_label))
            .child(content);
        if appearance {
            #[cfg(feature="dev-vault")]
            if s.reader.is_dev_read_only() {
                let disabled = s.reader.loading() || s.reader.dev_busy();
                let edit = l.text(["Edit profile", "Modifier le compte", "프로필 편집"]);
                let refresh = l.text(["Refresh this account", "Actualiser ce compte", "이 계정 새로고침"]);
                let mut sync = action("profile-refresh", refresh).size(34.,34.).px(0.)
                    .aria_disabled(disabled).focusable(!disabled).help(refresh)
                    .child(lucide(Lucide::RefreshCw,16.,if disabled {t::secondary()} else {t::primary()}));
                if !disabled {
                    sync = sync.on_press(|s: &mut ReadSurface| {
                        if let Some(i) = s.reader.focused_account() {
                            s.send_dev(crate::product_bridge::dev::Action::RefreshAccount(i));
                        }
                    });
                }
                return header.child(sync).child(action(super::appearance_view::ENTRY,edit)
                    .help(edit).size(34.,34.).px(0.)
                    .aria_disabled(s.reader.loading() || s.reader.dev_busy())
                    .child(lucide(Lucide::Pencil,16.,t::primary()))
                    .on_press(|s:&mut ReadSurface|{
                        if let Some(i)=s.reader.focused_account(){super::dev_panel::edit(s,i);}
                    }));
            }
            header.child(super::appearance_view::entry(l, s.reader.loading(), width))
        } else {
            header
        }
    };
    let base = || {
        panel()
            .key("product-owned-profile")
            .role("region")
            .label(l.text([
                "Account details",
                "Détails du compte",
                "\u{ACC4}\u{C815} \u{C0C1}\u{C138}",
            ]))
            .fill(t::surface())
            .radius(18.)
            .w_full()
    };
    #[cfg(feature="dev-vault")]
    let hero = s.reader.is_dev_read_only() && selected.is_some() && s.reader.history_selection_count().unwrap_or(0)>0;
    #[cfg(not(feature="dev-vault"))]
    let hero = false;
    let mut section = s
        .reader
        .with_focused_account_card(|index, card, state, active| {
            let header=heading(identity(s, index, card, state, active),card.is_some());
            #[cfg(feature="dev-vault")]
            let header=if s.reader.is_dev_read_only() && card.is_some() && width>=610. {
                header.child(super::dev_panel::profile_action(s,index,active))
            } else {header};
            #[cfg(feature="daily")]
            let header=if s.reader.is_dev_read_only() && card.is_some() && !s.reader.aliases() {
                header.child(super::dev_panel::more(s.locale, index))
            } else {header};
            let section=base().child(header);
            if hero {section} else {
                section.child(el().w_full().h(1.).fill(t::edge()).a11y_hidden())
                    .child(rank_strip(s, card, selected, width))
            }
        })
        .unwrap_or_else(|| {
            base().child(heading(
                copy(
                    l.text([
                        "Account details unavailable",
                        "Détails du compte indisponibles",
                        "\u{ACC4}\u{C815} \u{C815}\u{BCF4} \u{C5C6}\u{C74C}",
                    ]),
                    18.,
                    650.,
                    true,
                ),
                false,
            ))
        });
    #[cfg(feature="dev-vault")]
    let show_summary = !s.reader.is_dev_read_only();
    #[cfg(not(feature="dev-vault"))]
    let show_summary = true;
    if show_summary && let Some(activity) = s.reader.history_activity_summary() {
        section = section
            .child(el().w_full().h(1.).fill(t::edge()).a11y_hidden())
            .child(summary(l, activity, selected, width));
    }
    if let Some(filter) = filter {
        section = section
            .child(el().w_full().h(1.).fill(t::edge()).a11y_hidden())
            .child(history_view::history_filters(
                l,
                filter,
                s.reader.loading(),
                width,
            ));
    }
    section
}
