//! Preview composition and launch only; route and domain state stay in Shell.
#[cfg(all(windows, any(debug_assertions, feature = "qa-native")))]
use crate::active_qa;
use crate::{
    Shell, account_view, post_match_preview::FixtureTimeline, preview_accounts,
    preview_app_preferences, preview_mode::PreviewMode, preview_onboarding,
    preview_preferences_flow, preview_updates_flow, preview_window_preferences, view,
};
use rune::{App, AppSpec};

#[cfg(test)]
pub(super) fn preview_app() -> App<Shell> {
    preview_app_with_preferences(None, preview_updates_flow::Startup::default())
}

pub(super) fn preview_app_with_preferences(
    storage: Option<preview_preferences_flow::Session>,
    update_scenario: preview_updates_flow::Startup,
) -> App<Shell> {
    preview_app_in_population(
        storage,
        update_scenario,
        preview_accounts::Population::Seeded,
    )
}
pub(super) fn preview_app_in_population(
    storage: Option<preview_preferences_flow::Session>,
    update_scenario: preview_updates_flow::Startup,
    population: preview_accounts::Population,
) -> App<Shell> {
    preview_app_in_fixture(
        storage,
        update_scenario,
        population,
        FixtureTimeline::Present,
    )
}

pub(super) fn preview_app_in_fixture(
    storage: Option<preview_preferences_flow::Session>,
    update_scenario: preview_updates_flow::Startup,
    population: preview_accounts::Population,
    recap_fixture: FixtureTimeline,
) -> App<Shell> {
    workspace_app(storage, update_scenario, population, recap_fixture, None)
}

fn workspace_app(
    storage: Option<preview_preferences_flow::Session>,
    update_scenario: preview_updates_flow::Startup,
    population: preview_accounts::Population,
    recap_fixture: FixtureTimeline,
    poster_lab: Option<crate::preview_export_store::Folder>,
) -> App<Shell> {
    let init: fn() -> Shell = match population {
        preview_accounts::Population::Seeded => Shell::default,
        preview_accounts::Population::Empty => || Shell {
            accounts: account_view::State::with_population(preview_accounts::Population::Empty),
            ..Shell::default()
        },
    };
    let app = App::new(AppSpec::new(
        "Peaks Rune - aperçu local",
        (1080.0, 680.0),
        init,
        view,
    ));
    let handle = app.handle();
    app.init(move || {
        if population.seeded() {
        let artwork_handle=handle.clone();
        let _=std::thread::Builder::new().name("peaks-account-art".into()).spawn(move || {
            let art=account_view::Artwork::load();
            artwork_handle.update_if(move |s,_| {
                s.accounts.install_art(art);
                !s.is_locked()
            });
        });
        }
        let mut shell=Shell { app_handle: Some(handle), recap_fixture, accounts:account_view::State::with_population(population), updates:preview_updates_flow::State::new(update_scenario), ..Shell::default() };
        shell.poster.set_destination(poster_lab);
        shell.discord.set_unlocked(!shell.is_locked());
        if let Some(profile)=storage {
            let p=profile.preferences();
            shell.language=p.language.index();
            shell.app_preferences=preview_app_preferences::Preferences {mode:p.mode,reduce_motion:p.reduce_motion};
            shell.preview_lock_interval=p.auto_lock;
            shell.window_fixture=preview_window_preferences::Fixture::from_saved(cfg!(windows),false,
                Some(&serde_json::json!({"startMinimized":p.start_minimized,"minimizeOnClose":p.minimize_on_close})));
            shell.preferences_lab=Some(Box::new(profile));
        }
        shell
    })
}

fn first_run_app() -> App<Shell> {
    let app = App::new(AppSpec::new(
        "Peaks Rune - accueil fictif",
        (1280., 720.),
        Shell::default,
        |s, _| preview_onboarding::view(s),
    ));
    let handle = app.handle();
    app.init(move || {
        let _ = std::thread::Builder::new()
            .name("peaks-demo-welcome-art".into())
            .spawn(move || {
                let art = preview_onboarding::State::load_art();
                handle.update_if(move |s, _| {
                    let ready = art.is_some();
                    s.onboarding.install_art(art);
                    ready
                });
            });
        // No app handle in this Shell; no bridge or settings persistence.
        Shell::default()
    })
}

pub(super) fn launch() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match PreviewMode::parse(&args) {
        Ok(PreviewMode::FirstRun) => {
            // Invoke Rune directly: no shell/tray/instance coordination.
            first_run_app().run();
            return;
        }
        Ok(PreviewMode::EmptyAccounts) => {
            preview_app_in_population(
                None,
                Default::default(),
                preview_accounts::Population::Empty,
            )
            .run();
            return;
        }
        Ok(PreviewMode::RecapSummary) => {
            preview_app_in_fixture(
                None,
                Default::default(),
                preview_accounts::Population::Seeded,
                FixtureTimeline::Unavailable,
            )
            .run();
            return;
        }
        Ok(PreviewMode::ReleaseNotesReference) => {
            // Explicit archived content on an isolated desk; no feed/installer.
            preview_app_with_preferences(
                None,
                preview_updates_flow::Startup::release_notes_reference(),
            )
            .run();
            return;
        }
        Ok(PreviewMode::PosterOutput(profile)) => {
            if !cfg!(all(windows, any(debug_assertions, feature = "qa-native")))
                || !crate::preview_mode::poster_headless_args(&args)
                || !rune::tooling::is_headless()
            {
                eprintln!("Peaks Rune: poster output requires a headless Windows QA build");
                std::process::exit(2);
            }
            let folder = match crate::preview_export_store::Folder::open(&profile) {
                Ok(folder) => folder,
                Err(_) => {
                    eprintln!("Peaks Rune: invalid disposable poster profile");
                    std::process::exit(2);
                }
            };
            workspace_app(
                None,
                Default::default(),
                preview_accounts::Population::Seeded,
                FixtureTimeline::Present,
                Some(folder),
            ).run();
            return;
        }
        Ok(PreviewMode::Standard) => {}
        Err(_) => {
            eprintln!("Peaks Rune: an isolated preview must run without other Peaks flags");
            std::process::exit(2);
        }
    }
    let update_scenario = match preview_updates_flow::startup(std::env::args_os()) {
        Ok(value) => value,
        Err(()) => {
            eprintln!("Peaks Rune: invalid isolated update fixture");
            std::process::exit(2);
        }
    };
    let storage = match preview_preferences_flow::Session::from_args() {
        Ok(storage) => storage,
        Err(error) => {
            eprintln!("Peaks Rune: isolated preferences unavailable ({error:?})");
            std::process::exit(2);
        }
    };
    #[cfg(all(windows, any(debug_assertions, feature = "qa-native")))]
    if active_qa::requested() {
        if let Err(error) = active_qa::run(preview_app_with_preferences(storage, update_scenario)) {
            eprintln!("Peaks isolated active QA: {error}");
            std::process::exit(2);
        }
        return;
    }
    #[cfg(all(windows, feature = "windows-shell-preview"))]
    {
        use peaks_rune::windows_shell::{WindowBehavior, win32};
        if let Err(error) = win32::run_preview(
            preview_app_with_preferences(storage, update_scenario),
            "fr",
            WindowBehavior::default(),
        ) {
            eprintln!("Peaks Rune: {error}");
        }
    }
    #[cfg(not(all(windows, feature = "windows-shell-preview")))]
    preview_app_with_preferences(storage, update_scenario).run();
}
