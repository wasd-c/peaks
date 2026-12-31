//! Separate QA-only Rune runtime for an independently attested synthetic
//! archive. The supervisor owns paths, fixtures, and wire admission.
use super::{ProductGate, ProductWorker};
use crate::{
    bridge_client::{BridgeClient, BridgeError},
    bridge_json::JsonBridgeCodec,
    locked_product_host::demo_archive_app,
    product_read_view::{Locale, ReadSurface},
};
use rune::{Env, Runtime, rune_a11y::Action};
use std::io::{BufRead, Write};
use std::{
    thread,
    time::{Duration, Instant},
};

fn activate(rt: &mut Runtime<ReadSurface>, key: &str) -> Result<(), BridgeError> {
    if !rt.accessibility_action(key, Action::Click, None) {
        return Err(BridgeError::InvalidRequest);
    }
    rt.step_headless(0.017);
    Ok(())
}

fn wait_for(rt: &mut Runtime<ReadSurface>, key: &str, seconds: u64) -> Result<(), BridgeError> {
    let end = Instant::now() + Duration::from_secs(seconds);
    while rt.find(key).is_none() {
        if Instant::now() >= end {
            return Err(BridgeError::TimedOut);
        }
        thread::sleep(Duration::from_millis(6));
        rt.step_headless(0.017);
    }
    Ok(())
}

fn fixture_surface_only(tree: &str) -> bool {
    ![
        "own-aureline",
        "own-peaks",
        "own-serein",
        "peaks#0001",
        "serein#quiet",
        "demo-puuid",
        "#EUW",
        "account-00000000",
    ]
    .iter()
    .any(|marker| tree.contains(marker))
}

pub fn smoke_demo_archive_rune_pipe(
    reader: impl BufRead + Send + 'static,
    writer: impl Write + Send + 'static,
) -> Result<(), BridgeError> {
    let gate = ProductGate::default();
    let pipe = BridgeClient::start(reader, writer, || {}, JsonBridgeCodec)?;
    let worker = ProductWorker::new(pipe, &gate);
    let mut rt = demo_archive_app(worker, Locale::Fr).headless_runtime(
        (1080., 680.),
        Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.step_headless(0.);
    activate(&mut rt, "product-refresh")?;
    wait_for(&mut rt, "product-account-2", 7)?;
    if rt.find("product-account-3").is_some()
        || !fixture_surface_only(&rt.accessibility_json().to_string())
    {
        return Err(BridgeError::InvalidResponse);
    }
    activate(&mut rt, "product-account-0")?;
    wait_for(&mut rt, "product-report-2", 10)?;
    let history = rt.accessibility_json().to_string();
    let [Some(a), Some(b), Some(c)] = ["Abyss", "Ascent", "Lotus"].map(|map| history.find(map))
    else {
        return Err(BridgeError::InvalidResponse);
    };
    if rt.find("product-report-3").is_some() || !(a < b && b < c) || !fixture_surface_only(&history)
    {
        return Err(BridgeError::InvalidResponse);
    }
    activate(&mut rt, "product-report-0")?;
    wait_for(&mut rt, "product-report-detail", 6)?;
    let detail = rt.accessibility_json().to_string();
    if !detail.contains("Abyss")
        || !detail.contains("13 \u{2014} 8")
        || !detail.contains("Chronologie indisponible")
        || rt.find("product-timeline-toggle").is_some()
        || rt.find("riot-game-update").is_some()
        || !fixture_surface_only(&detail)
    {
        return Err(BridgeError::InvalidResponse);
    }
    activate(&mut rt, "product-back")?;
    wait_for(&mut rt, "product-report-0", 2)?;
    activate(&mut rt, "product-back")?;
    wait_for(&mut rt, "product-account-0", 2)?;
    // View states and proof are carried only by this successful exit.
    Ok(())
}
