//! Packaged PeaksBridge launch configuration without launching a process.
//! The caller owns trust validation for the installed resources directory.

use std::{
    ffi::OsString,
    path::{Component, Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HostPlatform {
    Windows,
    MacOs,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BackendMode {
    Synthetic,
    Production,
}

#[derive(Debug, Eq, PartialEq)]
pub struct PackagedBackendPlan {
    pub program: PathBuf,
    pub resources: PathBuf,
    pub environment: [(&'static str, OsString); 3],
    pub remove_environment: [&'static str; 11],
    pub hide_console: bool,
}

impl PackagedBackendPlan {
    pub fn from_resources(
        resources: &Path,
        platform: HostPlatform,
        mode: BackendMode,
    ) -> Option<Self> {
        if !resources.is_absolute()
            || resources
                .components()
                .any(|c| matches!(c, Component::ParentDir))
        {
            return None;
        }
        let backend_name = match platform {
            HostPlatform::Windows => "PeaksBridge.exe",
            HostPlatform::MacOs => "PeaksBridge",
        };
        let demo = match mode {
            BackendMode::Synthetic => "1",
            BackendMode::Production => "0",
        };
        Some(Self {
            program: resources.join("backend").join(backend_name),
            resources: resources.to_path_buf(),
            // Rune's selected existing system-browser worker controls the
            // installed channel. Do not select a bundled or inherited cache.
            environment: [
                ("PEAKS_DEMO", demo.into()),
                ("PYTHONUTF8", "1".into()),
                ("PYTHONIOENCODING", "utf-8".into()),
            ],
            remove_environment: [
                "PLAYWRIGHT_BROWSERS_PATH",
                "PLAYWRIGHT_NODEJS_PATH",
                "PEAKS_PYTHON",
                "PEAKS_PACKAGING_BROWSER_SMOKE",
                "PEAKS_DEMO_UNLOCKED",
                "PEAKS_ONBOARD_PREVIEW",
                "PYTHONHOME",
                "PYTHONPATH",
                "WIN_PD_OVERRIDE_LOCAL_APPDATA",
                "WIN_PD_OVERRIDE_APPDATA",
                "PYTHON_KEYRING_BACKEND",
            ],
            hide_console: matches!(platform, HostPlatform::Windows),
        })
    }
}

/// Directory overrides in platformdirs and property overrides in keyring
/// are dynamic names, not an exhaustive fixed list. Windows variable names
/// are case-insensitive; keyring 25.7 also matches its marker mid-name.
#[cfg(any(
    test,
    all(
        feature = "packaged-sidecar",
        any(target_os = "windows", target_os = "macos")
    )
))]
pub(crate) fn redirects_windows_profile_or_keyring(name: &std::ffi::OsStr) -> bool {
    let name = name.to_string_lossy().to_ascii_uppercase();
    name.starts_with("WIN_PD_OVERRIDE_")
        || name == "PYTHON_KEYRING_BACKEND"
        || name.contains("KEYRING_PROPERTY_")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeMap, env};

    #[test]
    fn uses_exact_packaged_windows_binary_and_bundled_browser_tree() {
        let resources = env::temp_dir().join("Peaks Rune Preview").join("resources");
        let p = PackagedBackendPlan::from_resources(
            &resources,
            HostPlatform::Windows,
            BackendMode::Synthetic,
        )
        .unwrap();
        assert_eq!(p.program, resources.join("backend").join("PeaksBridge.exe"));
        assert_eq!(p.resources, resources);
        let env: BTreeMap<_, _> = p.environment.into_iter().collect();
        assert_eq!(env["PEAKS_DEMO"], "1");
        assert_eq!(env["PYTHONUTF8"], "1");
        assert_eq!(env["PYTHONIOENCODING"], "utf-8");
        assert!(!env.contains_key("PLAYWRIGHT_BROWSERS_PATH"));
        assert!(p.remove_environment.contains(&"PLAYWRIGHT_BROWSERS_PATH"));
        assert!(p.remove_environment.contains(&"PLAYWRIGHT_NODEJS_PATH"));
        assert!(p.remove_environment.contains(&"PEAKS_PYTHON"));
        assert!(p.remove_environment.contains(&"PYTHONPATH"));
        assert!(p.remove_environment.contains(&"PEAKS_DEMO_UNLOCKED"));
        assert!(p.hide_console);
    }

    #[test]
    fn production_uses_the_system_browser_worker_without_environment_overrides() {
        let resources = env::temp_dir().join("Peaks").join("resources");
        let plan = PackagedBackendPlan::from_resources(
            &resources, HostPlatform::Windows, BackendMode::Production,
        ).unwrap();
        let env: BTreeMap<_, _> = plan.environment.into_iter().collect();
        assert!(!env.contains_key("PLAYWRIGHT_BROWSERS_PATH"));
        // The inherited overrides are removed; the worker selects its
        // existing installed browser channel, not a path from the host env.
        assert!(plan.remove_environment.contains(&"PLAYWRIGHT_BROWSERS_PATH"));
        assert!(plan.remove_environment.contains(&"PLAYWRIGHT_NODEJS_PATH"));
        assert_eq!(env["PEAKS_DEMO"], "0");
    }

    #[test]
    fn refuses_profile_and_keyring_override_names_at_the_windows_boundary() {
        let p = PackagedBackendPlan::from_resources(
            &env::temp_dir(),
            HostPlatform::Windows,
            BackendMode::Production,
        )
        .unwrap();
        for key in [
            "WIN_PD_OVERRIDE_LOCAL_APPDATA",
            "WIN_PD_OVERRIDE_APPDATA",
            "PYTHON_KEYRING_BACKEND",
        ] {
            assert!(p.remove_environment.contains(&key));
        }
        for key in [
            "win_pd_override_local_appdata",
            "WIN_PD_OVERRIDE_APPDATA",
            "WIN_PD_OVERRIDE_PERSONAL",
            "Python_Keyring_Backend",
            "KEYRING_PROPERTY_KEYRING_PATH",
            "OTHER_keyring_property_filename",
        ] {
            assert!(redirects_windows_profile_or_keyring(std::ffi::OsStr::new(
                key
            )));
        }
        for key in [
            "LOCALAPPDATA",
            "APPDATA",
            "SystemRoot",
            "PEAKS_DEMO",
            "KEYRING_PROPERTIES",
        ] {
            assert!(!redirects_windows_profile_or_keyring(std::ffi::OsStr::new(
                key
            )));
        }
    }

    #[test]
    fn mac_uses_bundle_resources_not_path_and_leaves_test_mode_disabled() {
        let resources = env::temp_dir()
            .join("Peaks.app")
            .join("Contents")
            .join("Resources");
        let p = PackagedBackendPlan::from_resources(
            &resources,
            HostPlatform::MacOs,
            BackendMode::Production,
        )
        .unwrap();
        assert_eq!(p.program, resources.join("backend").join("PeaksBridge"));
        assert_eq!(p.environment[0].1, "0");
        assert!(!p.hide_console);
    }

    #[test]
    fn refuses_ambiguous_or_parent_traversing_roots() {
        for resources in [
            PathBuf::from("resources"),
            env::temp_dir().join("outside").join("..").join("resources"),
        ] {
            assert!(
                PackagedBackendPlan::from_resources(
                    &resources,
                    HostPlatform::Windows,
                    BackendMode::Synthetic
                )
                .is_none()
            );
        }
    }
}
