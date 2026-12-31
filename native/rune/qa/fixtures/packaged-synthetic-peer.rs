#![forbid(unsafe_code)]
//! Only the two synthetic, read-only messages from the pinned packaged QA CLI.
use serde_json::{Value,json};
use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};

const DROP: [&str; 7] = [
    "PEAKS_PYTHON", "PEAKS_PACKAGING_BROWSER_SMOKE", "PEAKS_DEMO_UNLOCKED",
    "PEAKS_ONBOARD_PREVIEW", "PYTHONHOME", "PYTHONPATH", "PEAKS_FAKE_INHERITANCE_CANARY",
];

fn local_path(value: &Path) -> String {
    value.to_string_lossy().trim_start_matches(r"\\?\").to_ascii_lowercase()
}

fn run() -> Option<()> {
    let resources = std::env::current_dir().ok()?;
    let profile = resources.parent()?;
    if !profile.file_name()?.to_str()?.starts_with("fake-pipe-")
        || std::env::var("PEAKS_DEMO").ok()?.as_str() != "1"
        || std::env::var("PYTHONUTF8").ok()?.as_str() != "1"
        || std::env::var("PYTHONIOENCODING").ok()?.as_str() != "utf-8"
        || DROP.iter().any(|key| std::env::var_os(key).is_some())
        || std::env::args_os().count() != 1
    {
        return None;
    }
    let sandbox = profile.join("sandbox");
    for (key, expected) in [
        ("APPDATA",sandbox.join("roaming")), ("LOCALAPPDATA",sandbox.join("local")),
        ("USERPROFILE",sandbox.join("home")), ("HOME",sandbox.join("home")),
        ("TEMP",sandbox.join("tmp")), ("TMP",sandbox.join("tmp")),
        ("PLAYWRIGHT_BROWSERS_PATH",resources.join("patchright-browsers")),
    ] {
        if local_path(&PathBuf::from(std::env::var_os(key)?)) != local_path(&expected) {
            return None;
        }
    }

    let mut pipe = io::stdin().lock();
    let mut out = io::stdout().lock();
    for (id, command, result) in [
        (1, "state", json!({
            "locked":true, "hasPasscode":true, "pinMode":"unlock", "gameDetected":false,
            "activeAccountId":null,"currentMatch":{},"accounts":[],"followed":[],"searchHistory":[]
        })),
        (2, "locked_riot_status", json!({
            "sessionState":"active", "runningGames":[], "gameLaunchPending":false,
            "account":{"label":"synthetic-only-not-retained"}
        })),
    ] {
        let mut line = String::new();
        (&mut pipe).take(2048).read_line(&mut line).ok()?;
        let expected = json!({"id": id, "command": command, "payload": {}});
        if !line.ends_with('\n') || serde_json::from_str::<Value>(&line).ok()? != expected {
            return None;
        }
        writeln!(out,"{}",json!({"id":id, "result":result})).ok()?;
        out.flush().ok()?;
    }
    Some(())
}

fn main() {
    if run().is_none() {
        std::process::exit(19);
    }
}
