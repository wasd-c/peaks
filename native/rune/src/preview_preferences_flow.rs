//! Optional save loop for one named, disposable preference sandbox. Never
//! use HOME/APPDATA, signed-in accounts, or actual launch settings.
use crate::preview_preferences_store::{Error, Language, Preferences, Snapshot, Store};
use crate::preview_window_preferences::Key;
use crate::{Shell, subdued};
use rune::El;
use std::path::Path;

pub(crate) struct Session {
    store: Store,
    confirmed: Snapshot,
    in_flight: bool,
    failed: bool,
}
impl Session {
    pub fn from_args() -> Result<Option<Self>, Error> {
        let mut path = None;
        for value in std::env::args_os().skip(1) {
            let Some(value) = value.to_str() else {
                continue;
            };
            if value == "--peaks-preview-prefs" {
                return Err(Error::UnsafePath);
            }
            let Some(relative) = value.strip_prefix("--peaks-preview-prefs=") else {
                continue;
            };
            if path.replace(relative.to_owned()).is_some() {
                return Err(Error::UnsafePath);
            }
        }
        let Some(path) = path else {
            return Ok(None);
        };
        let store = Store::open(Path::new(&path))?;
        let confirmed = store.load()?;
        Ok(Some(Self {
            store,
            confirmed,
            in_flight: false,
            failed: false,
        }))
    }
    pub fn preferences(&self) -> Preferences {
        self.confirmed.preferences()
    }
}
impl Shell {
    pub(crate) fn update_preview_language(&mut self, locale: usize) {
        if self.language == locale || Language::from_index(locale).is_none() {
            return;
        }
        self.poster.close();
        self.language = locale;
        self.save_preview_preferences();
    }
    pub(crate) fn save_preview_preferences(&mut self) {
        let Some(store) = self.preferences_lab.as_mut() else {
            return;
        };
        if store.in_flight || store.failed {
            return;
        }
        let Some(handle) = self.app_handle.clone() else {
            return;
        };
        let old = store.confirmed.preferences();
        let wanted = Preferences {
            language: Language::from_index(self.language).unwrap_or_default(),
            auto_lock: self.preview_lock_interval,
            mode: self.app_preferences.mode,
            reduce_motion: self.app_preferences.reduce_motion,
            start_minimized: self
                .window_controls
                .state()
                .map(|s| s.value(Key::StartMinimized))
                .unwrap_or(old.start_minimized),
            minimize_on_close: self
                .window_controls
                .state()
                .map(|s| s.value(Key::MinimizeOnClose))
                .unwrap_or(old.minimize_on_close),
        };
        if wanted == old {
            return;
        }
        let adapter = store.store.clone();
        let before = store.confirmed.clone();
        store.in_flight = true;
        if std::thread::Builder::new()
            .name("peaks-fixture-preferences".into())
            .spawn(move || {
                let saved = adapter.save(&before, wanted);
                handle.update_if(move |shell, _| {
                    let Some(session) = shell.preferences_lab.as_mut() else {
                        return false;
                    };
                    session.in_flight = false;
                    match saved {
                        Ok(snapshot) => {
                            session.confirmed = snapshot;
                            shell.save_preview_preferences();
                        }
                        Err(_) => session.failed = true,
                    }
                    true
                });
            })
            .is_err()
        {
            store.in_flight = false;
            store.failed = true;
        }
    }
}
pub(crate) fn status(s: &Shell) -> Option<El> {
    let lab = s.preferences_lab.as_ref()?;
    let l = s.language;
    let message = if lab.failed {
        [
            "Demo preferences were not saved. Nothing was overwritten.",
            "Préférences de démo non enregistrées. Aucune valeur n’a été écrasée.",
            "데모 설정을 저장하지 않았습니다. 변경된 기존 값은 없습니다.",
        ][l]
    } else if lab.in_flight {
        [
            "Saving the demo preferences",
            "Enregistrement du profil de démo",
            "데모 설정 저장 중",
        ][l]
    } else if lab.confirmed.persisted() {
        [
            "Demo preferences saved",
            "Préférences de démo enregistrées",
            "데모 설정 저장됨",
        ][l]
    } else {
        [
            "Isolated demo profile",
            "Profil de démo isolé",
            "격리된 데모 프로필",
        ][l]
    };
    Some(
        subdued(message)
            .key("preview-preferences-lab-status")
            .role("status"),
    )
}
