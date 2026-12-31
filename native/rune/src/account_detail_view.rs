//! Owned demo account workspace. Render-only composition over confirmed
//! activity and existing account commands; all user interaction stays in Shell.
use super::*;
use rune::Color;
use peaks_rune::native_lucide::{Glyph,icon};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Tab {
    #[default]
    Matches,
    Security,
}

fn compact(key: &'static str, label: &'static str, glyph: El) -> El {
    action(key, label)
        .size(34., 34.)
        .px(0.)
        .radius(10.)
        .fill(t::surface())
        .child(glyph)
}

fn heading(s: &Shell) -> El {
    let a = &s.accounts;
    let l = s.language;
    let entry = &ACCOUNTS[0];
    let account_action = if a.active == Some(0) {
        START[l]
    } else {
        USE[l]
    };
    let graphic = artwork(
        a.edit_flow
            .portrait(0)
            .or_else(|| a.art.portraits[0].as_ref()),
        48.,
        "R",
    )
    .clip_rounded(12.);
    let identity = col()
        .min_w(0.)
        .gap(6.)
        .child(
            row()
                .gap(6.)
                .items_center()
                .child(
                    text(a.identity(0, l))
                        .key("account-detail-identity")
                        .role("heading")
                        .level(1)
                        .font(rune::tok::TextStyle::new(22., 700.))
                        .color(t::primary()),
                )
                .child(el().size(20.,20.).role("image").label(
                    ["Authenticator configured","Authentificateur configuré","\u{C778}\u{C99D}\u{AE30} \u{C124}\u{C815}"][l]
                ).child(icon(Glyph::ShieldCheck,20.,Color::srgb(0x55ff3f)))) ,
        )
        .child(
            row()
                .gap(10.)
                .center_y()
                .child(el().size(6., 6.).radius(3.).fill(Color::srgb(0x7ca48e)))
                .child(subdued(format!(
                    "LoL/TFT: {}   {} {}",
                    entry.region, LEVEL[l], entry.level
                ))),
        );
    let back_label = ["All accounts", "Tous les comptes", "모든 계정"][l];
    row().key("account-detail-heading").w_full().h(80.).px(24.).gap(10.).center_y()
         .child(compact("accounts-back",back_label,icon(Glyph::ArrowLeft,18.,t::primary())).on_press(|s:&mut Shell|{s.accounts.close_context_menu();s.accounts.panel=Panel::Browse;}))
        .child(graphic).child(identity).child(el().grow(1.0))
        .child(compact("open-riot-profile",["Riot profile","Profil Riot","\u{B77C}\u{C774}\u{C5C7} \u{D504}\u{B85C}\u{D544}"][l],icon(Glyph::BarChart3,18.,t::primary()))
            .on_press(|s: &mut Shell, tx: &mut rune::Tx| {
                crate::preview_profile_shell::enter(s, tx, crate::Route::RiotProfile);
            }))
        .child(compact("account-detail-refresh",["Refresh demo history","Rafraîchir l'historique fictif","\u{C0C8}\u{B85C}\u{ACE0}\u{CE68}"][l],icon(Glyph::RefreshCw,18.,t::primary()))
            .disabled(matches!(s.account_phase,AccountPhase::Pending(job) if job.operation==Operation::Activity(ACCOUNTS[0].key)))
            .on_press(|s:&mut Shell|s.request_account(Operation::Activity(ACCOUNTS[0].key))))
        .child(row().gap(2.)
            .child(action("account-profile-action",account_action).h(34.).radius(13.).px(12.).fill(t::accent()).hover_fill(t::primary())
                   .child(row().center_y().gap(8.).child(icon(Glyph::Radio,16.,t::body())).child(text(account_action).font(type_::BODY).color(t::body())))
                   .on_press(|s:&mut Shell,tx:&mut rune::Tx|activate_account(s,0,tx)))
            .child(context_menu::trigger(s,0,true)))
}

fn ranks(s: &Shell) -> El {
    let l = s.language;
    let a = &s.accounts;
    let mut rail = row()
        .key("account-detail-ranks")
        .role("group")
        .label(["Ranks", "Classements", "랭크"][l])
        .w_full()
        .h(56.)
        .gap(20.)
        .center_y();
    for (g, (key, route, width)) in [
        ("open-league-profile", crate::Route::LeagueProfile, 136.),
        ("open-valorant-profile", crate::Route::ValorantProfile, 188.),
        ("open-tft-profile", crate::Route::TftProfile, 150.),
    ]
    .into_iter()
    .enumerate()
    {
        let Some(rank) = ACCOUNTS[0].ranks[g] else {
            continue;
        };
        if g > 0 {
            rail = rail.child(el().size(1., 48.).fill(t::edge()));
        }
        let mut points = col().gap(5.).child(text(rank.points).font(rune::tok::TextStyle::new(13.,600.)).color(t::primary()));
        if g == 1 {
            points = points.child(
                el().size(95., 3.)
                    .radius(2.)
                    .fill(t::muted())
                    .child(el().w_frac(0.74).h_full().radius(2.).fill(t::accent())),
            );
        }
        let label = format!(
            "{}, {} {}, {}",
            GAMES[g][l], rank.tier[l], rank.division, rank.points
        );
        let mut card = row()
            .key(key)
            .label(label)
            .role("button")
            .focusable(true)
            .press_on_return()
            .size(width, 48.)
            .center_y()
            .gap(6.)
            .radius(8.)
            .hover_fill(t::muted())
            .child(artwork(a.art.icons[g].as_ref(), 22., "").a11y_hidden())
            .child(artwork(a.art.badges[0][g].as_ref(), 47., "").a11y_hidden());
        if g != 1 {
            card = card.child(subdued(rank.division));
        }
        rail = rail.child(
            card.child(points)
                .on_press(move |s: &mut Shell, tx: &mut rune::Tx| {
                    crate::preview_profile_shell::enter(s, tx, route);
                }),
        );
    }
    rail
}

impl Tab {
    fn label(self, l: usize) -> &'static str {
        match self {
            Self::Matches => ["Matches", "Parties", "경기"][l],
            Self::Security => ["Security", "Sécurité", "보안"][l],
        }
    }
}

fn tabs(s: &Shell) -> El {
    let l = s.language;
    let current = s.accounts.detail_tab;
    let count = match &s.account_phase {
        AccountPhase::Ready(job, AccountResult::Activity { matches, .. })
            if job.operation == Operation::Activity(ACCOUNTS[0].key) =>
        {
            Some(*matches)
        }
        _ => None,
    };
    let mut rail = row()
        .key("account-detail-tabs")
        .role("group")
        .w_full()
        .h(44.)
        .gap(36.)
        .center_y();
    for (mode, key) in [(Tab::Matches,"account-detail-matches"),(Tab::Security,"account-detail-security")] {
        let selected=current==mode;
        let symbol=if mode==Tab::Matches { icon(Glyph::History,16.,t::primary()) }
            else {icon(Glyph::ShieldCheck,16.,t::primary())};
        let mut contents = row().gap(7.).center_y().child(symbol);
        if mode == Tab::Matches
            && let Some(n) = count
        {
            contents = contents.child(
                row()
                    .radius(11.)
                    .px(7.)
                    .h(19.)
                    .center()
                    .fill(t::muted())
                    .child(subdued(n.to_string())),
            );
        }
        rail = rail.child(
            col()
                .gap(4.)
                .justify_end()
                .child(
                    action(key, mode.label(l))
                        .h(30.)
                        .px(0.)
                        .checked(selected)
                        .fill(t::surface())
                        .child(contents)
                        .on_press(move |s: &mut Shell| s.accounts.detail_tab = mode),
                )
                .child(el().w_full().h(2.).fill(if selected {
                    t::accent()
                } else {
                    Color::TRANSPARENT
                })),
        );
    }
    rail.child(el().grow(1.))
        .child(row().center_y().gap(5.).child(icon(Glyph::RefreshCw,14.,t::secondary())).child(subdued(["Synthetic history", "Historique fictif", "가상 기록"][l]).role("status")))
}

fn security(s: &Shell) -> El {
    let l = s.language;
    col()
        .key("account-detail-protection")
        .w_full()
        .gap(10.)
        .child(body(["Riot session", "Session Riot", "라이엇 세션"][l]))
        .child(subdued(
            [
                "Reusable session simulated",
                "Session réutilisable simulée",
                "가상 로그인 세션",
            ][l],
        ))
        .child(body(AUTH[l]))
        .child(crate::preview_totp_flow::button(s, 0))
}

pub(super) fn view(s: &Shell) -> El {
    let content = match s.accounts.detail_tab {
        Tab::Matches => activity_note(s, 0),
        Tab::Security => security(s),
    };
    let line = || el().w_full().h(1.).fill(t::edge());
    col()
        .key("account-detail-owned")
        .w_full()
        .grow(1.)
        .min_h(0.)
        .child(heading(s))
        .child(line())
        .child(
            col()
                .key("account-profile-scroll")
                .w_full()
                .grow(1.)
                .min_h(0.)
                .scroll(rune::ScrollSpec {
                    stick_bottom: false,
                })
                .child(
                    col()
                        .w_full()
                        .pl(25.)
                        .pr(35.)
                        .pt(23.)
                        .pb(22.)
                        .gap(15.)
                        .child(ranks(s))
                        .child(line())
                        .child(tabs(s))
                        .child(col().w_full().gap(7.).child(line()).child(content)),
                ),
        )
}
