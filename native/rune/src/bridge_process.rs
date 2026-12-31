//! Packaged sidecar process adapter. Production supplies installer-trusted
//! resources. Only the separate Windows QA command can select synthetic mode;
//! the renderer has no route to this adapter.

use crate::bridge_client::{BridgeClient, BridgeCodec, BridgeError, CloseMode};
use std::{
    io::BufReader,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

#[cfg(any(
    test,
    all(
        feature = "packaged-sidecar",
        any(target_os = "windows", target_os = "macos")
    )
))]
use crate::backend_launch::{
    BackendMode, HostPlatform, PackagedBackendPlan, redirects_windows_profile_or_keyring,
};
#[cfg(any(
    test,
    all(
        feature = "packaged-sidecar",
        any(target_os = "windows", target_os = "macos")
    )
))]
use std::{fs, path::Path};

// The unmodified Python bridge closes its browser/context in the finally
// block of main() when stdin reaches EOF. Do not send an invented shutdown
// command or kill a healthy peer before it gets to that block.
const EOF_GRACE: Duration = Duration::from_secs(2);

struct OwnedChild(Child);

impl OwnedChild {
    fn finish(mut self, mode: CloseMode) {
        if mode == CloseMode::Orderly {
            let end = Instant::now() + EOF_GRACE;
            loop {
                match self.0.try_wait() {
                    Ok(Some(_)) => return, // Reaped; Drop has nothing to do.
                    Ok(None) if Instant::now() < end => thread::sleep(Duration::from_millis(10)),
                    _ => break,
                }
            }
        }
        // Drop also covers launch/pipe setup failures and the bounded fallback.
    }
}

impl Drop for OwnedChild {
    fn drop(&mut self) {
        if let Ok(Some(_)) = self.0.try_wait() {
            return; // Already exited and reaped.
        }
        if self.0.kill().is_ok() {
            let _ = self.0.wait();
        } else {
            // A peer may have exited between try_wait and kill. Reap an
            // already dead child without waiting indefinitely if kill failed.
            let _ = self.0.try_wait();
        }
    }
}

fn launch<C: BridgeCodec>(mut command: Command, codec: C) -> Result<BridgeClient<C>, BridgeError> {
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        // Output on stderr may contain credentials or profile paths.
        .stderr(Stdio::null());
    let mut child = OwnedChild(command.spawn().map_err(|_| BridgeError::Unavailable)?);
    let stdin = child.0.stdin.take().ok_or(BridgeError::Unavailable)?;
    let stdout = child.0.stdout.take().ok_or(BridgeError::Unavailable)?;
    BridgeClient::start_with_shutdown(
        BufReader::new(stdout),
        stdin,
        move |mode| child.finish(mode),
        codec,
    )
}

/// Private launch primitive used only after the installed host has authority.
/// QA makes its own synthetic process without reaching this entry.
#[cfg(all(windows, feature = "product-bridge"))]
pub(crate) fn launch_packaged<C: BridgeCodec>(
    installed_resources: &Path,
    codec: C,
) -> Result<BridgeClient<C>, BridgeError> {
    let command = packaged_command(installed_resources, HostPlatform::Windows)?;
    launch(command, codec)
}

#[cfg(any(test, all(windows, feature = "product-bridge")))]
fn packaged_command(resources: &Path, platform: HostPlatform) -> Result<Command, BridgeError> {
    prepare_command(resources, platform, BackendMode::Production, None)
}

fn prepare_command(
    resources: &Path,
    platform: HostPlatform,
    mode: BackendMode,
    lab_home: Option<&Path>,
) -> Result<Command, BridgeError> {
    // Reject relative and traversing paths before canonicalizing. A binary
    // under a redirected backend directory must not escape trusted resources.
    let requested = PackagedBackendPlan::from_resources(resources, platform, mode)
        .ok_or(BridgeError::Unavailable)?;
    let canonical_root =
        fs::canonicalize(requested.resources).map_err(|_| BridgeError::Unavailable)?;
    let plan = PackagedBackendPlan::from_resources(&canonical_root, platform, mode)
        .ok_or(BridgeError::Unavailable)?;
    let executable = fs::canonicalize(&plan.program).map_err(|_| BridgeError::Unavailable)?;
    if executable != plan.program || !executable.is_file() {
        return Err(BridgeError::Unavailable);
    }

    let mut command = Command::new(executable);
    command.current_dir(&plan.resources);
    if let Some(home) = lab_home {
        command
            .env_clear()
            .env("PEAKS_DEMO", "1")
            // No injected Python modules, Windows profile, browser override,
            // telemetry credentials, or child-provided PATH.
            .env(
                "SystemRoot",
                std::env::var_os("SystemRoot").ok_or(BridgeError::Unavailable)?,
            );
        for (key, dir) in [
            ("APPDATA", "roaming"),
            ("LOCALAPPDATA", "local"),
            ("HOME", "home"),
            ("USERPROFILE", "home"),
            ("TEMP", "tmp"),
            ("TMP", "tmp"),
        ] {
            command.env(key, home.join(dir));
        }
    }
    for name in plan.remove_environment {
        command.env_remove(name);
    }
    if lab_home.is_none() && matches!(platform, HostPlatform::Windows) {
        // Strip override families without changing the parent's environment
        // or inspecting their values. QA already starts with env_clear.
        omit_windows_profile_overrides(&mut command, std::env::vars_os().map(|(name, _)| name));
    }
    for (name, value) in plan.environment {
        command.env(name, value);
    }
    #[cfg(target_os = "windows")]
    if plan.hide_console {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x4000;
        let flags = if lab_home.is_some() {
            CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS
        } else {
            CREATE_NO_WINDOW
        };
        command.creation_flags(flags);
    }
    Ok(command)
}

fn omit_windows_profile_overrides(
    command: &mut Command,
    inherited_names: impl IntoIterator<Item = std::ffi::OsString>,
) {
    for name in inherited_names {
        if redirects_windows_profile_or_keyring(&name) {
            command.env_remove(name);
        }
    }
}

#[cfg(all(windows, feature = "qa-packaged-bridge"))]
#[path = "bridge_packaged_smoke.rs"]
mod smoke;
#[cfg(all(windows, feature = "qa-packaged-bridge"))]
pub use smoke::verify_packaged_fixture;

#[cfg(all(test, feature = "bridge-json"))]
#[path = "bridge_process_tests.rs"]
mod tests;
