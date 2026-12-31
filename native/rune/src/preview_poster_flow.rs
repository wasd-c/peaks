//! Synthetic report sharing; PNG disk writes require a disposable lab opt-in.
//! Clipboard and external sharing remain local simulations.
use crate::match_poster_preview::{self, Action, Draft, PreviewSink, Summary};
use crate::{Route, Shell, action, body, preview_export_store as export, subdued, theme as t};
use rune::{El, SurfaceFit, el, row};

#[derive(Default)]
enum Phase {
    #[default]
    Closed,
    Loading,
    Ready(Draft),
    Failed,
}
#[derive(Default)]
enum Delivery {
    #[default]
    Idle,
    Writing(export::Permit),
    Done,
    Failed(export::Error),
}

#[derive(Default)]
pub(crate) struct State {
    generation: u64,
    phase: Phase,
    sink: PreviewSink,
    simulated_caption: Option<String>,
    folder: Option<export::Folder>,
    delivery: Delivery,
}
impl Drop for State {
    fn drop(&mut self) {
        if let Delivery::Writing(permit) = &self.delivery {
            permit.cancel();
        }
    }
}
impl State {
    pub fn set_destination(&mut self, folder: Option<export::Folder>) {
        self.folder = folder;
    }

    pub fn close(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.phase = Phase::Closed;
        self.sink = PreviewSink::default();
        self.simulated_caption = None;
        if let Delivery::Writing(permit) = &self.delivery {
            permit.cancel();
        }
        self.delivery = Delivery::Idle;
    }

    fn finish_delivery(&mut self, generation: u64, next: Result<(), export::Error>) -> bool {
        if self.generation != generation || !matches!(self.delivery, Delivery::Writing(_)) {
            return false;
        }
        self.delivery = match next {
            Ok(()) => Delivery::Done,
            Err(error) => Delivery::Failed(error),
        };
        true
    }

    fn finish(
        &mut self,
        generation: u64,
        next: Result<Draft, match_poster_preview::Error>,
    ) -> bool {
        if self.generation != generation || !matches!(self.phase, Phase::Loading) {
            return false;
        }
        self.phase = match next {
            Ok(png) => Phase::Ready(png),
            Err(_) => Phase::Failed,
        };
        true
    }
}
fn summary() -> Option<Summary> {
    crate::player_history::completed_abyss()?.poster_summary()
}
impl Shell {
    pub(crate) fn prepare_demo_poster(&mut self) {
        if self.is_locked()
            || self.route != Route::ValorantProfile
            || !self.valorant_profile.abyss_selected()
        {
            return;
        }
        let Some(mut summary) = summary() else {
            return;
        };
        if matches!(self.poster.phase, Phase::Loading) {
            return;
        }
        self.poster.close();
        self.poster.phase = Phase::Loading;
        let generation = self.poster.generation;
        let epoch = self.vault_epoch;
        let streamer = self.accounts.private_mode();
        let language = self.language;
        if summary.mode == "Competitive" {
            summary.mode = ["Competitive", "Compétition", "경쟁전"][language];
        }
        let Some(handle) = self.app_handle.clone() else {
            self.poster.phase = Phase::Failed;
            return;
        };
        if std::thread::Builder::new()
            .name("peaks-demo-poster".into())
            .spawn(move || {
                let draft = std::panic::catch_unwind(|| {
                    match_poster_preview::prepare(&summary, language, generation, false, streamer)
                })
                .unwrap_or(Err(match_poster_preview::Error::Capture));
                handle.update_if(move |s, _| {
                    if s.is_locked()
                        || s.vault_epoch != epoch
                        || s.language != language
                        || s.accounts.private_mode() != streamer
                        || s.route != Route::ValorantProfile
                        || !s.valorant_profile.abyss_selected()
                    {
                        return false;
                    }
                    s.poster.finish(generation, draft)
                });
            })
            .is_err()
        {
            self.poster.phase = Phase::Failed;
        }
    }
    pub(crate) fn simulate_poster_delivery(&mut self, act: Action) {
        if act == Action::SaveImage && self.poster.folder.is_some() {
            self.write_demo_poster_to_lab();
            return;
        }
        if self.route != Route::ValorantProfile || !self.valorant_profile.abyss_selected() {
            return;
        }
        let locked = self.is_locked();
        if let Phase::Ready(draft) = &self.poster.phase {
            let streamer = self.accounts.private_mode();
            let generation = self.poster.generation;
            if self
                .poster
                .sink
                .simulate(draft, act, generation, locked, streamer)
                .is_ok()
            {
                // In-memory stand-in for the X/Reddit draft. No URL, profile
                // info, clipboard write or browser navigation is sent.
                self.poster.simulated_caption = if act == Action::Share {
                    draft
                        .disclose(generation, locked, streamer)
                        .ok()
                        .map(|poster| poster.caption.clone())
                } else {
                    None
                };
            }
        }
    }

    fn write_demo_poster_to_lab(&mut self) {
        if self.is_locked()
            || self.accounts.private_mode()
            || self.route != Route::ValorantProfile
            || !self.valorant_profile.abyss_selected()
            || matches!(self.poster.delivery, Delivery::Writing(_) | Delivery::Done)
        {
            return;
        }
        let (Some(folder), Phase::Ready(draft), Some(handle)) = (
            self.poster.folder.clone(),
            &self.poster.phase,
            self.app_handle.clone(),
        ) else {
            return;
        };
        let generation = self.poster.generation;
        let epoch = self.vault_epoch;
        let Ok(artifact) = draft.disclose(generation, false, false) else {
            return;
        };
        let bytes = artifact.png_shared();
        let permit = export::Permit::default();
        self.poster.delivery = Delivery::Writing(permit.clone());
        if std::thread::Builder::new()
            .name("peaks-demo-poster-write".into())
            .spawn(move || {
                let outcome = folder.write_png(&bytes, &permit);
                handle.update_if(move |s, _| {
                    if s.is_locked()
                        || s.accounts.private_mode()
                        || s.vault_epoch != epoch
                        || s.route != Route::ValorantProfile
                        || !s.valorant_profile.abyss_selected()
                    {
                        return false;
                    }
                    s.poster.finish_delivery(generation, outcome)
                });
            })
            .is_err()
        {
            self.poster.delivery = Delivery::Failed(export::Error::Write);
        }
    }
}

pub(crate) fn button(s: &Shell) -> El {
    let share = ["Share match", "Partager la partie", "경기 공유"][s.language];
    action("preview-poster-open", share)
        .size(34., 34.)
        .px(0.)
        .radius(10.)
        .fill(t::surface())
        .help(share)
        .child(share_mark())
        .on_press(|s: &mut Shell, tx: &mut rune::Tx| {
            s.prepare_demo_poster();
            if !matches!(s.poster.phase, Phase::Closed) {
                tx.focus("preview-poster-close", true);
            }
        })
}

fn dismiss(s: &mut Shell, tx: &mut rune::Tx) {
    tx.instant();
    s.poster.close();
    tx.focus("preview-poster-open", true);
}

fn share_mark() -> El {
    rune::canvas_with(|_, _| {
        let color = t::primary();
        rune::Shape::new()
            .line([6.0, 9.0], [13.0, 5.0], 1.2, rune::LineCap::Round, color)
            .line([6.0, 9.0], [13.0, 13.0], 1.2, rune::LineCap::Round, color)
            .rounded_rect([3.0, 7.0, 4.0, 4.0], 2.0, color)
            .rounded_rect([12.0, 3.0, 4.0, 4.0], 2.0, color)
            .rounded_rect([12.0, 11.0, 4.0, 4.0], 2.0, color)
    })
    .size(18.0, 18.0)
    .a11y_hidden()
}

fn footer_action(
    id: &'static str,
    label: &'static str,
    visible: &str,
    act: Action,
    enabled: bool,
    primary: bool,
    ghost: bool,
) -> El {
    let (background, foreground) = if !enabled {
        (t::surface(), t::secondary())
    } else if primary {
        (t::accent(), t::body())
    } else if ghost {
        (t::surface(), t::primary())
    } else {
        (t::muted(), t::primary())
    };
    let mut content = row().center_y().gap(8.);
    let vector = match act {
        Action::SaveImage => Some("M12 3v12 M8 11l4 4 4-4 M4 17v4h16v-4"),
        Action::CopyImage => Some("M8 3h8v4H8z M8 5H5v16h14V5h-3"),
        _ => None,
    };
    if let Some(path) = vector {
        content = content.child(
            el().size(16., 16.).a11y_hidden().shape(
                rune::Shape::new()
                    .stroke_svg(path, 1.4, rune::LineCap::Round, foreground)
                    .view_box(24., 24.),
            ),
        );
    }
    content = content.child(
        rune::text(visible)
            .font(rune::tok::type_::BODY)
            .color(foreground),
    );
    let mut button = peaks_rune::native_ui::selected_action(id, label, primary && enabled)
        .h(34.)
        .radius(11.)
        .px(14.)
        .fill(background)
        .hover_fill(if !enabled { background } else if primary { t::primary() } else { t::card() })
        .press_fill(if !enabled { background } else if primary { rune::Color::srgb(0xccc8c2) } else { t::surface() })
        .disabled(!enabled).focusable(enabled)
        .child(content);
    if !primary && !ghost {
        button = button.border(1.0, rune::Color::srgba(0xece8e13b));
    }
    if enabled {
        button.on_press(move |s: &mut Shell| s.simulate_poster_delivery(act))
    } else {
        button
    }
}

/// Root-level modal: the poster cannot get clipped by the report's scroll.
pub(crate) fn overlay(s: &Shell) -> Option<El> {
    let l = s.language;
    if matches!(s.poster.phase, Phase::Closed)
        || s.is_locked()
        || s.route != Route::ValorantProfile
        || !s.valorant_profile.abyss_selected()
    {
        return None;
    }
    let close = ["Close", "Fermer", "닫기"][l];
    let title = ["Share your match", "Partage ta partie", "경기 공유"][l];
    // The titlebar documents the intentional preview-only delivery.
    let demo = [
        "Simulation: no file, copy or external share.",
        "Simulation : ni fichier, ni copie, ni partage.",
        "시뮬레이션: 파일 저장, 클립보드 복사, 실제 공유 없음.",
    ][l];
    let real_save = s.poster.folder.is_some();
    let demo = if real_save {
        [
            "Lab-only PNG. Copy and sharing are simulated.",
            "PNG dans le labo. Copie et partage simulés.",
            "테스트 폴더에만 저장. 복사 및 공유는 시뮬레이션.",
        ][l]
    } else {
        demo
    };
    let mut poster = el()
        .w_full()
        .max_w(796.0)
        .aspect_ratio(16.0 / 9.0)
        .shrink_by(0.0)
        .radius(18.0)
        .border(1.0, rune::Color::srgba(0xece8e16b))
        .fill(t::body())
        .center();
    let mut ready = false;
    match &s.poster.phase {
        Phase::Loading => {
            poster = poster.child(
                subdued(
                    [
                        "Preparing the image",
                        "Création de l’image",
                        "이미지 생성 중",
                    ][l],
                )
                .role("status"),
            );
        }
        Phase::Failed => {
            let retry = ["Retry", "Réessayer", "다시 시도"][l];
            poster = poster.child(
                rune::col()
                    .center()
                    .gap(10.0)
                    .child(
                        subdued(
                            [
                                "Image unavailable",
                                "Image indisponible",
                                "이미지를 사용할 수 없음",
                            ][l],
                        )
                        .role("alert"),
                    )
                    .child(
                        action("preview-poster-retry", retry)
                            .child(body(retry))
                            .on_press(|s: &mut Shell| s.prepare_demo_poster()),
                    ),
            );
        }
        Phase::Ready(draft) => {
            let artifact = draft
                .disclose(s.poster.generation, false, s.accounts.private_mode())
                .ok()?;
            if artifact.png().is_empty() {
                return None;
            }
            ready = true;
            let alt = [
                "Synthetic match PNG preview",
                "Aperçu PNG de la partie fictive",
                "가상 경기 PNG 미리보기",
            ][l];
            poster = poster
                .key("preview-poster-art")
                .role("image")
                .label(format!("{alt}: {}", artifact.filename))
                .child(
                    el().absolute(0., 0.)
                        .w_full()
                        .h_full()
                        .pixels_fit(artifact.pixels(), SurfaceFit::Fit)
                        .a11y_hidden(),
                )
                .child(
                    el().absolute(0., 0.)
                        .w_full()
                        .h_full()
                        .radius(18.)
                        .border(1., rune::Color::srgba(0xece8e16b))
                        .a11y_hidden(),
                )
                .clip_rounded(18.);
        }
        Phase::Closed => return None,
    }

    let x = [
        "Simulate sharing to X",
        "Simuler le partage sur X",
        "X 공유 시뮬레이션",
    ][l];
    let reddit = [
        "Simulate sharing to Reddit",
        "Simuler le partage sur Reddit",
        "Reddit 공유 시뮬레이션",
    ][l];
    let copy = ["Copy image", "Copier l’image", "이미지 복사"][l];
    let save = ["Save PNG", "Enregistrer le PNG", "PNG 저장"][l];
    let can_save = ready
        && (!real_save
            || (!s.accounts.private_mode()
                && !matches!(s.poster.delivery, Delivery::Writing(_) | Delivery::Done)));
    let footer = row()
        .w_full()
        .center_y()
        .justify_between()
        .gap(8.0)
        .flex_wrap()
        .child(
            row()
                .gap(8.0)
                .center_y()
                .flex_wrap()
                .child(footer_action(
                    "preview-poster-share-x",
                    x,
                    "X ↗",
                    Action::Share,
                    ready,
                    false,
                    true,
                ))
                .child(footer_action(
                    "preview-poster-share",
                    reddit,
                    "Reddit ↗",
                    Action::Share,
                    ready,
                    false,
                    true,
                )),
        )
        .child(
            row()
                .gap(8.0)
                .center_y()
                .flex_wrap()
                .child(footer_action(
                    "preview-poster-save",
                    save,
                    save,
                    Action::SaveImage,
                    can_save,
                    false,
                    false,
                ))
                .child(footer_action(
                    "preview-poster-copy",
                    copy,
                    copy,
                    Action::CopyImage,
                    ready,
                    true,
                    false,
                )),
        );
    let feedback = if match s.poster.sink.last {
        Some(Action::Share) => s.poster.simulated_caption.is_some(),
        Some(_) => true,
        None => false,
    } {
        [
            "Simulated action confirmed",
            "Action fictive confirmée",
            "시뮬레이션 작업 완료",
        ][l]
    } else {
        ""
    };
    let footer = rune::col()
        .w_full()
        .min_h(82.0)
        .shrink_by(0.0)
        .px(24.0)
        .justify_center()
        .fill(t::surface())
        .child(footer);
    let (delivery, failed) = match s.poster.delivery {
        Delivery::Idle => (feedback, false),
        Delivery::Writing(_) => (
            ["Saving PNG…", "Enregistrement du PNG…", "PNG 저장 중…"][l],
            false,
        ),
        Delivery::Done => (
            [
                "PNG saved in test profile.",
                "PNG enregistré dans le profil de test.",
                "테스트 프로필에 PNG를 저장했습니다.",
            ][l],
            false,
        ),
        Delivery::Failed(export::Error::AlreadyExists) => (
            [
                "A PNG already exists; nothing overwritten.",
                "Un PNG existe déjà. Rien n’a été écrasé.",
                "기존 PNG를 덮어쓰지 않았습니다.",
            ][l],
            true,
        ),
        Delivery::Failed(_) => (
            [
                "The test PNG could not be saved.",
                "Impossible d’enregistrer le PNG de test.",
                "테스트 PNG를 저장하지 못했습니다.",
            ][l],
            true,
        ),
    };
    let footer = if delivery.is_empty() {
        footer
    } else {
        footer.child(
            subdued(delivery)
                .key("preview-poster-delivery")
                .role(if failed { "alert" } else { "status" }),
        )
    };
    let mut body_contents = rune::col()
        .w_full()
        .items_center()
        .pt(29.0)
        .pb(12.0)
        .pr(10.0);
    if s.accounts.private_mode() {
        body_contents = body_contents.child(
            subdued(
                [
                    "Streamer Mode applied",
                    "Mode Streamer appliqué",
                    "스트리머 모드 적용됨",
                ][l],
            )
            .role("status"),
        );
    }
    let modal = rune::col()
        .key("preview-poster-dialog")
        .role("dialog")
        .label(title)
        .w_full()
        .max_w(960.0)
        .h_full()
        .max_h(690.0)
        .px(24.0)
        .py(24.0)
        .radius(42.0)
        .border(1.0, rune::Color::srgba(0xece8e174))
        .fill(t::card())
        .modal_tx(false, dismiss)
        .child(
            row()
                .w_full()
                .h(68.0)
                .shrink_by(0.0)
                .px(16.0)
                .gap(12.0)
                .center_y()
                .child(
                    row()
                        .size(40.0, 40.0)
                        .radius(20.0)
                        .border(1.0, t::edge())
                        .fill(t::muted())
                        .center()
                        .child(share_mark()),
                )
                .child(
                    rune::text(title)
                        .font(rune::tok::TextStyle::new(14.0, 700.0))
                        .color(t::primary()),
                )
                .child(el().grow(1.0))
                .child(subdued(demo).w(325.0).truncate().role("note"))
                .child(
                    action("preview-poster-close", close)
                        .size(28.0, 32.0)
                        .px(0.0)
                        .fill(t::card())
                        .child(body("×"))
                        .on_press(dismiss),
                ),
        )
        .child(
            rune::col()
                .key("preview-poster-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(rune::ScrollSpec {
                    stick_bottom: false,
                })
                .child(body_contents.child(poster)),
        )
        .child(el().w_full().h(1.0).shrink_by(0.0).fill(t::edge()))
        .child(footer);
    Some(
        rune::col()
            .key("preview-poster-overlay")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .center()
            .px(16.0)
            .py(15.0)
            .fill(rune::Color::srgba(0x00000080))
            .child(modal),
    )
}
