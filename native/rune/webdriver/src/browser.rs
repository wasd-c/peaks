//! Locate and launch an installed Edge or Chrome with a fresh temporary profile.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserError {
    UnsupportedChannel,
    Unavailable,
    InvalidProfile,
    LaunchFailed,
    LaunchTimeout,
}

pub struct BrowserProcess {
    child: Child,
    port: u16,
    ws_path: String,
}

// Interactive sign-in needs the installed browser's normal network and
// component services. Keep offline smoke-test switches out of user windows.
fn configure_browser(command: &mut Command, headless: bool) {
    command.args([
        "--no-first-run",
        "--no-default-browser-check",
        "--disable-background-mode",
        "--disable-sync",
        "--disable-extensions",
        // Keep a user-driven Riot sign-in window from advertising itself as a
        // WebDriver-controlled browser. Chrome enables this blink feature when
        // remote debugging is active, which makes Riot show captcha/refuse
        // otherwise valid credentials. Peaks never drives form input.
        "--disable-blink-features=AutomationControlled",
    ]);
    if headless {
        command.args([
            "--headless=new",
            "--disable-background-networking",
            "--disable-component-update",
            "--disable-default-apps",
            "--disable-features=Translate,MediaRouter,OptimizationHints",
            "--metrics-recording-only",
            "--disable-session-crashed-bubble",
            "--hide-crash-restore-bubble",
        ]);
    }
}

impl BrowserProcess {
    pub fn launch(
        channel: &str,
        profile: &Path,
        headless: bool,
        start_origin: Option<&str>,
        timeout: Duration,
    ) -> Result<Self, BrowserError> {
        let relative = match channel {
            "msedge" => "Microsoft/Edge/Application/msedge.exe",
            "chrome" => "Google/Chrome/Application/chrome.exe",
            _ => return Err(BrowserError::UnsupportedChannel),
        };
        validate_profile(profile)?;
        let executable = find_browser(relative)?;
        let mut command = Command::new(executable);
        command.arg("--remote-debugging-port=0");
        let mut profile_arg = OsString::from("--user-data-dir=");
        profile_arg.push(profile.as_os_str());
        command.arg(profile_arg);
        configure_browser(&mut command, headless);
        command.arg(start_origin.unwrap_or("about:blank"));
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command.spawn().map_err(|_| BrowserError::LaunchFailed)?;
        let deadline = Instant::now() + timeout;
        let marker = profile.join("DevToolsActivePort");
        let result = loop {
            match child.try_wait() {
                Ok(Some(_)) => break Err(BrowserError::LaunchFailed),
                Ok(None) => {}
                Err(_) => break Err(BrowserError::LaunchFailed),
            }
            if let Ok(text) = fs::read_to_string(&marker) {
                if let Some((port, ws_path)) = parse_devtools_active_port(&text) {
                    break Ok((port, ws_path));
                }
            }
            let now = Instant::now();
            if now >= deadline {
                break Err(BrowserError::LaunchTimeout);
            }
            thread::sleep((deadline - now).min(Duration::from_millis(50)));
        };
        match result {
            Ok((port, ws_path)) => Ok(Self {
                child,
                port,
                ws_path,
            }),
            Err(error) => {
                kill_force(&mut child);
                Err(error)
            }
        }
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn ws_path(&self) -> &str {
        &self.ws_path
    }

    pub fn is_exited(&mut self) -> bool {
        match self.child.try_wait() {
            Ok(Some(_)) => true,
            Ok(None) => false,
            Err(_) => true,
        }
    }

    fn wait_exit(&mut self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        loop {
            match self.child.try_wait() {
                Ok(Some(_)) => return true,
                Ok(None) => {}
                Err(_) => return true,
            }
            if Instant::now() >= deadline {
                return false;
            }
            thread::sleep(Duration::from_millis(25));
        }
    }

    /// Wait for a graceful Browser.close, then terminate only our browser tree.
    pub fn terminate(&mut self, wait: Duration) {
        if self.wait_exit(wait) {
            return;
        }
        kill_tree(&mut self.child);
    }
}

impl Drop for BrowserProcess {
    fn drop(&mut self) {
        if !self.is_exited() {
            kill_tree(&mut self.child);
        }
    }
}

fn kill_force(child: &mut Child) {
    kill_tree(child);
}

fn kill_tree(child: &mut Child) {
    if matches!(child.try_wait(), Ok(Some(_))) {
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &child.id().to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status();
        let deadline = Instant::now() + Duration::from_millis(1500);
        while Instant::now() < deadline {
            match child.try_wait() {
                Ok(Some(_)) => return,
                Ok(None) => thread::sleep(Duration::from_millis(25)),
                Err(_) => return,
            }
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

fn find_browser(relative: &str) -> Result<PathBuf, BrowserError> {
    for key in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        let Some(root) = std::env::var_os(key) else {
            continue;
        };
        let root = PathBuf::from(root);
        if !root.is_absolute() {
            continue;
        }
        let candidate = root.join(relative);
        if is_plain_file(&candidate) {
            return Ok(candidate);
        }
    }
    Err(BrowserError::Unavailable)
}

fn is_plain_file(path: &Path) -> bool {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return false;
    };
    metadata.is_file() && !is_link_or_reparse(&metadata)
}

fn validate_profile(profile: &Path) -> Result<(), BrowserError> {
    if !profile.is_absolute() || profile.as_os_str().is_empty() {
        return Err(BrowserError::InvalidProfile);
    }
    if profile.to_string_lossy().len() > 1024 {
        return Err(BrowserError::InvalidProfile);
    }
    for ancestor in profile.ancestors() {
        let metadata = fs::symlink_metadata(ancestor).map_err(|_| BrowserError::InvalidProfile)?;
        if is_link_or_reparse(&metadata) {
            return Err(BrowserError::InvalidProfile);
        }
    }
    let metadata = fs::symlink_metadata(profile).map_err(|_| BrowserError::InvalidProfile)?;
    if !metadata.is_dir() {
        return Err(BrowserError::InvalidProfile);
    }
    let canonical = fs::canonicalize(profile).map_err(|_| BrowserError::InvalidProfile)?;
    if !canonical.is_dir() {
        return Err(BrowserError::InvalidProfile);
    }
    let mut entries = fs::read_dir(profile).map_err(|_| BrowserError::InvalidProfile)?;
    if entries.next().is_some() {
        return Err(BrowserError::InvalidProfile);
    }
    Ok(())
}

fn is_link_or_reparse(metadata: &fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    false
}

fn parse_devtools_active_port(text: &str) -> Option<(u16, String)> {
    let mut lines = text.lines();
    let port_line = lines.next()?.trim();
    let path_line = lines.next()?.trim();
    let port: u16 = port_line.parse().ok()?;
    const PREFIX: &str = "/devtools/browser/";
    if port == 0
        || path_line.len() > 256
        || path_line.len() <= PREFIX.len()
        || !path_line.starts_with(PREFIX)
        || !path_line.bytes().all(|byte| byte.is_ascii_graphic())
    {
        return None;
    }
    Some((port, path_line.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interactive_windows_keep_browser_services_enabled() {
        for headless in [false, true] {
            let mut command = Command::new("fixture");
            configure_browser(&mut command, headless);
            let has = |flag: &str| command.get_args().any(|arg| arg == flag);
            assert!(has("--disable-sync"));
            assert!(has("--disable-extensions"));
            for flag in ["--headless=new", "--disable-background-networking", "--disable-component-update"] {
                assert_eq!(has(flag), headless);
            }
        }
    }

    #[test]
    fn browser_does_not_advertise_webdriver_automation_control() {
        for headless in [false, true] {
            let mut command = Command::new("fixture");
            configure_browser(&mut command, headless);
            assert!(command
                .get_args()
                .any(|arg| arg == "--disable-blink-features=AutomationControlled"));
        }
    }

    #[test]
    fn parses_complete_devtools_marker_only() {
        let complete = "51234\n/devtools/browser/6f0e6f9f-91d7-4d0c-9f4c-72b2a9d3b8a1\n";
        assert_eq!(
            parse_devtools_active_port(complete),
            Some((
                51234,
                "/devtools/browser/6f0e6f9f-91d7-4d0c-9f4c-72b2a9d3b8a1".to_owned()
            ))
        );
        assert_eq!(parse_devtools_active_port("51234"), None);
        assert_eq!(parse_devtools_active_port("0\n/devtools/browser/x\n"), None);
        assert_eq!(parse_devtools_active_port("51234\n/devtools/browser/\n"), None);
        assert_eq!(parse_devtools_active_port("51234\n/other\n"), None);
        assert_eq!(parse_devtools_active_port("notaport\n/devtools/browser/x\n"), None);
    }

    #[test]
    fn rejects_missing_relative_and_nonempty_profiles() {
        let relative = Path::new("relative-profile");
        assert_eq!(validate_profile(relative), Err(BrowserError::InvalidProfile));
        let base = std::env::temp_dir().join(format!(
            "peaks-webdriver-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir(&base).expect("create fixture");
        assert_eq!(validate_profile(&base), Ok(()));
        let nested = base.join("nested");
        assert_eq!(validate_profile(&nested), Err(BrowserError::InvalidProfile));
        fs::create_dir(&nested).expect("create nested");
        assert_eq!(validate_profile(&nested), Ok(()));
        fs::write(nested.join("cache"), b"fixture").expect("write fixture");
        assert_eq!(validate_profile(&nested), Err(BrowserError::InvalidProfile));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn discovery_never_falls_back_from_the_requested_channel() {
        let _ = find_browser("Microsoft/Edge/Application/msedge.exe");
        assert_eq!(find_browser("../unexpected"), Err(BrowserError::Unavailable));
    }
}
