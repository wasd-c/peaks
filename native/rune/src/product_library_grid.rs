//! Compact cards for the unlocked native workspace. Keep the receipt indexes
//! when filtering so a button or drag always refers to the displayed account.
use super::super::{
    collections::{self, drag_source},
    dev_panel,
};
use super::*;
use crate::native_lucide::{Glyph as G, icon};
use crate::native_ui::{WORKSPACE_BODY, action_chrome};
use crate::product_watchlist::Rank;

#[path = "product_library_rank.rs"]
mod rank_style;

pub(super) const RANK_TIPS: &str = "library-rank-tips";
const GAP: f32 = 12.;
const TILE_HEIGHT: f32 = 158.;
const MIN_TILE: f32 = 320.;

/// Shared with the appearance editor. Sample the already available mip without
/// retaining pixels, requesting another decode or reading a file on the UI thread.
pub(crate) fn library_chrome(tile: El, image: Option<&Image>, active: bool) -> El {
    let tint = image
        .and_then(|image| {
            image.with_mip(0, |w, h, rgba| {
                let mut rgb = [0u32; 3];
                let mut count = 0;
                for y in 0..6 {
                    for x in 0..6 {
                        let offset =
                            (((y * 2 + 1) * h / 12 * w + (x * 2 + 1) * w / 12) * 4) as usize;
                        if rgba[offset + 3] < 128 {
                            continue;
                        }
                        for c in 0..3 {
                            rgb[c] += u32::from(rgba[offset + c]);
                        }
                        count += 1;
                    }
                }
                let [r, g, b] = rgb.map(|sum| sum / count.max(1) / 5);
                Color::srgb(0x151619 + (r << 16) + (g << 8) + b)
            })
        })
        .unwrap_or_else(t::muted);
    tile.radius(14.)
        .radial_gradient([0.06, 0.3], [220., 186.], [(0., tint), (1., t::card())])
        .border(
            1.,
            if active {
                Color::srgb(0x629a82)
            } else {
                t::edge()
            },
        )
}

fn portrait(
    s: &ReadSurface,
    index: usize,
    artwork: Option<&Image>,
    state: Option<AccountReadiness>,
    active: bool,
    width: f32,
    enabled: bool,
) -> El {
    let height = TILE_HEIGHT - 24.;
    let mut frame = el()
        .size(width, height)
        .shrink_by(0.)
        .clip_rounded(10.)
        .center()
        .fill(t::body());
    if let Some(image) = artwork {
        // Crop the narrow black frame embedded in square champion art.
        frame = frame.child(
            el().size(width + 12., height + 12.)
                .absolute(-6., -6.)
                .pixels_fit(image.pixels(), SurfaceFit::Fill)
                .inert(),
        );
    } else {
        frame = frame.child(el().size(22., 22.).shape(user_mark()).a11y_hidden());
    }
    if enabled {
        let busy = s.reader.dev_busy();
        let working = busy && s.dev.connecting(index);
        let (label, glyph) = if working {
            (
                s.locale.text(["Working…", "En cours…", "진행 중…"]),
                dev_panel::progress(index),
            )
        } else if active {
            (
                s.locale.text(["Launch", "Démarrer", "시작"]),
                icon(G::Play, 17., t::body()),
            )
        } else {
            let switch = Shape::new()
                .stroke_svg(
                    "M3 7h17m-4-4 4 4-4 4 M21 17H4m4-4-4 4 4 4",
                    1.8,
                    LineCap::Round,
                    t::body(),
                )
                .view_box(24., 24.);
            let label = if matches!(
                state,
                Some(AccountReadiness::LocalOnly | AccountReadiness::SignInRequired)
            ) {
                s.locale.text(["Connect", "Connecter", "연결"])
            } else {
                s.locale.text(["Switch", "Changer", "전환"])
            };
            (label, el().size(17., 17.).shape(switch).a11y_hidden())
        };
        let overlay = col()
            .key(format!("dev-connect-{index}"))
            .role("button")
            .label(label)
            .aria_disabled(busy)
            .focusable(true)
            .press_on_return()
            .focus_ring(2., -2., t::accent())
            .size(width, height)
            .absolute(0., 0.)
            .center()
            .gap(6.)
            .radius(10.)
            .fill(Color::srgba(0x07081096))
            .hover_fill(Color::srgba(0x08090ba6))
            .child(
                el().size(36., 36.)
                    .radius(11.)
                    .center()
                    .fill(t::primary())
                    .child(glyph),
            )
            .child(
                text(label)
                    .font(TextStyle::new(12., 650.).family(WORKSPACE_BODY))
                    .color(t::primary())
                    .text_shadow(0., 1., 3., Color::srgba(0x000000cc)),
            )
            .on_press(move |s: &mut ReadSurface| dev_panel::activate(s, index));
        frame = frame.child(if working {
            overlay
        } else {
            overlay.group_opacity(0., 1.)
        });
    }
    if state == Some(AccountReadiness::LocalOnly) {
        frame = frame.child(local_marker(s.locale, index).absolute(width - 28., 4.));
    }
    frame
}

fn actions(s: &ReadSurface, index: usize, active: bool) -> El {
    let l = s.locale;
    let mut rail = col()
        .w(32.)
        .shrink_by(0.)
        .gap(7.)
        .items_center()
        .group_opacity(0., 1.);
    let tool = |button: El| {
        button
            .size(32., 32.)
            .radius(8.)
            .fill(t::muted())
            .border(1., t::edge())
            .hover_fill(Color::srgb(0x383941))
            .focus_ring(2., 1., t::accent())
    };
    if !s.reader.aliases() {
        let edit = l.text(["Edit profile", "Modifier le profil", "프로필 편집"]);
        if let Some(button) = collections::membership_button(s, index) {
            rail = rail.child(tool(button));
        }
        rail = rail.child(tool(
            dev_panel::compact(format!("dev-manage-{index}"), edit, G::Pencil)
                .on_press(move |s: &mut ReadSurface| dev_panel::edit(s, index)),
        ));
        #[cfg(feature = "daily")]
        {
            return rail.child(tool(dev_panel::more(l, index)));
        }
    }
    // Sign-out lives under More except when that menu isn't available.
    if active {
        let label = l.text(["Sign out", "Se déconnecter", "로그아웃"]);
        rail = rail.child(tool(
            action_chrome()
                .key(format!("dev-signout-{index}"))
                .label(label)
                .help(label)
                .px(0.)
                .child(icon(G::LogOut, 16., t::valorant()))
                .on_press(move |s: &mut ReadSurface| dev_panel::logout(s, index)),
        ));
    }
    rail
}

fn rank_tip(s: &ReadSurface, anchor: &str, rank: Rank) -> El {
    let tint = rank_style::tint(rank);
    let mut line = row().gap(8.).center_y().child(
        text(rank_style::name(s.locale, rank))
            .font(TextStyle::new(16., 750.).family(WORKSPACE_BODY))
            .color(tint)
            .text_shadow(0., 0., 9., tint.alpha(0.22)),
    );
    if let Some(points) = rank.rating {
        let unit = if rank.game == MatchGame::Valorant {
            "RR"
        } else {
            "LP"
        };
        line = line.child(
            text(format!("{points} {unit}"))
                .font(TextStyle::new(11., 500.).family(WORKSPACE_BODY))
                .color(t::secondary()),
        );
    }
    row()
        .key("product-rank-tip")
        .anchored_fit(anchor, rune::Side::Bottom, rune::Align::Center, 5.)
        .anchored_round()
        .min_w(120.)
        .px(12.)
        .py(7.)
        .center_y()
        .gap(10.)
        .radius(11.)
        .border(1., t::edge().mix(tint, 0.13))
        .gradient(t::card().mix(tint, 0.025), t::card())
        .shadow(5., 16., Color::srgba(0x00000088))
        .inert()
        .a11y_hidden()
        .child(grid::artwork(s.portraits.mark(rank.game), 18., ""))
        .child(
            col()
                .gap(1.)
                .child(
                    text(watchlist_view::game_title(rank.game))
                        .font(TextStyle::new(11., 500.).family(WORKSPACE_BODY))
                        .color(Color::srgb(0xc7cad2)),
                )
                .child(line),
        )
}

fn game_column(s: &ReadSurface, index: usize, slot: usize, rank: Rank, width: f32) -> El {
    let key = format!("product-rank-{index}-{slot}");
    let target = (index, slot);
    let shown = s.dev.rank_tip == Some(target);
    let summary = watchlist_view::rank_label(s.locale, &rank);
    // The games use different amounts of transparent padding around each emblem.
    let side = match rank.game {
        MatchGame::League => 46.,
        MatchGame::Tft => 48.,
        MatchGame::Valorant if rank.tier == 8 => 39.,
        _ => 34.,
    } * (width / 49.).min(1.);
    let tint = rank_style::tint(rank);
    let mut badge = if let Some(image) = s.portraits.rank(rank) {
        grid::artwork(Some(image), side, "")
    } else {
        // Never invent a division for a partial rank or substitute another game's crest.
        icon(G::Medal, 22., t::secondary())
    };
    if shown {
        badge = badge.scale(1.07);
    }
    let mut column = col()
        .key(key.clone())
        .role("image")
        .label(format!(
            "{}, {summary}",
            watchlist_view::game_title(rank.game)
        ))
        .focusable(true)
        .focus_ring(1., 0., tint)
        .radius(8.)
        .size(width, 59.)
        .items_center()
        .gap(1.)
        .on_hover_change(move |s: &mut ReadSurface, over, _| {
            if over {
                s.dev.rank_tip = Some(target);
            } else if s.dev.rank_tip == Some(target) {
                s.dev.rank_tip = None;
            }
        })
        .hover_tracks_bounds()
        .on_focus_change(move |s: &mut ReadSurface, focused, tx| {
            if focused && tx.focus_visible() {
                s.dev.rank_tip = Some(target);
            } else if !focused && s.dev.rank_tip == Some(target) {
                s.dev.rank_tip = None;
            }
        })
        .child(
            grid::artwork(s.portraits.mark(rank.game), 13., ["LoL", "V", "TFT"][slot])
                .key(format!("product-game-mark-{index}-{slot}")),
        )
        .child(
            el().size(width, 45.).center().child(
                badge
                    .key(format!("product-rank-emblem-{index}-{slot}"))
                    .role("image")
                    .label(summary)
                    .shrink_by(0.),
            ),
        );
    if shown {
        column = column
            .on_escape(|s: &mut ReadSurface, _| s.dev.rank_tip = None)
            .portal(RANK_TIPS, rank_tip(s, &key, rank));
    }
    drag_source(s, index, column)
}

fn game_columns(s: &ReadSurface, index: usize, card: &AccountCard, width: f32) -> Option<El> {
    let mut columns = row().key(format!("product-ranks-{index}")).center_y();
    let mut has_rank = false;
    let column_width = ((width - 2.) / 3.).min(49.).floor();
    for (slot, game) in GAMES.into_iter().enumerate() {
        let Some(&rank) = card.ranks.iter().find(|r| r.game == game && r.tier != 0) else {
            continue;
        };
        if has_rank {
            columns = columns.child(el().size(1., 32.).fill(t::edge()).a11y_hidden());
        }
        columns = columns.child(game_column(s, index, slot, rank, column_width));
        has_rank = true;
    }
    has_rank.then_some(columns)
}

fn details(
    s: &ReadSurface,
    index: usize,
    card: Option<&AccountCard>,
    name: &str,
    active: bool,
    width: f32,
) -> El {
    let l = s.locale;
    let (display, tag) = if s.dev.hovered == Some(index) && !s.reader.aliases() {
        name.split_once('#')
            .map_or((name, None), |(n, t)| (n, Some(t)))
    } else {
        (name, None)
    };
    let mut heading = row()
        .key("account-card-name")
        .w_full()
        .min_w(0.)
        .center_y()
        .gap(5.)
        .child(
            text(display.to_owned())
                .font(TextStyle::new(16., 650.).family(WORKSPACE_BODY))
                .min_w(0.)
                .truncate()
                .color(t::primary()),
        );
    if let Some(tag) = tag {
        heading = heading.child(
            text(format!("#{tag}"))
                .font(TextStyle::new(11., 500.).family(WORKSPACE_BODY))
                .shrink_by(0.)
                .color(t::secondary()),
        );
    }
    for (enabled, glyph, label) in [
        (
            active,
            G::CircleCheck,
            l.text(["Active account", "Compte actif", "활성 계정"]),
        ),
        (
            card.is_some_and(|c| c.authenticator_available),
            G::ShieldCheck,
            l.text(["Authenticator", "Authentificateur", "인증기"]),
        ),
    ] {
        if enabled {
            heading = heading.child(
                el().size(15., 15.)
                    .shrink_by(0.)
                    .role("image")
                    .label(label)
                    .help(label)
                    .child(icon(glyph, 15., Color::srgb(0x89d7b6))),
            );
        }
    }
    let history = l.text(["View profile", "Voir le profil", "프로필 보기"]);
    let heading = grid::portrait_button(
        format!("product-account-{index}"),
        format!("{history}, {name}"),
    )
    .w_full()
    .h(24.)
    .center_y()
    .radius(5.)
    .focus_ring(1., 2., t::accent())
    .help(format!("{history} ({name})"))
    .child(heading)
    .on_press(move |s: &mut ReadSurface, tx: &mut Tx| s.perform(tx, Intent::OpenAccount(index)));
    let mut face = col()
        .key(format!("product-account-face-{index}"))
        .w(width)
        .min_w(0.)
        .h_full()
        .justify_center()
        .gap(8.)
        .child(drag_source(s, index, heading).cursor(rune::Cursor::Pointer));
    let Some(card) = card else {
        return face;
    };
    let columns = game_columns(s, index, card, width);
    let ranked = columns.is_some();
    if let Some(ranks) = columns {
        face = face.child(ranks);
    }
    if !s.reader.aliases()
        && let Some(label) = collections::membership_label(s, index)
    {
        let covered = s.dev.rank_tip.is_some_and(|(owner, _)| owner == index);
        face = face.child(
            row()
                .key(format!("product-account-membership-{index}"))
                .w_full()
                .min_w(0.)
                .h(18.)
                .center_y()
                .gap(6.)
                .layer_opacity(if covered { 0. } else { 1. })
                .help(label.clone())
                .child(icon(G::Folder, 14., t::secondary()))
                .child(
                    text(label)
                        .font(TextStyle::new(12., 400.).family(WORKSPACE_BODY))
                        .min_w(0.)
                        .truncate()
                        .color(t::secondary()),
                ),
        );
    } else if ranked {
        // Keep crests aligned across the row even for accounts with no collections.
        face = face.child(el().h(18.).a11y_hidden());
    }
    drag_source(s, index, face)
}

fn tile(
    s: &ReadSurface,
    index: usize,
    card: Option<&AccountCard>,
    state: Option<AccountReadiness>,
    active: bool,
    width: f32,
) -> El {
    let hovered = s.dev.hovered == Some(index);
    let mut name = title(s, index, card);
    if hovered && !s.reader.aliases() {
        if let Some(id) = card.and_then(|card| card.riot.as_ref()) {
            name.clone_from(id);
        }
    }
    let mut label = name.clone();
    if active {
        label.push_str(", ");
        label.push_str(
            s.locale
                .text(["Active account", "Compte actif", "활성 계정"]),
        );
    }
    if let Some(status) = state.and_then(|v| readiness(s.locale, v)) {
        label.push_str(", ");
        label.push_str(status);
    }
    let image = card.and_then(|card| s.portraits.account(card));
    let inner = width - 24.;
    let portrait_w = (inner * 0.34).round().min(144.);
    let details_w = inner - portrait_w - 13. - 6. - 32.;
    let fade = rune::Curve::tween(0.16, rune::Easing::EASE_IN_OUT);
    let mut tile = row()
        .key(format!("product-account-card-{index}"))
        .role("group")
        .label(label)
        .size(width, TILE_HEIGHT)
        .px(11.)
        .center_y()
        .hover_group()
        .hover_motion(fade, fade)
        .hover_border(if active {
            Color::srgb(0x89d7b6)
        } else {
            Color::srgb(0x71747f)
        })
        .on_hover_change(move |s: &mut ReadSurface, over, tx: &mut Tx| {
            if over {
                s.dev.hovered = Some(index);
            } else if s.dev.hovered == Some(index) {
                s.dev.hovered = None;
            }
            tx.animated();
        })
        .child(portrait(
            s,
            index,
            image,
            state,
            active,
            portrait_w,
            card.is_some(),
        ))
        .child(el().w(13.))
        .child(details(s, index, card, &name, active, details_w));
    if card.is_some() {
        tile = tile.child(el().grow(1.)).child(actions(s, index, active));
    }
    library_chrome(tile, image, active)
}

fn columns(width: f32) -> (usize, f32) {
    // The content panel has two 1px edges and 24px of padding on each side.
    let inner = (width - 50.).max(0.);
    let capacity = ((inner + GAP) / (MIN_TILE + GAP)).floor().clamp(1., 5.) as usize;
    (
        capacity,
        (inner - (capacity - 1) as f32 * GAP) / capacity as f32,
    )
}

pub(super) fn grid(
    s: &ReadSurface,
    page: El,
    width: f32,
    cards: &[Option<AccountCard>],
    badges: &[AccountReadiness],
    active: Option<usize>,
    indices: &[usize],
) -> El {
    let (capacity, tile_width) = columns(width);
    let mut page = page.pt(16.).pb(16.).gap(GAP);
    for (n, chunk) in indices.chunks(capacity).enumerate() {
        let mut group = row()
            .key(format!("product-account-grid-{n}"))
            .role("group")
            .label(
                s.locale
                    .text(["Your Riot accounts", "Tes comptes Riot", "내 Riot 계정"]),
            )
            .w_full()
            .h(TILE_HEIGHT)
            .gap(GAP);
        for &i in chunk {
            group = group.child(tile(
                s,
                i,
                cards[i].as_ref(),
                badges.get(i).copied(),
                active == Some(i),
                tile_width,
            ));
        }
        page = page.child(group);
    }
    page
}
