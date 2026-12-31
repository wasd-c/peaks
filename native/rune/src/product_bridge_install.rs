//! Release-only launcher for a previously attested, fixed Windows bundle.
use super::{ProductGate, ProductWorker, Request, lock};
use crate::{
    bridge_client::BridgeError, bridge_json::JsonBridgeCodec, product_startup::InstalledPermit,
};
use serde_json::Value;

impl ProductWorker {
    /// Release-host hook. The fixed layout and same-user profile must already have been
    /// attested by the installer; the name is not an Authenticode validation.
    /// Never bootstrap this worker from an arbitrary renderer-supplied path.
    pub fn from_running_product(
        host: &ProductGate,
        permit: InstalledPermit,
    ) -> Result<Self, BridgeError> {
        let binary = std::env::current_exe().map_err(|_| BridgeError::Unavailable)?;
        if binary.file_name() != Some(std::ffi::OsStr::new("Peaks.exe")) {
            return Err(BridgeError::Unavailable);
        }
        let parent = std::fs::canonicalize(binary.parent().ok_or(BridgeError::Unavailable)?)
            .map_err(|_| BridgeError::Unavailable)?;
        if !matches!(parent.components().next(), Some(std::path::Component::Prefix(prefix))
               if matches!(prefix.kind(), std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_)))
        {
            return Err(BridgeError::Unavailable);
        }
        // Preserve the Python sidecar's platformdirs("Peaks", "Peaks")
        // target. Never bootstrap an empty profile or substitute a test path.
        // Confirm the inherited environment still points to the exact
        // attested profile, before touching the bridge or process manager.
        let local = std::env::var_os("LOCALAPPDATA").ok_or(BridgeError::Unavailable)?;
        let local = std::path::PathBuf::from(local);
        if !matches!(local.components().next(), Some(std::path::Component::Prefix(prefix))
               if matches!(prefix.kind(), std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_)))
        {
            return Err(BridgeError::Unavailable);
        }
        let local = std::fs::canonicalize(local).map_err(|_| BridgeError::Unavailable)?;
        let profile = local.join("Peaks").join("Peaks");
        if !permit.matches(&parent, &profile)
            || std::fs::canonicalize(&profile).map_err(|_| BridgeError::Unavailable)? != profile
            || !profile.is_dir()
        {
            return Err(BridgeError::Unavailable);
        }
        let resources = parent.join("resources");
        verify_runtime_manifest(&resources)?;
        {
            let mut gate = lock(&host.0)?;
            if gate.shutdown
                || gate.transport_claimed
                || gate.pending[Request::State.slot() as usize].is_none()
            {
                return Err(BridgeError::Closed);
            }
            gate.transport_claimed = true;
        }
        match crate::bridge_process::launch_packaged(&resources, JsonBridgeCodec) {
            Ok(client) => Ok(Self::new(client, host)),
            Err(error) => {
                if let Ok(mut gate) = lock(&host.0) {
                    gate.transport_claimed = false;
                }
                Err(error)
            }
        }
    }
}

fn verify_runtime_manifest(resources: &std::path::Path) -> Result<(), BridgeError> {
    use std::{fs, io::Read};
    let io_error = |_| BridgeError::Unavailable;
    if fs::canonicalize(resources).map_err(io_error)? != resources {
        return Err(BridgeError::Unavailable);
    }
    let manifest = resources.join("runtime-manifest.json");
    if fs::canonicalize(&manifest).map_err(io_error)? != manifest {
        return Err(BridgeError::Unavailable);
    }
    let file = fs::File::open(&manifest).map_err(io_error)?;
    if !file.metadata().map_err(io_error)?.is_file() {
        return Err(BridgeError::Unavailable);
    }
    let mut bytes = Vec::new();
    file.take(32 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(io_error)?;
    if bytes.len() > 32 * 1024 {
        return Err(BridgeError::InvalidResponse);
    }
    let manifest: Value =
        serde_json::from_slice(&bytes).map_err(|_| BridgeError::InvalidResponse)?;
    if !system_manifest(&manifest) {
        return Err(BridgeError::InvalidResponse);
    }
    // This is a package-shape guard inside the already permitted host, not
    // the trust issuer. The release attestation must additionally cover the
    // full payload, signatures and profile. Refuse linked paths and missing
    // runtime components instead of allowing an implicit browser download.
    for path in [
        "backend/PeaksBridge.exe",
        "backend/_internal/peaks-webdriver.exe",
    ] {
        let expected = resources.join(path);
        if fs::canonicalize(&expected).map_err(io_error)? != expected || !expected.is_file() {
            return Err(BridgeError::Unavailable);
        }
    }
    // The chosen Rune packaging profile must not include the old bundled
    // driver/browser tree; keep that separate in the Electron distribution.
    if fs::symlink_metadata(resources.join("patchright-browsers")).is_ok()
        || fs::symlink_metadata(resources.join("backend/_internal/patchright")).is_ok()
        || fs::symlink_metadata(resources.join("backend/_internal/playwright")).is_ok()
    {
        return Err(BridgeError::InvalidResponse);
    }
    Ok(())
}

fn system_manifest(manifest: &Value) -> bool {
    let browser = &manifest["browser"];
    manifest["platform"] == "win32"
        && manifest["backend"] == "backend/PeaksBridge.exe"
        && matches!(manifest["machine"].as_str(), Some("AMD64" | "x86_64"))
        && browser.as_object().is_some_and(|fields| fields.len() == 3)
        && browser["mode"] == "system"
        && browser["driver"] == "peaks-webdriver"
        && browser["driverVersion"] == "0.1.0"
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn normal_product_accepts_the_selected_system_runtime_manifest_only() {
        let good = json!({
            "backend": "backend/PeaksBridge.exe", "platform": "win32", "machine": "AMD64",
            "browser": {"mode": "system", "driver": "peaks-webdriver", "driverVersion": "0.1.0"}
        });
        assert!(system_manifest(&good));
        for field in ["mode", "driver", "driverVersion"] {
            let mut bad = good.clone();
            bad["browser"][field] = json!("0");
            assert!(!system_manifest(&bad));
        }
        let mut bad = good.clone();
        bad["browser"]["patchrightVersion"] = json!("1.62.3");
        assert!(!system_manifest(&bad));
        let mut bad = good;
        bad["browser"] = json!({"mode": "system", "playwrightVersion": "1.66.0"});
        assert!(!system_manifest(&bad));
    }
}
