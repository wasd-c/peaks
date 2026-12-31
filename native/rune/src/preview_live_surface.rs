//! Current-match route presentation, including its non-live fallback states.
use crate::preview_snapshot_status::snapshot_status;
use crate::preview_widgets::search_status;
use crate::{Shell, account_view, labels, live_preview, preview_report_flow, subdued, theme as t};
use rune::{El, col, el, row, text};

const UNPROJECTED_ACTIVITY: [&str; 3] = [
    "Activity reported; preview details are unavailable.",
    "Activité signalée ; détails indisponibles dans l’aperçu.",
    "활동이 감지되었지만 미리보기에서 세부 정보를 표시할 수 없습니다.",
];
const TRACKING_NOTICE: [&str; 3] = [
    "Live detection is not connected.",
    "La détection en direct n’est pas branchée.",
    "실시간 감지는 연결되지 않았습니다.",
];

pub(crate) fn current_view(s: &Shell) -> El {
    if s.recap.waiting() && preview_report_flow::allowed(s) {
        return col().w_full().h(120.).center().child(
            subdued(
                [
                    "Waiting for the recorded match",
                    "En attente de l’historique de la partie",
                    "경기 기록 대기 중",
                ][s.language],
            )
            .role("status"),
        );
    }
    if let Some(active) = &s.live {
        return live_preview::view(s, active);
    }
    let l = s.language;
    if s.live_scene != live_preview::Scene::Idle {
        return col()
            .w_full()
            .h(80.0)
            .center()
            .child(search_status(snapshot_status(s)));
    }
    let (main, sub) = match s.snapshot {
        Some(snapshot) if snapshot.game_detected || snapshot.has_match_data => {
            (UNPROJECTED_ACTIVITY[l], Some(TRACKING_NOTICE[l]))
        }
        Some(_) => (labels::SHELL_LABELS[l][2], None),
        None => (snapshot_status(s), Some(TRACKING_NOTICE[l])),
    };
    let mut content = col()
        .key("live-preview-state")
        .w_full()
        .items_center()
        .child(el().h(48.0))
        .child(
            row()
                .size(56.0, 56.0)
                .center()
                .child(peaks_rune::native_standby_radar::standby_radar()),
        )
        .child(el().h(32.0))
        .child(
            text(main)
                .role("status")
                .font(rune::tok::TextStyle::new(24.0, 400.0))
                .color(t::primary()),
        );
    if let Some(sub) = sub {
        content = content.child(subdued(sub));
    }
    content
        .child(el().h(24.0))
        .child(account_view::standby_games(s))
}
