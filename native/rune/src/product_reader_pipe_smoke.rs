//! QA-only Reader over supervised pipe endpoints. It never grants access
//! to an application profile, selects a demo provider, or opens a process.
use super::{PinMode, ProductGate, ProductWorker};
use crate::{
    bridge_client::{BridgeClient, BridgeError},
    bridge_json::JsonBridgeCodec,
    locked_session::{LockedStatus, RiotSession},
    product_reader::{Intent, Page, bind_locked},
};
use std::io::{BufRead, Write};

pub fn smoke_locked_reader_pipe(
    reader: impl BufRead + Send + 'static,
    writer: impl Write + Send + 'static,
) -> Result<(), BridgeError> {
    let gate = ProductGate::default();
    // The parent supervisor closes the OS endpoints and reaps both children.
    let pipe = BridgeClient::start(reader, writer, || {}, JsonBridgeCodec)?;
    let worker = ProductWorker::new(pipe, &gate);
    let (mut screen, locked) = bind_locked(worker);
    let result = (|| {
        for step in [Intent::Refresh, Intent::LockedStatus] {
            if !screen.act(step) {
                return Err(BridgeError::InvalidRequest);
            }
            let job = screen.take_job().ok_or(BridgeError::Unavailable)?;
            if !screen.complete(job.run(&locked))
                || screen.page() != Page::Locked(PinMode::Unlock)
                || screen.reader_roster().is_some()
                || screen.loading()
                || screen.take_job().is_some()
                || screen.act(Intent::OpenAccount(0))
                || screen.act(Intent::OpenReport(0))
            {
                return Err(BridgeError::InvalidResponse);
            }
        }
        if screen.locked_status()
            != Some(LockedStatus {
                session: RiotSession::Active,
                running_games: 0,
            })
        {
            return Err(BridgeError::InvalidResponse);
        }
        Ok(())
    })();
    drop(locked);
    result
}

/// Exercise the already composeable locked native UI and worker together,
/// but construct only an in-memory Rune runtime (never App::run). The owner
/// validates the packaged fixture and relays the same two whitelisted lines.
#[cfg(feature = "qa-product-reader-headless")]
pub fn smoke_locked_headless_rune_pipe(
    reader: impl BufRead + Send + 'static,
    writer: impl Write + Send + 'static,
) -> Result<(), BridgeError> {
    use crate::{
        locked_product_host::locked_app,
        product_read_view::{Locale, ReadSurface},
    };
    use rune::{Env, Runtime, rune_a11y::Action};
    use std::{
        thread,
        time::{Duration, Instant},
    };

    fn shown(rt: &mut Runtime<ReadSurface>, key: &str, wait: Duration) -> Result<(), BridgeError> {
        let until = Instant::now() + wait;
        while rt.find(key).is_none() {
            if Instant::now() >= until {
                return Err(BridgeError::TimedOut);
            }
            thread::sleep(Duration::from_millis(6));
            rt.step_headless(0.017);
        }
        Ok(())
    }

    fn activate(rt: &mut Runtime<ReadSurface>, key: &str) -> Result<(), BridgeError> {
        // This is a semantic event in the synthetic runtime, not OS input.
        if !rt.accessibility_action(key, Action::Click, None) {
            return Err(BridgeError::InvalidRequest);
        }
        rt.step_headless(0.017);
        Ok(())
    }

    let gate = ProductGate::default();
    let pipe = BridgeClient::start(reader, writer, || {}, JsonBridgeCodec)?;
    let worker = ProductWorker::new(pipe, &gate);
    let mut rt = locked_app(worker, Locale::Fr).headless_runtime(
        (1080., 680.),
        Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.step_headless(0.);
    activate(&mut rt, "product-refresh")?;
    shown(&mut rt, "product-locked-check", Duration::from_secs(9))?;
    activate(&mut rt, "product-locked-check")?;
    shown(&mut rt, "product-locked-status", Duration::from_secs(5))?;
    let tree = rt.accessibility_json().to_string();
    if rt.find("product-locked").is_none()
        || rt.find("product-accounts").is_some()
        || rt.find("product-history").is_some()
        || rt.find("product-report").is_some()
        || rt.state.locked_projection()
            != Some(LockedStatus {
                session: RiotSession::Active,
                running_games: 0,
            })
        || !tree.contains("Client actif")
    {
        return Err(BridgeError::InvalidResponse);
    }
    // No PNG, OS/input event, or accessibility tree leaves this harness.
    Ok(())
}
