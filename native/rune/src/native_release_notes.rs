//! Shared visual renderer for Rune release notes and the Electron archive.
//! The host supplies whether these are a historical view and the close
//! callback. This module never fetches, updates or acknowledges a release.

use crate::{
    native_lucide::{Glyph, icon as lucide},
    native_ui::{WORKSPACE_BODY, selected_action, workspace_heading},
    theme as t,
};
use rune::tok::TextStyle;
use rune::{Color, El, Icon, Tx, col, el, icon, row, text};

pub const VERSION: &str = "0.7.4";
#[cfg(feature = "daily")]
pub fn daily_version() -> &'static str {
    include_str!("../../../packaging/rune.version").trim()
}
pub const RELEASE_NOTES: [&str; 3] = ["Release notes", "Notes de version", "릴리스 노트"];
const PROJECT_URL: &str = "https://github.com/wasd-c/peaks";
const STAR: Copy = Copy([
    "Star Peaks on GitHub",
    "Donner une étoile sur GitHub",
    "GitHub에서 Peaks에 별 주기",
]);

#[derive(Clone, Copy)]
struct Copy([&'static str; 3]);

impl Copy {
    fn at(self, language: usize) -> &'static str {
        self.0.get(language).copied().unwrap_or(self.0[0])
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Category {
    Added,
    Fixed,
    Changed,
}

impl Category {
    fn heading(self) -> Copy {
        match self {
            Self::Added => Copy(["New features", "Nouveautés", "새 기능"]),
            Self::Fixed => Copy(["Bug fixes", "Corrections", "버그 수정"]),
            Self::Changed => Copy(["Changes", "Changements", "변경 사항"]),
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Added => "reference-note-added",
            Self::Fixed => "reference-note-fixed",
            Self::Changed => "reference-note-changed",
        }
    }

    fn icon(self) -> &'static Icon {
        match self {
            Self::Added => &PLUS,
            Self::Fixed => &WRENCH,
            Self::Changed => &ARROW,
        }
    }
}

struct Section {
    category: Category,
    lines: &'static [Copy],
}

struct Bundle {
    summary: Copy,
    sections: [Section; 3],
}

#[cfg(feature = "daily")]
const RUNE: Bundle = Bundle {
    summary: Copy([
        "Switch accounts, launch games and follow matches in the native Windows app.",
        "Change de compte, lance tes jeux et suis tes parties dans l’application Windows native.",
        "Windows 네이티브 앱에서 계정을 전환하고 게임을 실행하며 경기를 확인하세요.",
    ]),
    sections: [
        Section {
            category: Category::Added,
            lines: &[
                Copy([
                    "Set Windows graphics preferences once per game. Peaks checks them again when you return.",
                    "Règle le GPU Windows une fois par jeu. Peaks vérifie à nouveau tes préférences à ton retour.",
                    "게임마다 Windows 그래픽 설정을 한 번만 적용하면 Peaks가 다시 확인합니다.",
                ]),
                Copy([
                    "Inspect TFT spells, traits and items by hovering a champion.",
                    "Survole un champion TFT pour voir son sort, ses types et ses objets.",
                    "TFT 챔피언에 마우스를 올려 스킬, 특성 및 아이템을 확인하세요.",
                ]),
                Copy([
                    "Press Ctrl+K to find an account, open a page or lock Peaks.",
                    "Appuie sur Ctrl+K pour trouver un compte, ouvrir une page ou verrouiller Peaks.",
                    "Ctrl+K로 계정을 검색하고 페이지를 열거나 Peaks를 잠글 수 있습니다.",
                ]),
                Copy([
                    "Choose portraits, cards or the carousel in Accounts. Peaks remembers your view.",
                    "Choisis la grille, les cartes ou le carrousel dans Comptes. Peaks garde ton choix.",
                    "계정에서 격자, 카드, 캐러셀 중 하나를 선택하면 다음 실행 시에도 유지됩니다.",
                ]),
                Copy([
                    "Use the gamepad to choose what happens at sign-in. The game icon launches your favorite.",
                    "La manette règle le lancement à la connexion. L’icône du jeu lance ton favori.",
                    "게임패드로 로그인 시 동작을 설정하고 게임 아이콘으로 즐겨찾는 게임을 실행하세요.",
                ]),
            ],
        },
        Section {
            category: Category::Fixed,
            lines: &[
                Copy([
                    "Closing a match recap returns you to the page you were on. Choose Full report to see the details.",
                    "Fermer le récapitulatif te ramène à ta page. Choisis Rapport complet pour voir les détails.",
                    "경기 요약을 닫으면 원래 페이지로 돌아갑니다. 자세한 내용은 전체 보고서를 선택하세요.",
                ]),
                Copy([
                    "Current match clears old scores when a game ends or updates stop.",
                    "Partie en cours efface les anciens scores en fin de partie ou si les mises à jour s’interrompent.",
                    "경기가 끝나거나 업데이트가 중단되면 현재 경기의 이전 점수를 지웁니다.",
                ]),
            ],
        },
        Section {
            category: Category::Changed,
            lines: &[Copy([
                "Select a player on the VALORANT scoreboard to compare this match with recent averages.",
                "Sélectionne un joueur du tableau de VALORANT pour comparer sa partie aux moyennes récentes.",
                "발로란트 점수판에서 플레이어를 선택해 현재 경기와 최근 평균을 비교하세요.",
            ])],
        },
    ],
};

const BUNDLE: Bundle = Bundle {
    summary: Copy([
        "Set up Riot MFA from Peaks and launch your game when Riot Client finishes updating it.",
        "Configurez l’authentification multifacteur Riot depuis Peaks et lancez votre jeu dès que le client Riot a terminé sa mise à jour.",
        "Peaks에서 라이엇 다중 인증을 설정하고 라이엇 클라이언트가 업데이트를 완료하면 게임을 실행하세요.",
    ]),
    sections: [
        Section {
            category: Category::Added,
            lines: &[
                Copy([
                    "Start Riot MFA setup from your account and finish after any required verification in Riot’s browser window.",
                    "Lancez la configuration de l’authentification multifacteur depuis votre compte, puis suivez les vérifications demandées dans la fenêtre Riot.",
                    "계정에서 라이엇 다중 인증 설정을 시작하고 라이엇 브라우저 창에서 필요한 인증을 완료하세요.",
                ]),
                Copy([
                    "Use your equipped League profile icon or VALORANT player card for your Peaks account.",
                    "Utilisez l’icône de profil League ou la carte de joueur VALORANT que vous avez équipée pour votre compte Peaks.",
                    "League에서 장착한 프로필 아이콘이나 VALORANT 플레이어 카드를 Peaks 계정에 사용하세요.",
                ]),
                Copy([
                    "Choose whether Peaks opens at sign-in and starts minimized.",
                    "Choisissez si Peaks s’ouvre à l’ouverture de votre session et s’il démarre en arrière-plan.",
                    "로그인할 때 Peaks를 실행할지, 최소화 상태로 시작할지 선택하세요.",
                ]),
            ],
        },
        Section {
            category: Category::Fixed,
            lines: &[
                Copy([
                    "Recover QR sign-in when Riot Client restarts.",
                    "Reprenez la connexion par QR code si le client Riot redémarre.",
                    "라이엇 클라이언트가 재시작되면 QR 로그인을 재개합니다.",
                ]),
                Copy([
                    "Wait for Riot Client to finish updating your selected game, then launch it automatically.",
                    "Peaks attend la fin de la mise à jour du jeu sélectionné dans le client Riot, puis le lance automatiquement.",
                    "라이엇 클라이언트가 선택한 게임의 업데이트를 마치면 자동으로 실행합니다.",
                ]),
            ],
        },
        Section {
            category: Category::Changed,
            lines: &[Copy([
                "Add accounts in the browser when Riot Client is signed out, and connect local accounts from the account picker.",
                "Ajoutez un compte dans le navigateur quand le client Riot est déconnecté et connectez vos comptes locaux depuis le sélecteur.",
                "라이엇 클라이언트에서 로그아웃한 상태에서는 브라우저에서 계정을 추가하고, 계정 선택 화면에서 로컬 계정을 연결하세요.",
            ])],
        },
    ],
};

const TITLE: Copy = Copy(["What’s new", "Nouveautés", "새로운 소식"]);
const SUMMARY: Copy = Copy(["Summary", "Résumé", "요약"]);
const CLOSE: Copy = Copy(["Close", "Fermer", "닫기"]);
const ACK: Copy = Copy(["Got it", "C’est noté", "확인"]);

static CROSS: Icon = Icon {
    name: "reference-notes-cross",
    view: 24.,
    body: r#"<path d="m6 6 12 12M18 6 6 18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"#,
};
static CHECK: Icon = Icon {
    name: "reference-notes-check",
    view: 24.,
    body: r#"<path d="m4 12 5 5 11-11" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
static PLUS: Icon = Icon {
    name: "reference-notes-plus",
    view: 24.,
    body: r#"<path d="M12 5v14M5 12h14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"#,
};
static WRENCH: Icon = Icon {
    name: "reference-notes-wrench",
    view: 24.,
    body: r#"<path d="M14.7 6.3a1 1 0 0 0 1.4 1.4l3.9-3.9a6 6 0 0 1-7.9 7.9l-7 7a2.1 2.1 0 1 1-3-3l7-7A6 6 0 0 1 17 2.8Z" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>"#,
};
static ARROW: Icon = Icon {
    name: "reference-notes-arrow",
    view: 24.,
    body: r#"<path d="M6 18 18 6M6 6h12v12" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

fn version_text(language: usize) -> String {
    if language == 2 {
        format!("버전 {VERSION}")
    } else {
        format!("Version {VERSION}")
    }
}

fn caption(value: impl Into<String>) -> El {
    text(value.into())
        .font(TextStyle::new(10., 440.))
        .color(t::secondary())
}

fn button(key: &'static str, label: &'static str) -> El {
    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .press_on_return()
        .focus_border(t::accent())
        .center()
}

fn reference_content(language: usize, ack_error: Option<&str>) -> El {
    let summary = col()
        .key("reference-notes-summary")
        .w_full()
        .min_h(106.)
        .px(20.)
        .py(18.)
        .gap(8.)
        .justify_center()
        .radius(18.)
        .fill(t::surface())
        .border(1., t::edge())
        .child(
            text(SUMMARY.at(language))
                .font(TextStyle::new(10., 650.))
                .color(t::primary()),
        )
        .child(
            text(BUNDLE.summary.at(language))
                .font(TextStyle::new(15., 650.).lh(21.))
                .color(t::primary())
                .wrap(),
        );
    let mut contents = col()
        .w_full()
        .gap(24.)
        .pl(24.)
        .pr(34.)
        .py(24.)
        .child(summary);
    for section in &BUNDLE.sections {
        let header = section.category.heading().at(language);
        let mut lines = col()
            .key(section.category.key())
            .w_full()
            .px(12.)
            .role("list")
            .label(header)
            .child(
                row()
                    .h(56.)
                    .gap(10.)
                    .center_y()
                    .child(
                        icon(section.category.icon(), 14.)
                            .color(t::primary())
                            .a11y_hidden(),
                    )
                    .child(
                        text(header)
                            .font(TextStyle::new(28., 700.).tracking(-0.65))
                            .color(t::primary())
                            .role("heading")
                            .level(2),
                    ),
            );
        for (i, copy) in section.lines.iter().enumerate() {
            if i != 0 {
                lines = lines.child(el().w_full().h(1.0).fill(t::edge().alpha(0.35)));
            }
            lines = lines.child(
                col()
                    .key(format!("{}-{i}", section.category.key()))
                    .w_full()
                    .min_h(82.)
                    .justify_center()
                    .py(10.)
                    .role("listitem")
                    .child(
                        text(copy.at(language))
                            .font(TextStyle::new(12., 500.).lh(18.))
                            .color(t::primary())
                            .wrap(),
                    ),
            );
        }
        contents = contents.child(lines);
    }
    if let Some(message) = ack_error {
        contents = contents.child(row().role("alert").child(caption(message).wrap()));
    }
    contents
}

/// Stable element keys supplied by each host for focus and automation.
#[derive(Clone, Copy)]
pub struct Keys {
    pub dismiss: &'static str,
    pub done: &'static str,
    pub dialog: &'static str,
    pub overlay: &'static str,
    pub scroll: &'static str,
}

pub const PREVIEW_KEYS: Keys = Keys {
    dismiss: "preview-release-notes-dismiss",
    done: "preview-release-notes-close",
    dialog: "preview-release-notes-dialog",
    overlay: "preview-release-notes-overlay",
    scroll: "preview-release-notes-scroll",
};

pub const PRODUCT_KEYS: Keys = Keys {
    dismiss: "product-release-notes-dismiss",
    done: "product-release-notes-close",
    dialog: "product-release-notes-dialog",
    overlay: "product-release-notes-overlay",
    scroll: "product-release-notes-scroll",
};

/// Scrollable dialog reading area, shared by ordinary preview and source notes.
pub fn reading_area(language: usize, key: &'static str) -> El {
    col()
        .key(key)
        .label(Copy(RELEASE_NOTES).at(language))
        .focusable(true)
        .focus_border(t::accent())
        .min_h(0.)
        .w_full()
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
}

fn archive_content(language: usize, bundle: &Bundle) -> El {
    let mut contents = col().w_full().px(28.).pb(28.).gap(20.).child(
        text(bundle.summary.at(language))
            .key("reference-notes-summary")
            .font(TextStyle::new(15., 550.).family(WORKSPACE_BODY).lh(22.))
            .color(t::primary())
            .wrap(),
    );
    for section in &bundle.sections {
        let header = section.category.heading().at(language);
        let (glyph, tint) = match section.category {
            Category::Added => (Glyph::Sparkles, t::success()),
            Category::Fixed => (Glyph::CircleCheck, t::text_blue()),
            Category::Changed => (Glyph::RefreshCw, t::text_purple()),
        };
        let mut lines = col()
            .key(section.category.key())
            .role("list")
            .label(header)
            .grow(1.)
            .min_w(0.)
            .gap(12.);
        for (i, copy) in section.lines.iter().enumerate() {
            lines = lines.child(
                text(copy.at(language))
                    .key(format!("{}-{i}", section.category.key()))
                    .role("listitem")
                    .font(TextStyle::new(14., 450.).family(WORKSPACE_BODY).lh(20.))
                    .color(t::primary().alpha(0.84))
                    .wrap(),
            );
        }
        contents = contents.child(el().w_full().h(1.).fill(t::edge())).child(
            row()
                .w_full()
                .gap(16.)
                .child(
                    row()
                        .w(128.)
                        .h(20.)
                        .center_y()
                        .gap(8.)
                        .child(lucide(glyph, 16., tint))
                        .child(
                            text(header)
                                .font(TextStyle::new(14., 650.).family(WORKSPACE_BODY))
                                .color(tint)
                                .role("heading")
                                .level(2),
                        ),
                )
                .child(lines),
        );
    }
    contents
}

fn archive_header<S: 'static>(language: usize, keys: Keys, close: fn(&mut S, &mut Tx), version: String) -> El {
    let title = Copy(RELEASE_NOTES).at(language);
    let dismiss = button(keys.dismiss, CLOSE.at(language))
        .help(CLOSE.at(language))
        .help_keys(["Esc"])
        .size(32., 32.)
        .radius(8.)
        .hover_fill(t::muted())
        .child(lucide(Glyph::X, 18., t::secondary()))
        .on_press(close);
    row()
        .key("reference-notes-header")
        .w_full()
        .h(72.)
        .px(28.)
        .center_y()
        .gap(12.)
        .child(workspace_heading(title, 23., 650.).role("heading").level(1))
        .child(
            row()
                .center_y()
                .h(24.)
                .px(8.)
                .gap(6.)
                .radius(8.)
                .fill(t::muted())
                .child(lucide(Glyph::History, 14., t::secondary()))
                .child(
                    text(version)
                        .key("reference-notes-version")
                        .font(TextStyle::new(12., 500.).family(WORKSPACE_BODY))
                        .color(t::secondary()),
                ),
        )
        .child(el().grow(1.))
        .child(dismiss)
}

fn archive_footer<S: 'static>(language: usize, keys: Keys, close: fn(&mut S, &mut Tx)) -> El {
    let star = STAR.at(language);
    let link = button("product-release-notes-star", star)
        .href(PROJECT_URL)
        .help(PROJECT_URL)
        .h(36.)
        .px(12.)
        .gap(8.)
        .radius(10.)
        .border(1., t::gold_light().alpha(0.28))
        .fill(t::gold_light().alpha(0.07))
        .hover_fill(t::gold_light().alpha(0.14))
        .press_fill(t::gold_light().alpha(0.2))
        .child(lucide(Glyph::Star, 16., t::gold_light()))
        .child(
            text(star)
                .font(TextStyle::new(13., 600.).family(WORKSPACE_BODY))
                .color(t::gold_light())
                .a11y_hidden(),
        )
        .child(lucide(Glyph::ArrowUpRight, 14., t::gold_light()));
    let done = selected_action(keys.done, CLOSE.at(language), true)
        .h(36.)
        .px(20.)
        .radius(10.)
        .child(
            text(CLOSE.at(language))
                .font(TextStyle::new(13., 600.).family(WORKSPACE_BODY))
                .color(t::body())
                .a11y_hidden(),
        )
        .on_press(close);
    row()
        .key("reference-notes-footer")
        .w_full()
        .h(72.)
        .px(28.)
        .center_y()
        .fill(t::card())
        .child(link)
        .child(el().grow(1.))
        .child(done)
}

fn archive_dialog<S: 'static>(language: usize, keys: Keys, close: fn(&mut S, &mut Tx), bundle: &Bundle, version: String) -> El {
    col()
        .key(keys.dialog)
        .role("dialog")
        .label(Copy(RELEASE_NOTES).at(language))
        .w_full()
        .max_w(752.)
        .max_h_full()
        .min_h(0.)
        .shrink()
        .radius(20.)
        .clip_rounded(20.)
        .border(1., t::accent().alpha(0.16))
        .fill(t::surface())
        .modal_tx(false, close)
        .child(archive_header(language, keys, close, version))
        .child(
            reading_area(language, keys.scroll)
                .shrink()
                .scroll_edge_fade(16.)
                .scroll_margin(16.)
                .child(archive_content(language, bundle)),
        )
        .child(el().w_full().h(1.).fill(t::edge()))
        .child(archive_footer(language, keys, close))
}

#[cfg(feature = "daily")]
pub fn daily_overlay<S: 'static>(language: usize, close: fn(&mut S, &mut Tx)) -> El {
    let version = format!("Peaks Rune {}", daily_version());
    let modal = archive_dialog(language, PRODUCT_KEYS, close, &RUNE, version);
    backdrop(PRODUCT_KEYS, modal, t::body().alpha(0.65))
}

/// Keep the offline Electron comparison fixture separate from Rune's release.
pub fn overlay<S: 'static>(
    language: usize,
    ack_error: Option<&str>,
    keys: Keys,
    historical: bool,
    close: fn(&mut S, &mut Tx),
) -> El {
    let (modal, shade) = if historical {
        let version = match language {
            1 => format!("Archive Electron {VERSION}"),
            2 => format!("Electron {VERSION} 보관본"),
            _ => format!("Electron {VERSION} archive"),
        };
        (archive_dialog(language, keys, close, &BUNDLE, version), t::body().alpha(0.65))
    } else {
        (
            reference_dialog(language, ack_error, keys, close),
            Color::srgba(0x00000080),
        )
    };
    backdrop(keys, modal, shade)
}

fn backdrop(keys: Keys, modal: El, shade: Color) -> El {
    col()
        .key(keys.overlay)
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .center()
        .px(16.)
        .py(15.)
        .fill(shade)
        .child(modal)
}

fn reference_dialog<S: 'static>(
    language: usize,
    ack_error: Option<&str>,
    keys: Keys,
    close: fn(&mut S, &mut Tx),
) -> El {
    let title = TITLE.at(language);
    let version = version_text(language);
    let dismiss = button(keys.dismiss, CLOSE.at(language))
        .size(32., 32.)
        .radius(12.)
        .hover_fill(t::muted())
        .child(icon(&CROSS, 16.).color(t::primary()).a11y_hidden())
        .on_press(close);
    let acknowledge_button = button(keys.done, ACK.at(language))
        .h(34.)
        .px(16.)
        .gap(8.)
        .radius(13.)
        .fill(Color::srgb(0xccc8c2))
        .hover_fill(t::accent())
        .child(icon(&CHECK, 15.).color(t::body()).a11y_hidden())
        .child(
            text(ACK.at(language))
                .font(TextStyle::new(13., 470.))
                .color(t::body()),
        )
        .on_press(close);
    col()
        .key(keys.dialog)
        .role("dialog")
        .label(title)
        .w_full()
        .h_full()
        .max_w(672.)
        .max_h(816.)
        .px(24.)
        .py(24.)
        .radius(42.)
        .clip_rounded(42.)
        .border(1., Color::srgba(0xece8e174))
        .fill(Color::srgb(0x141517))
        .modal_tx(false, close)
        .child(
            row()
                .key("reference-notes-header")
                .w_full()
                .h(67.)
                .px(16.)
                .center_y()
                .child(
                    col()
                        .grow(1.)
                        .gap(1.)
                        .child(
                            text(title)
                                .font(TextStyle::new(14., 680.))
                                .color(t::primary())
                                .role("heading")
                                .level(1),
                        )
                        .child(caption(version).key("reference-notes-version")),
                )
                .child(dismiss),
        )
        .child(
            reading_area(language, keys.scroll)
                .grow(1.)
                .child(reference_content(language, ack_error)),
        )
        .child(el().w_full().h(1.).fill(t::edge()))
        .child(
            row()
                .key("reference-notes-footer")
                .w_full()
                .h(82.)
                .px(24.)
                .center_y()
                .justify_end()
                .fill(t::surface())
                .child(acknowledge_button),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn exact_reference_version_and_only_the_populated_sections() {
        let manifest: Value = serde_json::from_str(include_str!("../../../package.json")).unwrap();
        // The fixed Electron comparison archive keeps its original version.
        let native_version=include_str!("../../../packaging/rune.version").trim();
        assert_eq!(manifest["version"], native_version);
        #[cfg(feature="daily")]
        assert_eq!(daily_version(), native_version);
        assert_eq!(VERSION, "0.7.4");
        assert_eq!(version_text(1), "Version 0.7.4");
        assert_eq!(
            BUNDLE
                .sections
                .map(|section| (section.category, section.lines.len())),
            [
                (Category::Added, 3),
                (Category::Fixed, 2),
                (Category::Changed, 1)
            ]
        );
    }

    #[test]
    fn all_rendered_lines_are_the_current_offline_electron_bundle_and_locales() {
        let source = include_str!("../../../src/renderer/releaseNotes.ts");
        let fr: Value =
            serde_json::from_str(include_str!("../../../src/renderer/i18n/locales/fr.json"))
                .unwrap();
        let ko: Value =
            serde_json::from_str(include_str!("../../../src/renderer/i18n/locales/ko.json"))
                .unwrap();
        let copies = std::iter::once(&BUNDLE.summary).chain(
            BUNDLE
                .sections
                .iter()
                .flat_map(|section| section.lines.iter()),
        );
        let mut offset = 0;
        for copy in copies {
            let en = format!("'{}'", copy.at(0));
            offset += source[offset..]
                .find(&en)
                .expect("exact same bundled sequence")
                + en.len();
            assert_eq!(fr[copy.at(0)], copy.at(1));
            assert_eq!(ko[copy.at(0)], copy.at(2));
        }
        assert_eq!(fr[CLOSE.at(0)], CLOSE.at(1));
        assert_eq!(fr[ACK.at(0)], ACK.at(1));
        assert_eq!(TITLE.at(usize::MAX), TITLE.at(0));
    }
}
