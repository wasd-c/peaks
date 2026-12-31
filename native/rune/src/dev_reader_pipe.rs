//! Supervised developer transport. No paths, subprocess, native
//! action or production startup permit may be supplied by the UI.
use super::{Completion, Gate, ProductGate, ProductWorker, RemoteError, Request, Ticket};
use crate::{
    bridge_client::{BridgeClient, BridgeError},
    bridge_json::JsonBridgeCodec,
    locked_product_host::dev_reader_app,
    product_read_view::{Locale, ReadSurface},
};
use rune::{App, Env, Runtime};
#[cfg(feature = "qa-dev-reader")]
use rune::{Key, KeyEvent, rune_a11y::Action};
use std::{
    io::{BufRead, Write},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

impl ProductWorker {
    pub(crate) fn run_dev_reader_only(&self, ticket: Ticket) -> Completion {
        #[cfg(feature = "daily")]
        if matches!(&ticket.request, Request::LockedAction(..)) {
            return self.run(ticket);
        }
        #[cfg(feature = "dev-vault")]
        if matches!(&ticket.request, Request::Dev(..)|Request::Search(_)|Request::Locked) {
            return self.run(ticket);
        }
        if !matches!(
            &ticket.request,
            Request::State
                | Request::Unlock(_)
                | Request::Lock
                | Request::Account(_)
                | Request::Match(..)
        ) {
            return Completion {
                ticket,
                result: Err(BridgeError::Remote(RemoteError::PermissionDenied)),
            };
        }
        self.run(ticket)
    }
}

fn app(
    mut reader: impl BufRead + Send + 'static,
    writer: impl Write + Send + 'static,
) -> Result<App<ReadSurface>, BridgeError> {
    // Prevent accidental attachment to an ordinary legacy bridge: it waits
    // for the first request and does not send a developer session banner.
    // The marker is not a cryptographic attestation of an external process;
    // the reviewed supervisor and pinned executable remain the authority.
    #[cfg(feature = "qa-dev-reader")]
    const BANNER: &[u8] = b"PEAKS_SYNTHETIC_LAB_V1\n";
    #[cfg(feature = "dev-vault")]
    const BANNER: &[u8] = if cfg!(feature="daily") {
        b"PEAKS_RUNE_DAILY_V01\n"
    } else { b"PEAKS_DEV_WORKSPACE_V1\n" };
    let mut banner = [0; BANNER.len()];
    reader
        .read_exact(&mut banner)
        .map_err(|_| BridgeError::Unavailable)?;
    if banner != BANNER {
        return Err(BridgeError::InvalidResponse);
    }
    let gate = ProductGate(Arc::new(Mutex::new(Gate {
        #[cfg(feature="daily")]
        setup_permit: true,
        #[cfg(feature = "daily")]
        lock_preview_permit: true,
        unlock_permit: Some(Duration::from_secs(8)),
        #[cfg(feature="dev-vault")]
        search_permit: Some(Duration::from_secs(30)),
        ..Gate::default()
    })));
    // The QA supervisor owns the endpoints and cancels/reaps its child.
    let client = BridgeClient::start(reader, writer, || {}, JsonBridgeCodec)?;
    let worker = ProductWorker::new(client, &gate);
    let application = dev_reader_app(worker, Locale::Fr);
    Ok(application)
}

pub fn run_dev_reader_pipe(
    reader: impl BufRead + Send + 'static,
    writer: impl Write + Send + 'static,
) -> Result<(), BridgeError> {
    let app = app(reader, writer)?;
    // The isolated smoke host permits state only and must never probe Riot.
    #[cfg(feature = "dev-vault")]
    {
        let handle = app.handle();
        thread::spawn(move || loop {
            thread::sleep(Duration::from_millis(300));
            handle.update_if(|s, _tx| {
                #[cfg(feature="daily")]
                if s.auto_lock_daily(_tx) { return true; }
                s.poll_dev()
            });
        });
    }
    #[cfg(feature="daily")]
    crate::daily_shell::run(app);
    #[cfg(not(feature="daily"))]
    app.run();
    Ok(())
}

fn show(rt: &mut Runtime<ReadSurface>, key: &str) -> Result<(), BridgeError> {
    let until = Instant::now() + Duration::from_secs(12);
    while rt.find(key).is_none() {
        if Instant::now() >= until {
            return Err(BridgeError::TimedOut);
        }
        thread::sleep(Duration::from_millis(6));
        rt.step_headless(0.017);
    }
    Ok(())
}
#[cfg(feature = "qa-dev-reader")]
fn click(rt: &mut Runtime<ReadSurface>, key: &str) -> Result<(), BridgeError> {
    if !rt.accessibility_action(key, Action::Click, None) {
        return Err(BridgeError::InvalidRequest);
    }
    rt.step_headless(0.017);
    Ok(())
}
#[cfg(feature = "qa-dev-reader")]
fn fixture_pin(rt: &mut Runtime<ReadSurface>, digits: &str) {
    for digit in digits.chars() {
        rt.key(KeyEvent::from(Key::Text(digit.to_string())));
        rt.step_headless(0.017);
    }
    rt.key(KeyEvent::from(Key::Enter));
    rt.step_headless(0.017);
}
/// Exact same dev host in an in-memory Rune runtime. The user-facing DEV
/// notice is public fixture metadata, not a credential and not an OS action.
/// No result fields, accessibility tree or PIN are printed by this harness.
#[cfg(feature = "qa-dev-reader")]
pub fn smoke_dev_reader_pipe(
    reader: impl BufRead + Send + 'static,
    writer: impl Write + Send + 'static,
) -> Result<(), BridgeError> {
    let mut rt = app(reader, writer)?.headless_runtime(
        (1080., 680.),
        Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.step_headless(0.);
    show(&mut rt, "synthetic-dev-warning")?;
    click(&mut rt, "product-refresh")?;
    show(&mut rt, "product-unlock-pin")?;
    if rt.find("product-accounts").is_some() || rt.find("product-locked-check").is_some() {
        return Err(BridgeError::InvalidResponse);
    }
    fixture_pin(&mut rt, "2468");
    show(&mut rt, "product-account-2")?;
    if rt.find("product-account-3").is_some() || rt.find("product-open-search").is_some() {
        return Err(BridgeError::InvalidResponse);
    }
    click(&mut rt, "product-settings")?;
    show(&mut rt, "product-settings-content")?;
    if rt.find("product-reduce-motion").is_some() {
        return Err(BridgeError::InvalidResponse);
    }
    click(&mut rt, "product-back")?;
    click(&mut rt, "product-account-0")?;
    show(&mut rt, "product-report-0")?;
    click(&mut rt, "product-report-0")?;
    show(&mut rt, "product-report-detail")?;
    click(&mut rt, "product-lock-vault")?;
    show(&mut rt, "product-unlock-pin")?;
    if rt.find("product-report-detail").is_some() || rt.find("product-accounts").is_some() {
        return Err(BridgeError::InvalidResponse);
    }
    Ok(())
}

/// Stop at the PIN form. Never generate input against a user vault.
#[cfg(feature = "dev-vault")]
pub fn smoke_dev_reader_pipe(
    reader: impl BufRead + Send + 'static,
    writer: impl Write + Send + 'static,
) -> Result<(), BridgeError> {
    let mut rt = app(reader, writer)?.headless_runtime(
        (1440., 900.),
        Env { system_dark: true, scale: 1. },
    );
    rt.step_headless(0.);
    show(&mut rt, "dev-vault-warning")?;
    show(&mut rt, "product-unlock-pin")?;
    if rt.find("product-accounts").is_some() {
        return Err(BridgeError::InvalidResponse);
    }
    Ok(())
}
