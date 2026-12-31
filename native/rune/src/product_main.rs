//! Separate product entry point. The optional installed host starts only
//! with a permit from the attestation authority. It never uses the preview.
//! No permit issuer is shipped until packaging and migration are validated.
#![forbid(unsafe_code)]
#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

#[cfg(all(
    not(test),
    any(
        feature = "preview-ui",
        all(feature = "product-read-ui", not(feature = "product-installed-host")),
        feature = "windows-shell-preview",
        feature = "qa-native",
        feature = "qa-packaged-bridge",
        feature = "qa-product-reader",
        feature = "qa-demo-archive-reader",
        feature = "qa-product-boot-tests",
        feature = "qa-dev-reader"
    )
))]
compile_error!(
    "Build the disabled product entry with --no-default-features --features product-entry; preview and QA must remain separate."
);

#[cfg(any(test, not(all(windows, feature = "product-installed-host"))))]
use peaks_rune::product_startup::StartupRefusal;
use peaks_rune::product_startup::startup_authority;
use std::process::ExitCode;

const DEVELOPER_FEATURES: bool = cfg!(any(
    feature = "preview-ui",
    all(
        feature = "product-read-ui",
        not(feature = "product-installed-host")
    ),
    feature = "windows-shell-preview",
    feature = "qa-native",
    feature = "qa-packaged-bridge",
    feature = "qa-product-reader",
    feature = "qa-demo-archive-reader",
    feature = "qa-product-boot-tests",
    feature = "qa-dev-reader"
));

fn main() -> ExitCode {
    // Target compatibility is not Authenticode or release attestation. The
    // normal path still refuses boot and never instantiates ProductWorker.
    let release_windows_x64 = cfg!(all(windows, target_arch = "x86_64", not(debug_assertions)));
    match startup_authority(
        release_windows_x64,
        DEVELOPER_FEATURES,
        std::env::args_os().nth(1).is_some(),
    ) {
        Ok(permit) => run_installed(permit),
        Err(refusal) => {
            // No arguments, IDs, system paths, or profile contents on stderr.
            eprintln!("This Peaks native product build is not enabled.");
            #[cfg(all(windows, feature = "product-installed-host", not(test)))]
            if refusal == peaks_rune::product_startup::StartupRefusal::ProductNotEnabled {
                use peaks_rune::{product_read_view::Locale, product_startup_notice::notice_app};
                // Preserve authority and the refusal exit code even if the display fails.
                // No Reader, permit issuer, process or profile is constructed.
                let _ = notice_app(Locale::from_preferred_languages(rune::system_languages())).try_run();
            }
            ExitCode::from(refusal.code())
        }
    }
}

fn run_installed(permit: peaks_rune::product_startup::InstalledPermit) -> ExitCode {
    #[cfg(all(windows, feature = "product-installed-host", not(test)))]
    {
        use peaks_rune::{locked_product_host::installed_app, product_read_view::Locale};
        installed_app(permit, Locale::from_preferred_languages(rune::system_languages())).run();
        ExitCode::SUCCESS
    }
    #[cfg(not(all(windows, feature = "product-installed-host", not(test))))]
    {
        drop(permit);
        ExitCode::from(StartupRefusal::UnsupportedBuild.code())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn production_entry_has_no_success_in_any_build_or_argument_combination() {
        for target in [false, true] {
            for development in [false, true] {
                for args in [false, true] {
                    assert!(startup_authority(target, development, args).is_err());
                }
            }
        }
        assert_eq!(
            startup_authority(true, false, false).err(),
            Some(StartupRefusal::ProductNotEnabled)
        );
    }

    #[test]
    fn release_with_developer_features_or_arguments_never_selects_another_host() {
        assert_eq!(
            startup_authority(true, true, false).err(),
            Some(StartupRefusal::UnsupportedBuild)
        );
        assert_eq!(
            startup_authority(true, false, true).err(),
            Some(StartupRefusal::UnexpectedArgument)
        );
        assert_eq!(
            startup_authority(false, false, false).err(),
            Some(StartupRefusal::UnsupportedBuild)
        );
    }

    #[cfg(feature = "qa-product-boot-tests")]
    #[test]
    fn disabled_product_entry_composes_only_the_unavailable_native_workspace() {
        use peaks_rune::{locked_product_host::dormant_app, product_read_view::Locale};
        use rune::{Env, rune_a11y::Action};

        assert!(startup_authority(true, false, false).is_err());
        let mut rt = dormant_app(Locale::Fr).headless_runtime(
            (1080., 680.),
            Env {
                system_dark: true,
                scale: 1.,
            },
        );
        rt.step_headless(0.);
        assert!(rt.find("product-unavailable").is_some());
        assert!(rt.find("product-reader-root").is_some());
        assert!(!rt.accessibility_action("product-refresh", Action::Click, None));
        assert!(rt.state.take_job().is_none());
        for hidden in [
            "product-accounts",
            "product-report",
            "product-open-watchlist",
            "product-watchlist",
            "product-open-search",
            "product-search",
            "preview-lock",
            "preview-release-notes",
        ] {
            assert!(rt.find(hidden).is_none());
        }
    }
}
