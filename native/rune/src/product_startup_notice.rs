//! Static startup refusal, outside the installed host. No data, port, profile,
//! preferences, updater or retry is constructed by this window.
use crate::{
    native_shell_glyphs::{Glyph, icon},
    native_ui::{action, body, subdued, workspace_brand, workspace_heading},
    product_read_view::Locale,
    theme as t,
};
use rune::{App, AppSpec, Cx, El, Tx, col, row};

const ROOT: &str = "startup-refusal";
const CLOSE: &str = "startup-refusal-close";
const SIZE: (f32, f32) = (600., 330.);

fn copy(l: Locale, labels: [&'static str; 3]) -> &'static str {
    labels[match l {
        Locale::En => 0,
        Locale::Fr => 1,
        Locale::Ko => 2,
    }]
}

fn view(locale: &Locale, _: &mut Cx<Locale>) -> El {
    let l = *locale;
    let title = copy(
        l,
        [
            "This build isn't enabled yet",
            "Cette version n'est pas encore activée",
            "이 빌드는 아직 활성화되지 않았습니다",
        ],
    );
    let detail = copy(
        l,
        [
            "The native product release has not been validated for normal use. No account or vault was opened.",
            "La version native n'a pas été validée pour une utilisation normale. Aucun compte ni coffre n'a été ouvert.",
            "네이티브 제품의 일반 사용이 아직 검증되지 않았습니다. 계정이나 보관함은 열리지 않았습니다.",
        ],
    );
    let next = copy(
        l,
        [
            "Continue using your existing Peaks version until the native release is ready.",
            "Continue d'utiliser ta version actuelle de Peaks en attendant la version native.",
            "네이티브 버전이 준비될 때까지 기존 Peaks 버전을 사용하세요.",
        ],
    );
    let close = copy(l, ["Close", "Fermer", "닫기"]);
    col()
        .key(ROOT)
        .role("region")
        .label(title)
        .w_full()
        .h_full()
        .fill(t::body())
        .px(20.)
        .py(20.)
        .center()
        .child(
            col()
                .w_full()
                .max_w(560.)
                .radius(12.)
                .border(1., t::edge())
                .fill(t::surface())
                .px(20.)
                .py(20.)
                .gap(14.)
                .child(
                    row()
                        .center_y()
                        .gap(10.)
                        .child(
                            row()
                                .size(32., 32.)
                                .center()
                                .radius(8.)
                                .fill(t::muted())
                                .child(icon(Glyph::Shield, 18., t::secondary())),
                        )
                        .child(workspace_brand()),
                )
                .child(
                    workspace_heading(title, 22., 650.)
                        .wrap()
                        .role("heading")
                        .key("startup-refusal-heading"),
                )
                .child(body(detail).wrap().key("startup-refusal-detail"))
                .child(subdued(next).wrap().key("startup-refusal-next"))
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .gap(12.)
                        .child(subdued("PEAKS · 04").grow(1.).key("startup-refusal-code"))
                        .child(
                            action(CLOSE, close)
                                .w(104.)
                                .child(body(close))
                                .on_press(|_: &mut Locale, tx: &mut Tx| tx.close_window()),
                        ),
                ),
        )
}

/// The refusal is shown only by the installed-host entry after authority
/// denies an otherwise normal startup. Callers must still return its code.
pub fn notice_app(locale: Locale) -> App<Locale> {
    let mut spec = AppSpec::new("Peaks — Startup", SIZE, || Locale::En, view);
    spec.min_size = Some(SIZE);
    App::new(spec)
        .color_scheme(rune::ColorScheme::Dark)
        .init(move || locale)
}

#[cfg(test)]
#[path = "../qa/shared_watchlist_capture.rs"]
mod capture;

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Shell, rune_a11y::Action};

    #[test]
    fn notice_exposes_only_the_refusal_and_close_in_supported_languages() {
        for (locale, title) in [
            (Locale::En, "This build isn't enabled yet"),
            (Locale::Fr, "Cette version n'est pas encore activée"),
            (Locale::Ko, "이 빌드는 아직 활성화되지 않았습니다"),
        ] {
            let mut rt = notice_app(locale).headless_runtime(
                SIZE,
                Env {
                    system_dark: true,
                    scale: 1.,
                },
            );
            rt.step_headless(0.);
            let tree = rt.accessibility_json().to_string();
            assert!(tree.contains(title));
            for key in [
                ROOT,
                CLOSE,
                "startup-refusal-heading",
                "startup-refusal-detail",
                "startup-refusal-next",
                "startup-refusal-code",
            ] {
                assert!(rt.find(key).is_some(), "missing {key}");
            }
            for hidden in [
                "product-reader-root",
                "product-refresh",
                "product-accounts",
                "product-unlock",
                "product-settings",
                "preview-lock",
            ] {
                assert!(rt.find(hidden).is_none(), "unexpected {hidden}");
            }
            assert!(rt.file_dialog().is_none());
            assert!(rt.take_url_requests().is_empty());
            assert!(rt.take_shell_request().is_none());
            if locale == Locale::Fr {
                capture::capture_in(
                    &mut rt,
                    ROOT,
                    "product-startup-refusal.rgba",
                    "PEAKS_QA_STARTUP_NOTICE_DIR",
                );
            }
            assert!(rt.accessibility_action(CLOSE, Action::Click, None));
            rt.step_headless(0.017);
            // A native close may be consumed by the headless lifecycle or
            // recorded as a shell request; neither can relaunch the product.
            let request = rt.take_shell_request();
            assert!(
                rt.window_closed() || request == Some(Shell::Close),
                "expected close, got {request:?}"
            );
        }
    }
}
