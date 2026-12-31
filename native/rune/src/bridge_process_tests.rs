use super::*;
use crate::{bridge_commands::BridgeCommand, bridge_json::JsonBridgeCodec};
use serde_json::{Value, json};
use std::{
    env,
    io::{self, BufRead, Write},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::Duration,
};

const FAKE_SIDE_CAR: &str = "PEAKS_RUNE_SUBPROCESS_FIXTURE";
const WAIT: Duration = Duration::from_secs(5);
const EOF_MARKER: &str = "PEAKS_RUNE_SUBPROCESS_EOF_FIXTURE";

/// Called only through the opt-in below; no vault, Riot/game, browser, or network.
#[test]
fn fake_peer_entry() {
    if env::var(FAKE_SIDE_CAR).as_deref() != Ok("synthetic-v1") {
        return;
    }
    // End the test harness's status line before emitting any protocol frame.
    println!();
    let mut deferred: Option<Value> = None;
    let mut stall_after_eof = false;
    for line in io::stdin().lock().lines() {
        let wire: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let id = wire["id"].as_u64().unwrap();
        let command = wire["command"].as_str().unwrap();
        let message = wire["payload"]["fixture"].as_str().unwrap_or_default();
        if message == "stall-after-eof" {
            stall_after_eof = true;
        }
        let payload = json!({"command": command, "echo":message, "synthetic":true});
        let reply = json!({"id":id, "result":payload});
        match message {
            "packaged-synthetic-env" => {
                let mut out = io::stdout().lock();
                writeln!(out, "{}", json!({"id":id, "result":{
                    "demo": env::var("PEAKS_DEMO").as_deref() == Ok("1"),
                    "no_browser_smoke": env::var_os("PEAKS_PACKAGING_BROWSER_SMOKE").is_none(),
                    "no_inherited_profile": ([
                        ("APPDATA", "roaming"),("LOCALAPPDATA", "local"),
                        ("HOME", "home"),("USERPROFILE", "home"),("TEMP", "tmp"),("TMP", "tmp")
                    ].iter().all(|(key, part)| {
                        env::var_os(key).is_some_and(|p| std::path::Path::new(&p).ends_with(
                            std::path::Path::new("sandbox").join(part)
                        ))
                    })),
                    "browser_disabled": env::var_os("PLAYWRIGHT_BROWSERS_PATH").is_none()
                        && env::var_os("PLAYWRIGHT_NODEJS_PATH").is_none(),
                    "py_utf8": env::var("PYTHONUTF8").as_deref() == Ok("1"),
                }})).unwrap();
                out.flush().unwrap();
            }
            "defer" => deferred = Some(reply),
            "exit" => std::process::exit(31),
            "waiting?" => {
                let mut out = io::stdout().lock();
                writeln!(out, "{}", json!({"id":id, "result":{"waiting":deferred.is_some()}})).unwrap();
                out.flush().unwrap();
            }
            "error" => {
                let mut out = io::stdout().lock();
                writeln!(out, "{}", json!({"id":id, "errorType":"PermissionError", "error":"fixture-private-details"})).unwrap();
                out.flush().unwrap();
            }
            _ => {
                // A fixture line on stderr confirms the adapter does not mix
                // it with protocol stdout.
                eprintln!("synthetic stderr stays outside the protocol");
                let mut out = io::stdout().lock();
                writeln!(out, "{reply}\r").unwrap();
                if let Some(after) = deferred.take() {
                    writeln!(out, "{after}").unwrap();
                }
                out.flush().unwrap();
            }
        }
    }
    if let Some(dir) = env::var_os(EOF_MARKER) {
        let dir = std::path::PathBuf::from(dir);
        fs::write(dir.join("observed-eof"), b"fixture").unwrap();
        if stall_after_eof {
            thread::sleep(EOF_GRACE * 10);
        }
        fs::write(dir.join("cleanup-completed"), b"fixture").unwrap();
    }
}

fn fake_command() -> Command {
    let mut command = Command::new(env::current_exe().unwrap());
    command
        .args(["--exact", "bridge_process::tests::fake_peer_entry", "--nocapture", "--test-threads=1"])
        .env(FAKE_SIDE_CAR, "synthetic-v1")
        .env_remove(EOF_MARKER);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
}

fn spawn_fake() -> BridgeClient<JsonBridgeCodec> {
    launch(fake_command(), JsonBridgeCodec).unwrap()
}

#[test]
fn orderly_shutdown_delivers_eof_and_waits_for_a_healthy_child_to_finish() {
    let markers = TempBundle::new();
    let mut command = fake_command();
    command.env(EOF_MARKER, &markers.0);
    let client = launch(command, JsonBridgeCodec).unwrap();
    client.request(BridgeCommand::State, &json!({"fixture":"ready"}), WAIT).unwrap();
    client.shutdown_orderly();
    assert!(markers.0.join("observed-eof").is_file());
    assert!(markers.0.join("cleanup-completed").is_file());
    assert_eq!(client.request(BridgeCommand::State, &json!({}), WAIT), Err(BridgeError::Closed));
    client.shutdown_orderly();
}

#[test]
fn orderly_shutdown_kills_and_reaps_a_child_that_will_not_finish_after_eof() {
    let markers = TempBundle::new();
    let mut command = fake_command();
    command.env(EOF_MARKER, &markers.0);
    let client = launch(command, JsonBridgeCodec).unwrap();
    client.request(BridgeCommand::State, &json!({"fixture":"stall-after-eof"}), WAIT).unwrap();
    let started = Instant::now();
    client.shutdown_orderly();
    assert!(started.elapsed() < EOF_GRACE * 3);
    assert!(markers.0.join("observed-eof").is_file());
    assert!(!markers.0.join("cleanup-completed").exists());
    client.shutdown_orderly();
}

#[test]
fn connects_real_pipes_to_a_synthetic_child_and_preserves_unicode() {
    let client = spawn_fake();
    let result = client.request(BridgeCommand::Search, &json!({"fixture":"雪Éclair#KR"}), WAIT).unwrap();
    assert_eq!(result, json!({"command":"search","echo":"雪Éclair#KR","synthetic":true}));
    let error = client.request(BridgeCommand::State, &json!({"fixture":"error"}), WAIT).unwrap_err();
    assert_eq!(error, BridgeError::Remote(crate::bridge_client::RemoteError::PermissionDenied));
    assert!(!format!("{error} {error:?}").contains("fixture-private-details"));
    client.shutdown();
    assert_eq!(client.request(BridgeCommand::State, &json!({}), WAIT), Err(BridgeError::Closed));
}

#[test]
fn child_death_fails_pending_request_and_future_requests() {
    let client = spawn_fake();
    assert_eq!(
        client.request(BridgeCommand::State, &json!({"fixture":"exit"}), WAIT),
        Err(BridgeError::Unavailable)
    );
    assert_eq!(client.request(BridgeCommand::State, &json!({}), WAIT), Err(BridgeError::Unavailable));
}

#[test]
fn late_reply_stays_separate_after_timeout_in_a_real_pipe() {
    let client = spawn_fake();
    assert_eq!(
        client.request(BridgeCommand::State, &json!({"fixture":"defer"}), Duration::from_millis(650)),
        Err(BridgeError::TimedOut)
    );
    let next = client.request(BridgeCommand::Search, &json!({"fixture":"other"}), WAIT).unwrap();
    assert_eq!(next["echo"], "other");
    let following = client.request(BridgeCommand::State, &json!({"fixture":"newer"}), WAIT).unwrap();
    assert_eq!(following["echo"], "newer");
}

#[test]
fn shutdown_unblocks_waiting_call_without_needing_a_child_response() {
    let client = spawn_fake();
    thread::scope(|scope| {
        let waiting = scope.spawn(|| client.request(BridgeCommand::State, &json!({"fixture":"defer"}), WAIT));
        let max_wait = std::time::Instant::now() + WAIT / 2;
        loop {
            let status = client.request(BridgeCommand::State, &json!({"fixture":"waiting?"}), WAIT).unwrap();
            if status["waiting"] == true {
                break;
            }
            assert!(std::time::Instant::now() < max_wait, "fake child did not observe the deferred call");
            thread::yield_now();
        }
        client.shutdown();
        assert_eq!(waiting.join().unwrap(), Err(BridgeError::Closed));
    });
    client.shutdown();
}

struct TempBundle(std::path::PathBuf);

impl TempBundle {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = env::temp_dir().join(format!("peaks-rune-fake-bundle-{}-{id}", std::process::id()));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
}

impl Drop for TempBundle {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn packaged_plan_has_only_the_bundled_executable_and_sanitized_environment() {
    let root = TempBundle::new();
    let backend = root.0.join("backend");
    fs::create_dir(&backend).unwrap();
    let binary = backend.join("PeaksBridge");
    fs::write(&binary, b"not executable, plan test only").unwrap();
    let cmd = packaged_command(&root.0, HostPlatform::MacOs).unwrap();
    assert_eq!(cmd.get_program(), fs::canonicalize(binary).unwrap().as_os_str());
    assert_eq!(cmd.get_args().count(), 0);
    assert_eq!(cmd.get_current_dir(), Some(fs::canonicalize(&root.0).unwrap().as_path()));
    let env = cmd.get_envs().collect::<std::collections::BTreeMap<_, _>>();
    for denied in [
        "PEAKS_PYTHON",
        "PYTHONPATH",
        "PYTHONHOME",
        "PEAKS_ONBOARD_PREVIEW",
        "PEAKS_DEMO_UNLOCKED",
        "WIN_PD_OVERRIDE_LOCAL_APPDATA",
        "WIN_PD_OVERRIDE_APPDATA",
        "PYTHON_KEYRING_BACKEND",
    ] {
        assert_eq!(env.get(std::ffi::OsStr::new(denied)), Some(&None));
    }
    assert_eq!(env[std::ffi::OsStr::new("PEAKS_DEMO")], Some(std::ffi::OsStr::new("0")));
    assert_eq!(env[std::ffi::OsStr::new("PYTHONUTF8")], Some(std::ffi::OsStr::new("1")));
    assert!(matches!(packaged_command(Path::new("relative"), HostPlatform::MacOs), Err(BridgeError::Unavailable)));
    assert!(matches!(packaged_command(&root.0, HostPlatform::Windows), Err(BridgeError::Unavailable)));
}

#[test]
fn omits_only_windows_profile_and_keyring_override_names_from_the_child() {
    use std::{collections::BTreeMap, ffi::OsStr};
    let names = [
        "win_pd_override_Personal",
        "Other_KEYRING_PROPERTY_filename",
        "PyThOn_KeYrInG_BaCkEnD",
        "LOCALAPPDATA",
        "WIN_PD_ORDINARY",
    ];
    let mut command = Command::new("not executed");
    for name in names {
        command.env(name, "fixture only");
    }
    omit_windows_profile_overrides(&mut command, names.into_iter().map(Into::into));
    let overrides = command.get_envs().collect::<BTreeMap<_, _>>();
    for name in &names[..3] {
        assert_eq!(overrides.get(OsStr::new(name)), Some(&None));
    }
    for name in &names[3..] {
        assert_eq!(
            overrides.get(OsStr::new(name)),
            Some(&Some(OsStr::new("fixture only")))
        );
    }
}

#[cfg(unix)]
#[test]
fn refuse_a_redirected_binary_before_any_process_starts() {
    let root = TempBundle::new();
    fs::create_dir(root.0.join("backend")).unwrap();
    let other = TempBundle::new();
    let outside_file = other.0.join("fake-bin");
    fs::write(&outside_file, b"synthetic path only").unwrap();
    std::os::unix::fs::symlink(outside_file, root.0.join("backend/PeaksBridge")).unwrap();
    assert!(matches!(packaged_command(&root.0, HostPlatform::MacOs), Err(BridgeError::Unavailable)));
}


#[cfg(windows)]
#[test]
fn packaged_layout_reaches_a_known_child_with_demo_environment_and_pipes() {
    // The test executable is the only program allowed to be staged here. This
    // exercises the packaged layout/path/flags, not a frozen Python build.
    let root = TempBundle::new();
    let code = root.0.join("backend");
    fs::create_dir(&code).unwrap();
    let worker = code.join("PeaksBridge.exe");
    fs::copy(env::current_exe().unwrap(), &worker).unwrap();
    let home = root.0.join("sandbox");
    for path in ["roaming", "local", "home", "tmp"] {
        fs::create_dir_all(home.join(path)).unwrap();
    }
    let mut command =
        prepare_command(&root.0, HostPlatform::Windows, BackendMode::Synthetic, Some(&home)).unwrap();
    assert_eq!(command.get_program(), fs::canonicalize(&worker).unwrap().as_os_str());
    assert_eq!(command.get_args().count(), 0);
    command
        .args(["--exact", "bridge_process::tests::fake_peer_entry", "--nocapture", "--test-threads=1"])
        .env(FAKE_SIDE_CAR, "synthetic-v1");
    let client = launch(command, JsonBridgeCodec).unwrap();
    let state = client.request(BridgeCommand::State, &json!({"fixture":"packaged-synthetic-env"}), WAIT).unwrap();
    assert_eq!(state,json!({
        "demo":true,"no_browser_smoke":true,"no_inherited_profile":true,
        "browser_disabled":true,"py_utf8":true
    }));
    client.shutdown();
    assert_eq!(client.request(BridgeCommand::State, &json!({}), WAIT), Err(BridgeError::Closed));
}
