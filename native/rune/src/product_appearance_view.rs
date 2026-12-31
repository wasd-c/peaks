//! Read-only appearance card, deliberately not a mutation presenter. The
//! existing bridge setter requires an icon replacement for any preference
//! write; installed product lacks an authorized compare-and-swap capability.
use super::{Locale, ROOT, ReadSurface, watchlist_view};
use crate::{
    native_portrait_catalog::Game as PortraitGame,
    native_shell_glyphs::{Glyph, icon},
    native_lucide::{Glyph as Lucide, icon as lucide},
    native_ui::action,
    product_account_card::{
        AccountCard, FavoriteAppearance, NicknameAppearance, PortraitAppearance,
    },
    product_reader::Page,
    theme as t,
};
use rune::{Color, El, SurfaceFit, Tx, col, el, row, text, tok::TextStyle};

pub(super) const ENTRY: &str = "product-account-appearance-open";
const CLOSE: &str = "product-account-appearance-close";
fn title(l: Locale) -> &'static str {
    l.text([
        "Account appearance",
        "Apparence du compte",
        "\u{ACC4}\u{C815} \u{BAA8}\u{C591}",
    ])
}
fn copy(value: impl Into<String>, size: f32, weight: f32, dim: bool) -> El {
    text(value.into())
        .font(TextStyle::new(size, weight).family(crate::native_ui::WORKSPACE_BODY))
        .color(if dim { t::secondary() } else { t::primary() })
}
fn available(s: &ReadSurface) -> bool {
    s.transport_available
        && s.reader.page() == Page::History
        && !s.reader.loading()
        && s.reader
            .with_focused_account_card(|_, card, _, _| card.is_some())
            == Some(true)
}
fn open(s: &mut ReadSurface, tx: &mut Tx) {
    if !available(s)
        || s.account_appearance_open
        || s.release_notes_open
        || s.recap_open
        || s.share_open
    {
        return;
    }
    s.palette.clear();
    #[cfg(feature="dev-vault")]
    if s.reader.is_dev_read_only() {
        if let Some(i)=s.reader.focused_account(){ super::dev_panel::edit(s,i); }
        return;
    }
    s.account_appearance_open = true;
    tx.focus_when_shown_in(ROOT, CLOSE, tx.focus_visible());
}
fn close(s: &mut ReadSurface, tx: &mut Tx) {
    s.account_appearance_open = false;
    if available(s) {
        tx.focus_when_shown_in(ROOT, ENTRY, tx.focus_visible());
    }
}
// Caller already holds the receipt while building account identity. Never
// reacquire the gate in this render helper; the event checks it afresh.
pub(super) fn entry(l: Locale, pending: bool, width: f32) -> El {
    let label = title(l);
    let mut button = action(ENTRY, label)
        .h(34.)
        .radius(10.)
        .px(if width < 600. { 8. } else { 12. })
        .gap(6.)
        .aria_disabled(pending)
        .border(1., t::edge())
        .fill(t::card())
        .child(icon(Glyph::Status, 18., t::primary()));
    if width >= 600. {
        button = button.child(copy(label, 12., 600., false));
    }
    button.on_press(open)
}
fn label_field(key: &'static str, label: &'static str, value: impl Into<String>) -> El {
    let value = value.into();
    col()
        .key(key)
        .role("group")
        .label(format!("{label}: {value}"))
        .w_full()
        .gap(8.)
        .child(copy(label, 12., 600., true).a11y_hidden())
        .child(
            row()
                .w_full()
                .h(36.)
                .px(10.)
                .center_y()
                .radius(12.)
                .fill(t::card())
                .border(1., t::edge())
                .child(copy(value, 13., 500., false).w_full().truncate_fade()),
        )
}
fn portrait_game(game: PortraitGame) -> &'static str {
    match game {
        PortraitGame::Valorant => "VALORANT",
        PortraitGame::League => "League of Legends",
    }
}
fn modal(s: &ReadSurface, card: &AccountCard) -> El {
    let l = s.locale;
    let lang = match l {
        Locale::En => 0,
        Locale::Fr => 1,
        Locale::Ko => 2,
    };
    let unknown = l.text([
        "Unavailable",
        "Indisponible",
        "\u{C815}\u{BCF4} \u{C5C6}\u{C74C}",
    ]);
    let nick = match card.appearance.nickname {
        NicknameAppearance::None => l.text([
            "No nickname",
            "Aucun surnom",
            "\u{BCC4}\u{BA85} \u{C5C6}\u{C74C}",
        ]),
        NicknameAppearance::Saved => card.title().unwrap_or(unknown),
        NicknameAppearance::Unknown => unknown,
    };
    let favor = match card.appearance.favorite {
        FavoriteAppearance::Global => l.text([
            "Use global preference",
            "Utiliser le réglage global",
            "\u{C804}\u{CCB4} \u{C124}\u{C815} \u{C0AC}\u{C6A9}",
        ]),
        FavoriteAppearance::Ask => l.text([
            "Ask each time",
            "Demander à chaque fois",
            "\u{B9E4}\u{BC88} \u{BB3B}\u{AE30}",
        ]),
        FavoriteAppearance::Game(game) => watchlist_view::game_title(game),
        FavoriteAppearance::Unknown => unknown,
    };
    let portrait = match card.appearance.portrait {
        PortraitAppearance::Automatic => l
            .text(["Automatic", "Automatique", "\u{C790}\u{B3D9}"])
            .to_owned(),
        PortraitAppearance::Catalogue(id) => format!(
            "{} · {}",
            id.entry().names[lang],
            portrait_game(id.entry().game)
        ),
        PortraitAppearance::Equipped(game) => format!(
            "{} · {}",
            l.text([
                "Equipped icon",
                "Icône équipée",
                "\u{C7A5}\u{CC29} \u{C544}\u{C774}\u{CF58}"
            ]),
            portrait_game(game)
        ),
        PortraitAppearance::Unknown => unknown.to_owned(),
    };
    let mut art = el()
        .size(96., 96.)
        .radius(16.)
        .clip_rounded(16.)
        .fill(t::card())
        .center();
    if let Some(image) = card.portrait.and_then(|id| s.portraits.get(id)) {
        art = art.pixels_fit(image.pixels(), SurfaceFit::Fit);
    } else {
        art = art.child(icon(Glyph::User, 39., t::secondary()));
    }
    let close_label = l.text(["Close", "Fermer", "\u{B2EB}\u{AE30}"]);
    let header = row()
        .w_full()
        .h(36.)
        .px(16.)
        .center_y()
        .justify_between()
        .child(copy(title(l), 15., 650., false).role("heading").level(2))
        .child(
            action(CLOSE, close_label)
                .size(34., 34.)
                .px(0.)
                .fill(Color::TRANSPARENT)
                .child(lucide(Lucide::X,16.,t::primary()))
                .on_press(close),
        );
    let fields=col().w_full().px(20.).py(12.).gap(16.)
        .child(col().w_full().items_center().gap(12.).child(art.a11y_hidden()).child(copy(card.title().unwrap_or(unknown),13.,650.,false).truncate_fade()))
        .child(label_field("product-appearance-portrait",l.text(["Portrait","Portrait","\u{CD08}\u{C0C1}"]),portrait))
        .child(label_field("product-appearance-nickname",l.text(["Nickname","Surnom","\u{BCC4}\u{BA85}"]),nick))
        .child(label_field("product-appearance-favorite",l.text(["Favorite game","Jeu favori","\u{C120}\u{D638} \u{AC8C}\u{C784}"]),favor))
        .child(copy(l.text(["Read-only. Changes and saving are not supported in this native build.","Lecture seule. La modification et l'enregistrement ne sont pas disponibles dans cette version native.","\u{C77D}\u{AE30} \u{C804}\u{C6A9}. \u{D604}\u{C7AC} \u{BC84}\u{C804}\u{C5D0}\u{C11C}\u{B294} \u{BCC0}\u{ACBD}\u{D560} \u{C218} \u{C5C6}\u{C2B5}\u{B2C8}\u{B2E4}."]),12.,500.,true)
            .w_full().wrap().key("product-appearance-read-only").role("status"));
    let footer = col()
        .w_full()
        .px(20.)
        .py(16.)
        .gap(8.)
        .child(el().w_full().h(1.).fill(t::edge()))
        .child(
            row()
                .w_full()
                .h(34.)
                .radius(12.)
                .center()
                .fill(t::muted())
                .role("button")
                .key("product-appearance-save-unavailable")
                .label(l.text([
                    "Save unavailable",
                    "Enregistrement indisponible",
                    "\u{C800}\u{C7A5} \u{BD88}\u{AC00}\u{B2A5}",
                ]))
                .aria_disabled(true)
                .child(copy(
                    l.text([
                        "Save unavailable",
                        "Enregistrement indisponible",
                        "\u{C800}\u{C7A5} \u{BD88}\u{AC00}\u{B2A5}",
                    ]),
                    13.,
                    550.,
                    true,
                )),
        );
    let dialog = col()
        .key("product-account-appearance")
        .role("dialog")
        .label(title(l))
        .w_full()
        .max_w(384.)
        .max_h(582.)
        .min_h(0.)
        .px(21.)
        .pt(24.)
        .pb(16.)
        .radius(40.)
        .clip_rounded(40.)
        .fill(Color::srgb(0x141517))
        .border(1., Color::srgb(0x656460))
        .modal_tx(false, close)
        .shadow(24., 52., Color::srgba(0x00000099))
        .child(header)
        .child(
            col()
                .min_h(0.)
                .scroll(rune::ScrollSpec {
                    stick_bottom: false,
                })
                .child(fields),
        )
        .child(footer);
    col()
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .center()
        .px(12.)
        .py(12.)
        .fill(Color::srgba(0x00000080))
        .child(dialog)
}
pub(super) fn overlay(s: &ReadSurface) -> Option<El> {
    if !s.account_appearance_open
        || !s.transport_available
        || s.reader.page() != Page::History
        || s.reader.loading()
    {
        return None;
    }
    s.reader
        .with_focused_account_card(|_, card, _, _| card.map(|card| modal(s, card)))
        .flatten()
}
