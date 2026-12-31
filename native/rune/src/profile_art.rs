//! Profile thumbnails belong to the same lifetime as the rest of the profile.
//! Decode once on first navigation; the frame itself never waits for a decoder.
use crate::{Route, Shell};
use rune::{Image, ImageCache};
use std::sync::Arc;

pub(crate) mod valorant_maps;

#[derive(Default, Debug, PartialEq, Eq)]
enum Phase {
    #[default]
    Idle,
    Pending,
    Ready,
}

#[derive(Default)]
pub(crate) struct Batch<T> {
    pub(crate) images: T,
    phase: Phase,
}

impl<T: Send + 'static> Batch<T> {
    fn begin(&mut self) -> bool {
        if self.phase != Phase::Idle {
            return false;
        }
        self.phase = Phase::Pending;
        true
    }

    pub(crate) fn request(shell: &mut Shell, slot: fn(&mut Shell) -> &mut Self, load: fn() -> T) {
        let Some(handle) = shell.app_handle.clone() else {
            return;
        };
        let epoch = shell.vault_epoch;
        let route = shell.route;
        let batch = slot(shell);
        if !batch.begin() {
            return;
        }
        let worker = std::thread::Builder::new()
            .name("peaks-profile-art".into())
            .spawn(move || {
                let ready = load();
                handle.update_if(move |s, _| {
                    publish(s, epoch, route, |s| {
                        let dest = slot(s);
                        dest.images = ready;
                        dest.phase = Phase::Ready;
                    })
                });
            });
        if worker.is_err() {
            // Keep the frame usable. A later navigation can retry.
            batch.phase = Phase::Idle;
        }
    }
}

fn publish(shell: &mut Shell, epoch: u64, route: Route, install: impl FnOnce(&mut Shell)) -> bool {
    // Check *before* touching any Deferred<T>: a stale completion must not
    // recreate a profile after a lock or a change of privacy mode.
    if shell.vault_epoch != epoch || shell.is_locked() || shell.accounts.private_mode() {
        return false;
    }
    install(shell);
    shell.route == route
}

pub(crate) fn decode<const N: usize>(assets: [(&'static [u8], f32); N]) -> [Option<Image>; N] {
    let cache = ImageCache::new(Arc::new(|| {}));
    let jobs = assets.map(|(bytes, side)| cache.load_scaled(bytes, side, 2.0));
    jobs.map(|image| image.wait().is_ok().then_some(image))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn revisiting_does_not_duplicate_a_batch() {
        let mut batch = Batch::<()>::default();
        assert!(batch.begin());
        assert!(!batch.begin());
        batch.phase = Phase::Ready;
        assert!(!batch.begin());
    }

    #[test]
    fn a_hidden_profile_may_finish_without_refreshing_the_visible_route() {
        let mut s = Shell::default();
        let epoch = s.vault_epoch;
        let mut installed = 0;
        assert!(!publish(&mut s, epoch, Route::TftProfile, |_| installed += 1));
        s.navigate(Route::TftProfile);
        assert!(publish(&mut s, epoch, Route::TftProfile, |_| installed += 1));
        assert_eq!(installed, 2);
    }

    #[test]
    fn late_art_cannot_repopulate_a_discarded_profile() {
        let mut s = Shell::default();
        let old = s.vault_epoch;
        s.set_preview_private(true);
        s.set_preview_private(false);
        s.navigate(Route::LeagueProfile);
        assert!(!publish(&mut s, old, Route::LeagueProfile, |_| panic!(
            "stale art"
        )));
        let old = s.vault_epoch;
        s.set_preview_locked(true);
        s.set_preview_locked(false);
        assert!(!publish(&mut s, old, Route::TftProfile, |_| panic!(
            "stale art"
        )));
    }
}
