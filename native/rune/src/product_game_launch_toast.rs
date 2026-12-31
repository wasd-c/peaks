//! Progress notifications as a single replaceable, localized toast.
//! Receipt admission, window scheduling and UI belong to the owning caller.
use crate::product_game_launch::{GameLaunchProgress, LaunchGame, LaunchPhase};
use std::sync::Arc;
use std::time::Duration;

/// Matches the Electron workspace toast key and Ant Design auto-hide time.
pub const KEY: &str = "riot-game-update";
pub const AUTO_HIDE: Duration = Duration::from_secs(6);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ToastLocale {
    En,
    Fr,
    Ko,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ToastTone {
    Info,
    Error,
}

#[derive(Clone, Debug)]
pub struct LaunchToast {
    announcement: Arc<()>,
    progress: GameLaunchProgress,
}

impl LaunchToast {
    pub fn tone(&self) -> ToastTone {
        match self.progress.phase {
            LaunchPhase::Waiting | LaunchPhase::Launched => ToastTone::Info,
            LaunchPhase::Failed | LaunchPhase::Reconnect => ToastTone::Error,
        }
    }

    /// Informational updates need not interrupt the user; errors are alerts.
    pub fn role(&self) -> &'static str {
        match self.tone() {
            ToastTone::Info => "status",
            ToastTone::Error => "alert",
        }
    }

    /// Match the renderer's trusted catalog. Display names of the titles are
    /// proper names, interpolated without translating them in each locale.
    pub fn message(&self, locale: ToastLocale) -> String {
        progress_message(self.progress, locale)
    }
}

pub(crate) fn progress_message(progress: GameLaunchProgress, locale: ToastLocale) -> String {
        let title = match progress.game {
            LaunchGame::Valorant => "VALORANT",
            LaunchGame::League => "League of Legends",
            LaunchGame::Tft => "Teamfight Tactics",
        };
        let idx = match progress.phase {
            LaunchPhase::Waiting => 0,
            LaunchPhase::Launched => 1,
            LaunchPhase::Failed => 2,
            LaunchPhase::Reconnect => 3,
        };
        let messages = match locale {
            ToastLocale::En => &EN,
            ToastLocale::Fr => &FR,
            ToastLocale::Ko => &KO,
        };
        messages[idx].replace("{{game}}", title)
}

const EN: [&str; 4] = [
    "{{game}} has an update. Peaks will launch it when Riot Client is ready.",
    "{{game}} is up to date. Launch request sent to Riot Client.",
    "{{game}} could not launch after the update. Check Riot Client.",
    "Unlock Peaks to sign back in to Riot.",
];
const FR: [&str; 4] = [
    "Une mise à jour est disponible pour {{game}}. Peaks lancera le jeu dès que le client Riot sera prêt.",
    "{{game}} est à jour. La demande de lancement a été envoyée au client Riot.",
    "Impossible de lancer {{game}} après la mise à jour. Vérifie le client Riot.",
    "Déverrouille Peaks pour te reconnecter à Riot.",
];
const KO: [&str; 4] = [
    "{{game}} 업데이트가 있습니다. Riot 클라이언트가 준비되면 Peaks에서 자동으로 실행합니다.",
    "{{game}} 업데이트가 완료되어 Riot 클라이언트에 실행 요청을 보냈습니다.",
    "업데이트 후 {{game}}을 실행하지 못했습니다. Riot 클라이언트를 확인하세요.",
    "Riot에 다시 로그인하려면 Peaks의 잠금을 해제하세요.",
];

/// An opaque read/presentation generation, deliberately not a reusable id.
#[derive(Clone)]
pub struct LaunchToastScope(Arc<()>);

#[derive(Debug)]
pub enum ToastChange {
    Unchanged,
    /// Replace the node with the stable KEY, restarting the timeout.
    Show(LaunchToast),
    Clear,
}

#[derive(Default)]
pub struct LaunchToastModel {
    scope: Option<LaunchToastScope>,
    previous: Option<GameLaunchProgress>,
    display: Option<LaunchToast>,
}

impl LaunchToastModel {
    /// Start a new *authorized* presentation scope. Never call this for a
    /// locked or private Reader. The caller must apply an emitted Clear.
    pub fn start(&mut self) -> (LaunchToastScope, ToastChange) {
        let change = self.revoke();
        let scope = LaunchToastScope(Arc::new(()));
        self.scope = Some(scope.clone());
        (scope, change)
    }

    pub fn observe(
        &mut self,
        scope: &LaunchToastScope,
        next: Option<GameLaunchProgress>,
    ) -> ToastChange {
        if self
            .scope
            .as_ref()
            .is_none_or(|current| !Arc::ptr_eq(&scope.0, &current.0))
            || self.previous == next
        {
            return ToastChange::Unchanged;
        }
        self.previous = next;
        let Some(progress) = next else {
            // Like the Electron effect, an ordinary absent hint neither
            // creates nor dismisses a toast. It re-arms the next observation.
            return ToastChange::Unchanged;
        };
        let toast = LaunchToast {
            announcement: Arc::new(()),
            progress,
        };
        self.display = Some(toast.clone());
        ToastChange::Show(toast)
    }

    pub fn visible(&self) -> Option<&LaunchToast> {
        self.display.as_ref()
    }

    /// Tie the UI's auto-hide callback to the exact announcement, never just
    /// to KEY. An old deadline cannot remove a newer announcement.
    pub fn expire(&mut self, toast: &LaunchToast) -> ToastChange {
        if self
            .display
            .as_ref()
            .is_some_and(|visible| Arc::ptr_eq(&visible.announcement, &toast.announcement))
        {
            self.display = None;
            ToastChange::Clear
        } else {
            ToastChange::Unchanged
        }
    }

    /// Call immediately when the owning Reader is revoked, locked, private,
    /// disconnected, or switches account. Late callbacks cannot restore it.
    pub fn revoke(&mut self) -> ToastChange {
        self.scope = None;
        self.previous = None;
        if self.display.take().is_some() {
            ToastChange::Clear
        } else {
            ToastChange::Unchanged
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn progress(game: LaunchGame, phase: LaunchPhase) -> GameLaunchProgress {
        GameLaunchProgress { game, phase }
    }

    fn show(change: ToastChange) -> LaunchToast {
        match change {
            ToastChange::Show(toast) => toast,
            _ => panic!("a new synthetic announcement was expected"),
        }
    }

    #[test]
    fn exact_electron_messages_in_all_locales_and_titles_with_typed_severity() {
        let sources = [
            (
                ToastLocale::En,
                include_str!("../../../src/renderer/i18n/locales/en.json"),
            ),
            (
                ToastLocale::Fr,
                include_str!("../../../src/renderer/i18n/locales/fr.json"),
            ),
            (
                ToastLocale::Ko,
                include_str!("../../../src/renderer/i18n/locales/ko.json"),
            ),
        ];
        for (locale, data) in sources {
            let catalog: Value = serde_json::from_str(data).unwrap();
            let phases = [
                (LaunchPhase::Waiting, ToastTone::Info, "status"),
                (LaunchPhase::Launched, ToastTone::Info, "status"),
                (LaunchPhase::Failed, ToastTone::Error, "alert"),
                (LaunchPhase::Reconnect, ToastTone::Error, "alert"),
            ];
            let titles = [
                (LaunchGame::Valorant, "VALORANT"),
                (LaunchGame::League, "League of Legends"),
                (LaunchGame::Tft, "Teamfight Tactics"),
            ];
            for (game, title) in titles {
                let mut model = LaunchToastModel::default();
                let (scope, _) = model.start();
                for (idx, (phase, tone, role)) in phases.into_iter().enumerate() {
                    let toast = show(model.observe(&scope, Some(progress(game, phase))));
                    let expected = catalog[EN[idx]]
                        .as_str()
                        .unwrap()
                        .replace("{{game}}", title);
                    assert_eq!(toast.message(locale), expected);
                    assert_eq!(toast.tone(), tone);
                    assert_eq!(toast.role(), role);
                }
            }
        }
        assert_eq!(AUTO_HIDE, Duration::from_secs(6));
        assert_eq!(KEY, "riot-game-update");
    }

    #[test]
    fn repeated_ack_never_reannounces_even_after_auto_hide_until_a_true_change() {
        let mut model = LaunchToastModel::default();
        let (scope, initial) = model.start();
        assert!(matches!(initial, ToastChange::Unchanged));
        let waiting = Some(progress(LaunchGame::Valorant, LaunchPhase::Waiting));
        let toast = show(model.observe(&scope, waiting));
        assert!(matches!(
            model.observe(&scope, waiting),
            ToastChange::Unchanged
        ));
        assert!(matches!(model.expire(&toast), ToastChange::Clear));
        assert!(matches!(
            model.observe(&scope, waiting),
            ToastChange::Unchanged
        ));
        assert!(model.visible().is_none());
        assert!(matches!(
            model.observe(&scope, None),
            ToastChange::Unchanged
        ));
        show(model.observe(&scope, waiting));

        // The labels or phase (not game alone) can change independently.
        show(model.observe(
            &scope,
            Some(progress(LaunchGame::Tft, LaunchPhase::Waiting)),
        ));
        show(model.observe(
            &scope,
            Some(progress(LaunchGame::Tft, LaunchPhase::Launched)),
        ));
    }

    #[test]
    fn replacing_or_revoking_a_scope_blocks_late_acks_and_old_timers() {
        let mut model = LaunchToastModel::default();
        let (old_scope, _) = model.start();
        let old = show(model.observe(
            &old_scope,
            Some(progress(LaunchGame::Valorant, LaunchPhase::Waiting)),
        ));
        let newer = show(model.observe(
            &old_scope,
            Some(progress(LaunchGame::Valorant, LaunchPhase::Failed)),
        ));
        assert!(matches!(
            model.observe(&old_scope, None),
            ToastChange::Unchanged
        ));
        assert!(
            model.visible().is_some(),
            "ordinary absence lets original timer finish"
        );
        assert!(matches!(model.expire(&old), ToastChange::Unchanged));
        assert!(matches!(model.revoke(), ToastChange::Clear));
        assert!(model.visible().is_none());
        assert!(matches!(
            model.observe(
                &old_scope,
                Some(progress(LaunchGame::Valorant, LaunchPhase::Failed))
            ),
            ToastChange::Unchanged
        ));
        assert!(matches!(model.expire(&newer), ToastChange::Unchanged));

        let (scope, transition) = model.start();
        assert!(matches!(transition, ToastChange::Unchanged));
        let visible = show(model.observe(
            &scope,
            Some(progress(LaunchGame::League, LaunchPhase::Reconnect)),
        ));
        assert!(matches!(
            model.observe(&old_scope, None),
            ToastChange::Unchanged
        ));
        assert!(matches!(model.expire(&newer), ToastChange::Unchanged));
        let (next_scope, transition) = model.start();
        assert!(matches!(transition, ToastChange::Clear));
        assert!(matches!(
            model.observe(
                &scope,
                Some(progress(LaunchGame::League, LaunchPhase::Reconnect))
            ),
            ToastChange::Unchanged
        ));
        assert!(matches!(model.expire(&visible), ToastChange::Unchanged));
        show(model.observe(
            &next_scope,
            Some(progress(LaunchGame::League, LaunchPhase::Reconnect)),
        ));
    }
}
