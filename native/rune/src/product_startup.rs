//! Start-up policy for the disabled product entry. The current build does
//! not contain an issuer for an installed transport permit. A signed installer
//! and attested runtime bundle must precede any call to a process launcher.

/// One proof of independently validated installation. No public constructor,
/// conversion from a path/argument, test mint, or release flag exists.
///
/// ```compile_fail
/// use peaks_rune::product_startup::InstalledPermit;
/// let permit: InstalledPermit = std::path::PathBuf::new().into();
/// ```
pub struct InstalledPermit {
    #[cfg(windows)]
    installed_root: std::path::PathBuf,
    #[cfg(windows)]
    legacy_profile: std::path::PathBuf,
    _sealed: (),
}

#[cfg(windows)]
impl InstalledPermit {
    /// Narrow the released host to the root and canonical same-user legacy
    /// profile the future issuer verified. No path is accepted from argv.
    pub(crate) fn matches(&self, root: &std::path::Path, profile: &std::path::Path) -> bool {
        self.installed_root == root && self.legacy_profile == profile
    }

    /// Independent, non-secret UI settings may use only the attested local
    /// app-data parent of the legacy app's fixed Peaks/Peaks directory.
    /// This does not open the profile or accept a caller-selected path.
    #[cfg(feature = "product-installed-host")]
    pub(crate) fn ui_preferences_parent(&self) -> Option<&std::path::Path> {
        let profile = &self.legacy_profile;
        if profile.file_name()? != "Peaks" {
            return None;
        }
        let app = profile.parent()?;
        if app.file_name()? != "Peaks" {
            return None;
        }
        app.parent()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StartupRefusal {
    UnsupportedBuild,
    UnexpectedArgument,
    ProductNotEnabled,
}

impl StartupRefusal {
    pub const fn code(self) -> u8 {
        match self {
            Self::UnsupportedBuild => 2,
            Self::UnexpectedArgument => 3,
            Self::ProductNotEnabled => 4,
        }
    }
}

/// Target compatibility is not Authenticode or attestation. This assessment
/// never reads a filesystem, profile, environment variable or executable.
pub const fn startup_authority(
    release_windows_x64: bool,
    developer_features: bool,
    extra_args: bool,
) -> Result<InstalledPermit, StartupRefusal> {
    Err(if !release_windows_x64 || developer_features {
        StartupRefusal::UnsupportedBuild
    } else if extra_args {
        StartupRefusal::UnexpectedArgument
    } else {
        StartupRefusal::ProductNotEnabled
    })
}
