//! Real local share *preview* of an authorized report. The generated raster
//! includes only already-projected public match summary and the unambiguous
//! self player's statistics. No identity, clipboard or network action. An
//! optional local export explicitly asks for a filename. Pixels drop on dismiss.
use super::{Locale, ROOT, ReadSurface, recap_landscape::Landscape, recap_view, score};
use crate::{
    native_match_view::report_copy as copy,
    native_ui::action,
    product_bridge::{MatchDetail, MatchField, MatchSlot},
    theme as t,
};
use rune::{Color, El, Env, Pixels, Runtime, SurfaceFit, Tx, col, el, row};

const OPEN: &str = "product-share-open";
const CLOSE: &str = "product-share-close";
const CARD: &str = "product-share-card-raster";
const W: f32 = 1200.;
const H: f32 = 675.;
// Independent of decode outcome: render at most once after this frame-clock budget.
const ART_WAIT: f64 = 1.5;
const CHECK_INTERVAL: f64 = 0.025;

#[cfg(feature = "dev-vault")]
struct Composition {
    locale: Locale,
    board: crate::product_bridge::TftBoardSummary,
    icons: Vec<(crate::daily_art::Asset, rune::Image)>,
}

struct Poster {
    #[cfg(feature = "dev-vault")]
    composition: Option<Composition>,
    caption: String,
    verdict: &'static str,
    ink: Color,
    score: Option<String>,
    character: Option<&'static str>,
    metrics: Vec<(&'static str, String)>,
    landscape: Option<Pixels>,
    portrait: Option<Pixels>,
}
fn poster_scene(p: &Poster, _: &mut rune::Cx<Poster>) -> El {
    let body = t::body();
    let mut scene = col().key(CARD).size(W, H).clip_rounded(0.).fill(body);
    if let Some(map) = &p.landscape {
        scene = scene.child(
            el().absolute(0., 0.)
                .size(W, H)
                .pixels_fit(map, SurfaceFit::Fill)
                .a11y_hidden(),
        );
    }
    scene = scene
        .child(
            el().absolute(0., 0.)
                .size(W, H)
                .linear_gradient(
                    std::f32::consts::FRAC_PI_2,
                    [
                        (0., body),
                        (0.37, body.alpha(0.94)),
                        (0.69, body.alpha(0.46)),
                        (1., body.alpha(0.15)),
                    ],
                )
                .a11y_hidden(),
        )
        .child(
            el().absolute(0., 0.)
                .size(W, H)
                .shape(
                    rune::Shape::new()
                        .fill_svg("M605 675 855 0 1118 0 867 675Z", p.ink.alpha(0.14))
                        .view_box(W, H),
                )
                .a11y_hidden(),
        );
    #[cfg(feature = "dev-vault")]
    if let Some(comp) = &p.composition
        && let Some(board) = crate::daily_art::strip(
            comp.locale,
            &comp.board,
            |id| {
                comp.icons
                    .iter()
                    .find(|(k, _)| *k == id)
                    .map(|(_, image)| image)
            },
            None, "",
        )
    {
        scene = scene.child(
            col()
                .absolute(594., 168.)
                .w(590.)
                .px(15.)
                .py(18.)
                .radius(14.)
                .fill(body.alpha(0.93))
                .child(board),
        );
    }
    if let Some(art) = &p.portrait {
        scene = scene.child(
            el().absolute(615., 50.)
                .size(540., 590.)
                .pixels_fit(art, SurfaceFit::Fit)
                .a11y_hidden(),
        );
    }
    scene = scene.child(
        el().absolute(0., 600.)
            .size(W, 75.)
            .gradient(body.alpha(0.), body),
    );
    let display = |content: &str, size: f32| {
        rune::text(content.to_owned())
            .font(
                rune::tok::TextStyle::new(size, 800.)
                    .family(rune::tok::Family::Named("Barlow Condensed")),
            )
            .color(t::primary())
    };
    let mono = |content: &str, size: f32| {
        rune::text(content.to_owned())
            .font(
                rune::tok::TextStyle::new(size, 600.)
                    .family(rune::tok::Family::Named("IBM Plex Mono")),
            )
            .color(t::primary())
    };
    scene = scene
        .child(mono(&p.caption, 18.).absolute(56., 34.).w(800.).truncate())
        .child(
            display("PEAKS", 38.)
                .absolute(1010., 28.)
                .w(170.)
                .truncate(),
        )
        .child(
            display(&p.verdict.to_uppercase(), 124.)
                .absolute(52., 70.)
                .w(735.)
                .truncate(),
        )
        .child(el().absolute(56., 220.).size(46., 4.).fill(p.ink));
    if let Some(score) = &p.score {
        scene = scene.child(display(score, 74.).absolute(56., 230.).w(570.).truncate());
    }
    let mut y = 345.;
    for (i, (label, value)) in p.metrics.iter().enumerate() {
        if *label == "K/D/A" {
            scene = scene
                .child(
                    display(value, 86.)
                        .absolute(56., y - 46.)
                        .w(655.)
                        .truncate(),
                )
                .child(mono(label, 16.).absolute(58., y + 40.).w(600.).truncate());
            y += 95.;
        } else {
            let index = i - usize::from(p.metrics.first().is_some_and(|(key, _)| *key == "K/D/A"));
            let x = 56. + (index % 3) as f32 * 188.;
            let at = y + ((index / 3) as f32 * 88.);
            scene = scene
                .child(display(value, 48.).absolute(x, at).w(176.).truncate())
                .child(mono(label, 17.).absolute(x, at + 56.).w(176.).truncate());
        }
    }
    if let Some(character) = p.character {
        scene = scene.child(
            display(&character.to_uppercase(), 35.)
                .absolute(1000., 617.)
                .w(180.)
                .truncate(),
        );
    }
    scene
}
fn render(
    locale: Locale,
    detail: &MatchDetail,
    art: &super::report_art::ReportArt,
) -> Option<Pixels> {
    let owner = recap_view::visible_owner(detail);
    let (verdict, ink) = recap_view::verdict(locale, detail.result);
    let field = |v: &MatchField<String>| match v {
        MatchField::Value(s) if !s.is_empty() => Some(s.clone()),
        _ => None,
    };
    let game = recap_view::game_name(locale, detail);
    let caption = [
        Some(game.to_string()),
        field(&detail.map),
        field(&detail.mode),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" / ")
    .to_uppercase();
    let agent = owner
        .and_then(|owner| owner.valorant.as_ref())
        .and_then(|v| v.agent);
    let mut scene = Poster {
        #[cfg(feature = "dev-vault")]
        composition: None,
        caption,
        verdict,
        ink,
        score: score(&detail.score),
        character: agent.map(|v| v.name()),
        metrics: recap_view::performance(recap_view::Summary::Share, locale, owner),
        landscape: Landscape::from_detail(detail)
            .and_then(|key| art.landscape(key))
            .map(|image| image.pixels().clone()),
        portrait: agent
            .and_then(|key| art.get(key))
            .map(|image| image.pixels().clone()),
    };
    #[cfg(feature = "dev-vault")]
    if let Some(p) = owner {
        if let MatchField::Value(b) = &p.tft_board {
            scene.composition = Some(Composition {
                locale,
                board: b.clone(),
                icons: b
                    .assets()
                    .into_iter()
                    .filter_map(|id| Some((id, art.board(id)?.clone())))
                    .collect(),
            });
            if let MatchField::Value(crate::product_bridge::PlayerStats::Tft(stats)) = &p.stats
                && let MatchField::Value(place) = stats.placement
            {
                scene.score = Some(format!("#{place}"));
            }
        }
        if let Some(id) = p.character
            && id.entry().game == crate::native_portrait_catalog::Game::League
        {
            scene.character = Some(
                id.entry().names[if locale == Locale::Fr {
                    1
                } else if locale == Locale::En {
                    0
                } else {
                    2
                }],
            );
            scene.portrait = art.champion(id).map(|image| image.pixels().clone());
        }
    }
    let mut rt = Runtime::new(scene, poster_scene, (W, H), Env::new(true, 1.));
    rt.add_static_font(include_bytes!(
        "../../../src/renderer/assets/fonts/BarlowCondensed-ExtraBold.ttf"
    ));
    rt.add_static_font(include_bytes!(
        "../../../src/renderer/assets/fonts/IBMPlexMono-SemiBold.ttf"
    ));
    rt.frame(0.);
    rt.capture_subtree_pixels(CARD).ok()
}
fn dismiss(s: &mut ReadSurface, tx: &mut Tx) {
    s.share_open = false;
    s.share_preview = None;
    s.share_wait = None;
    #[cfg(all(windows, feature = "product-poster-export"))]
    s.share_export.clear();
    if s.recap_open && recap_view::available(s) {
        tx.focus_when_shown_in(ROOT, OPEN, tx.focus_visible());
    }
}
pub(super) fn entry(l: Locale) -> El {
    let label = l.text([
        "Share preview",
        "Aper\u{e7}u de partage",
        "\u{acf5}\u{c720} \u{bbf8}\u{b9ac}\u{bcf4}\u{ae30}",
    ]);
    action(OPEN, label)
        .size(36., 36.)
        .px(0.)
        .fill(t::surface())
        .help(label)
        .radius(10.)
        .child(crate::native_lucide::icon(crate::native_lucide::Glyph::Share2, 17., t::primary()))
        .on_press(|s: &mut ReadSurface, tx: &mut Tx| {
            if s.recap_open && recap_view::available(s) {
                // The first poll follows the regular receipt-scoped art reconciliation.
                // No callbacks own or retain report data beyond the current route.
                s.share_preview = None;
                s.share_wait = Some(None);
                #[cfg(all(windows, feature = "product-poster-export"))]
                s.share_export.clear();
                s.share_open = true;
                tx.focus_when_shown_in(ROOT, CLOSE, tx.focus_visible());
            }
        })
}
/// Poll only after the current report artwork's normal reconciliation. Waiting
/// retains no data or captured image. A single terminal render follows a ready
/// decode, failed decode, or the finite budget; dismissal/privacy drops it.
pub(super) fn update(s: &mut ReadSurface, now: f64, tx: &mut Tx) -> bool {
    if !s.share_open || !s.recap_open || !recap_view::available(s) {
        let changed = s.share_wait.take().is_some() || s.share_preview.is_some() || s.share_open;
        s.share_open = false;
        s.share_preview = None;
        #[cfg(all(windows, feature = "product-poster-export"))]
        if changed {
            s.share_export.clear();
        }
        return changed;
    }
    let Some(wait) = s.share_wait else {
        return false;
    };
    let until = wait.unwrap_or(now + ART_WAIT);
    let ready = s.reader.with_report_slot(|slot| match slot {
        MatchSlot::Found(report) => {
            let agent = recap_view::visible_owner(report)
                .and_then(|owner| owner.valorant.as_ref())
                .and_then(|v| v.agent);
            #[cfg(feature = "dev-vault")]
            if let Some(owner) = recap_view::visible_owner(report) {
                if let MatchField::Value(b) = &owner.tft_board
                    && b.assets()
                        .iter()
                        .any(|id| s.report_art.board(*id).is_none())
                {
                    return false;
                }
                if let Some(id) = owner.character
                    && id.entry().game == crate::native_portrait_catalog::Game::League
                    && s.report_art.champion(id).is_none()
                {
                    return false;
                }
            }
            s.report_art
                .share_settled(Landscape::from_detail(report), agent)
        }
        _ => false,
    }) == Some(true);
    if !ready && now < until {
        s.share_wait = Some(Some(until));
        tx.wake_at((now + CHECK_INTERVAL).min(until));
        return false;
    }
    s.share_wait = None;
    s.share_preview = s
        .reader
        .with_report_slot(|slot| match slot {
            MatchSlot::Found(report) => render(s.locale, report, &s.report_art),
            _ => None,
        })
        .flatten();
    true
}

pub(super) fn overlay(s: &ReadSurface) -> Option<El> {
    if !s.share_open || !s.recap_open || !recap_view::available(s) {
        return None;
    }
    let l = s.locale;
    let title = l.text([
        "Share preview",
        "Aper\u{e7}u de partage",
        "\u{acf5}\u{c720} \u{bbf8}\u{b9ac}\u{bcf4}\u{ae30}",
    ]);
    let close = l.text(["Close", "Fermer", "\u{b2eb}\u{ae30}"]);
    #[cfg(not(all(windows,feature="product-poster-export")))]
    let note=l.text(["Anonymous preview, nothing sent or saved.","Aper\u{e7}u anonyme, rien n'est envoy\u{e9} ni enregistr\u{e9}.","\u{c775}\u{ba85} \u{bbf8}\u{b9ac}\u{bcf4}\u{ae30}: \u{c804}\u{c1a1} \u{bc0f} \u{c800}\u{c7a5} \u{c548} \u{d568}"]);
    // Reserve room for the visible save/footer at the minimum supported window
    // size. Scale the preview surface only; the captured/exported raster stays
    // 1200×675 and maintains its original aspect ratio. Avoid clipping the
    // actionable control behind the modal's mask.
    #[cfg(all(windows, feature = "product-poster-export"))]
    let art_height = {
        let (_, height) = rune::memo::window_size().unwrap_or((1080., 680.));
        (height - 24.).min(640.).max(200.) - 230.
    }
    .max(90.);
    let art = match &s.share_preview {
        Some(image) => el()
            .key("product-share-image")
            .role("img")
            .label(l.text([
                "Anonymous match poster",
                "Affiche anonyme de la partie",
                "\u{c775}\u{ba85} \u{acbd}\u{ae30} \u{d3ec}\u{c2a4}\u{d130}",
            ]))
            .w_full()
            .aspect_ratio(W / H)
            .radius(15.)
            .clip_rounded(15.)
            .pixels_fit(image, SurfaceFit::Fit),
        None if s.share_wait.is_some() => col()
            .key("product-share-loading")
            .role("status")
            .w_full()
            .h(160.)
            .center()
            .child(copy(
                l.text([
                    "Preparing artwork…",
                    "Préparation de l’illustration…",
                    "일러스트 준비 중",
                ]),
                14.,
                600.,
                false,
            )),
        None => col().w_full().h(160.).center().child(copy(
            l.text([
                "Preview unavailable",
                "Aper\u{e7}u indisponible",
                "\u{bbf8}\u{b9ac}\u{bcf4}\u{ae30} \u{bd88}\u{ac00}",
            ]),
            14.,
            600.,
            false,
        )),
    };
    #[cfg(all(windows, feature = "product-poster-export"))]
    let art = art.max_h(art_height).max_w(art_height * W / H);
    #[cfg(all(windows, feature = "product-poster-export"))]
    let note = l.text([
        "Anonymous preview. Save locally only by choosing a new file.",
        "Aper\u{e7}u anonyme. Enregistre uniquement en choisissant un nouveau fichier.",
        "\u{c775}\u{ba85} \u{bbf8}\u{b9ac}\u{bcf4}\u{ae30}",
    ]);
    let dialog = col()
        .key("product-share-dialog")
        .role("dialog")
        .label(title)
        .w_full()
        .max_w(960.)
        .max_h(640.)
        .radius(22.)
        .clip_rounded(22.)
        .border(1., t::edge())
        .fill(t::surface())
        .modal_tx(false, dismiss)
        .px(24.)
        .py(20.)
        .gap(16.)
        .child(
            row()
                .w_full()
                .h(38.)
                .center_y()
                .child(copy(title, 16., 680., false))
                .child(el().grow(1.))
                .child(
                    action(CLOSE, close)
                        .size(34., 34.)
                        .child(copy("\u{00d7}", 18., 680., false))
                        .on_press(dismiss),
                ),
        )
        .child(
            col()
                .min_h(0.)
                .w_full()
                .items_center()
                .scroll(rune::ScrollSpec {
                    stick_bottom: false,
                })
                .child(art),
        )
        .child(copy(note, 12., 500., true).wrap());
    #[cfg(all(windows, feature = "product-poster-export"))]
    let dialog = dialog.child(super::share_export::controls(s));
    Some(
        col()
            .key("product-share-overlay")
            .absolute(0., 0.)
            .w_full()
            .h_full()
            .center()
            .px(16.)
            .py(12.)
            .fill(Color::srgba(0x00000080))
            .child(dialog),
    )
}
