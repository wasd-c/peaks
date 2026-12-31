//! Native host for the locked read surface. Select exactly one port provider;
//! never choose a fallback or instantiate an installed port on the UI thread.
use crate::{
    bridge_client::BridgeError,
    product_bridge::{ProductGate, ProductWorker},
    product_read_view::{Locale, ReadSurface, view_frame},
    product_reader::{ReadJob, ReadTransport, Reader, bind_locked},
};
use rune::{App, AppHandle, AppSpec};
use std::{
    io,
    sync::{Arc, atomic::{AtomicBool, Ordering}},
    time::Duration,
};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::thread;

// The current installed host only dispatches the bounded locked reads (8s
// maximum), then has a 2s stdio shutdown grace. Keep the event loop alive
// while reaping, without blocking UI or extending the deadline on repeat quit.
const QUIT_GRACE: Duration = Duration::from_secs(12);

pub(crate) struct LockedDispatcher {
    sender: Option<SyncSender<ReadJob>>,
    closing: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}

impl LockedDispatcher {
    fn start<P: ReadTransport + 'static>(
        connect: impl FnOnce() -> Result<P, BridgeError> + Send + 'static,
        handle: AppHandle<ReadSurface>,
    ) -> io::Result<Self> {
        let (sender, receiver) = sync_channel::<ReadJob>(1);
        let closing = Arc::new(AtomicBool::new(false));
        let worker_closing = closing.clone();
        let worker = thread::Builder::new()
            .name("peaks-product-locked-read".into())
            .spawn(move || {
                // The producer lives only with the surface. Closing it invalidates
                // the gate before this thread drops its worker and reaps transport.
                // Merely opening/closing the window does not open the profile.
                // The first user action authorizes attempting to open this exact port.
                let Ok(first) = receiver.recv() else { return };
                if worker_closing.load(Ordering::Acquire) {
                    return;
                }
                let Ok(port) = connect() else {
                    if !worker_closing.load(Ordering::Acquire) {
                        handle.update_if(ReadSurface::startup_failed);
                    }
                    return;
                };
                for job in std::iter::once(first).chain(receiver) {
                    if worker_closing.load(Ordering::Acquire) {
                        break;
                    }
                    let done = job.run(&port);
                    if worker_closing.load(Ordering::Acquire) {
                        break;
                    }
                    let closing = worker_closing.clone();
                    handle.update_if(move |s, tx| {
                        !closing.load(Ordering::Acquire) && s.complete(done, tx)
                    });
                }
            })?;
        Ok(Self { sender: Some(sender), closing, worker: Some(worker) })
    }

    pub(crate) fn try_submit(&self, job: ReadJob) -> bool {
        self.sender.as_ref().is_some_and(|sender| sender.try_send(job).is_ok())
    }

    /// Close admission immediately. Joining happens only in a background
    /// cleanup thread so the UI never waits on the service.
    pub(crate) fn begin_close(&mut self) {
        self.closing.store(true, Ordering::Release);
        self.sender.take();
    }

    pub(crate) fn finish_on_quit(mut self, cleanup: rune::QuitCleanup) {
        self.begin_close();
        if let Some(worker) = self.worker.take() {
            // If spawning the join fails, dropping the closure also retires
            // the Rune cleanup token. The already-closed worker still exits.
            let _ = thread::Builder::new()
                .name("peaks-service-reap".into())
                .spawn(move || {
                    let _ = worker.join();
                    cleanup.finish();
                });
        }
    }
}

impl Drop for LockedDispatcher {
    fn drop(&mut self) {
        self.begin_close();
        // Unlike the accepted interactive-quit hook, Drop must never join
        // on the render thread (headless/runtime teardown, open failures).
    }
}

/// A host may only get here once it has its own validated product transport.
/// Constructing this App does not run Rune and selecting a locale never changes
/// the backend. The first state read is an explicit action, not startup work.
pub fn locked_app(worker: ProductWorker, locale: Locale) -> App<ReadSurface> {
    let (reader, port) = bind_locked(worker);
    read_app(reader, move || Ok(port), locale)
}

/// Exercise the exact shared host/dispatcher without minting an installed
/// permit or linking a runtime-selectable demo provider.
#[cfg(test)]
pub(crate) fn fixture_read_app(worker: ProductWorker, locale: Locale) -> App<ReadSurface> {
    let reader = Reader::new(worker.reader_gate());
    read_app(reader, move || Ok(worker), locale)
}

/// Actual installed host composition. Only the installer authority can
/// supply a permit; this is not a harness and never enables a demo mode.
#[cfg(all(windows, feature = "product-installed-host"))]
pub fn installed_app(
    permit: crate::product_startup::InstalledPermit,
    locale: Locale,
) -> App<ReadSurface> {
    // Rune owns the actual Windows caption (minimize/restore/maximize/close).
    // Do not add a competing in-app action or a background tray lifecycle.
    if let Some(png) = product_brand_icon() {
        let _ = rune::set_app_icon(png);
    }
    let language = crate::product_ui_preferences::LanguagePreference::for_installed(&permit, locale);
    let locale = language.locale();
    let layout=crate::product_ui_preferences::LayoutPreference::for_installed(&permit);
    let gate = ProductGate::default();
    let worker_gate = gate.share_for_dispatch();
    let reader = Reader::locked_only(gate);
    read_app_titled_configured(
        reader,
        move || {
            ProductWorker::from_running_product(&worker_gate, permit)
                .map(crate::product_reader::locked_transport)
        },
        locale,
        "Peaks",
        move |surface| {
            surface.attach_language_preference(language);
            surface.attach_layout_preference(layout);
        },
    )
}

/// The wider synthetic archive port is compiled only for the separate QA
/// executable. It may read fixture state, activity, and individual records.
#[cfg(all(windows, feature = "qa-demo-archive-reader"))]
pub(crate) fn demo_archive_app(worker: ProductWorker, locale: Locale) -> App<ReadSurface> {
    struct DemoArchivePort(ProductWorker);
    impl ReadTransport for DemoArchivePort {
        fn execute(
            &self,
            ticket: crate::product_bridge::Ticket,
        ) -> crate::product_bridge::Completion {
            self.0.run_demo_archive_only(ticket)
        }
    }
    let reader = Reader::new(worker.reader_gate());
    read_app(reader, move || Ok(DemoArchivePort(worker)), locale)
}

/// Restricted port owned by the supervised developer executable. It never uses
/// the installed host. Only dev-vault includes typed account actions.
#[cfg(all(windows, any(feature = "qa-dev-reader", feature = "dev-vault")))]
pub(crate) fn dev_reader_app(worker: ProductWorker, locale: Locale) -> App<ReadSurface> {
    struct DevPort(ProductWorker);
    impl ReadTransport for DevPort {
        fn execute(&self, ticket: crate::product_bridge::Ticket) -> crate::product_bridge::Completion {
            self.0.run_dev_reader_only(ticket)
        }
    }
    let reader = Reader::dev_read_only(worker.reader_gate());
    #[cfg(feature = "qa-dev-reader")]
    let title = "Peaks Rune DEV / SYNTHETIC";
    #[cfg(feature = "dev-vault")]
    let title = if cfg!(feature="daily") { "Peaks Rune" } else { "Peaks Rune DEV · Comptes Riot" };
    #[cfg(feature="daily")]
    if let Some(png) = product_brand_icon() { let _ = rune::set_app_icon(png); }
    #[cfg(feature="daily")]
    if let Some(home)=std::env::var_os("PEAKS_RUNE_HOME").map(std::path::PathBuf::from){
        use crate::product_ui_preferences::{LanguagePreference,LayoutPreference};
        let language=LanguagePreference::open(Some(&home),locale);
        let layout=LayoutPreference::open(Some(&home));
        return read_app_titled_configured(reader,move||Ok(DevPort(worker)),language.locale(),title,move|surface|{
            surface.attach_language_preference(language);
            surface.attach_layout_preference(layout);
        });
    }
    read_app_titled(reader, move || Ok(DevPort(worker)), locale, title)
}

/// Display only the native unavailable surface. No port selection, startup
/// permission, or Retry caller is present. The disabled product entry itself
/// does not link this view outside its explicit test build.
pub fn dormant_app(locale: Locale) -> App<ReadSurface> {
    dormant_app_titled(locale, "Peaks")
}

// Same logical content bounds as electron/main.ts::createWindow. The
// native minimum protects the supported workspace viewport.
const WINDOW_SIZE: (f32, f32) = (1440., 900.);
const MIN_WINDOW_SIZE: (f32, f32) = (1080., 680.);

#[cfg(any(test, feature="daily", all(windows, feature = "product-installed-host")))]
fn product_brand_icon() -> Option<&'static [u8]> {
    // Reuse Electron's Windows mark, not a second embedded logo or the much
    // larger source artwork. ICO contains a 256px PNG frame; Rune accepts
    // PNG bytes and supplies title-bar and taskbar sizes itself.
    const ICO: &[u8] = include_bytes!("../../../src/renderer/assets/peaks-mark.ico");
    let u16_at = |offset: usize| Some(u16::from_le_bytes(ICO.get(offset..offset + 2)?.try_into().ok()?));
    if u16_at(0)? != 0 || u16_at(2)? != 1 {
        return None;
    }
    let count = usize::from(u16_at(4)?);
    let directory = ICO.get(6..6 + count * 16)?;
    for entry in directory.chunks_exact(16) {
        if entry[0..2] != [0, 0] { // ICO encodes 256px as zero.
            continue;
        }
        let len = u32::from_le_bytes(entry[8..12].try_into().ok()?) as usize;
        let start = u32::from_le_bytes(entry[12..16].try_into().ok()?) as usize;
        let frame = ICO.get(start..start.checked_add(len)?)?;
        if frame.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Some(frame);
        }
    }
    None
}

fn unavailable(locale: Locale) -> ReadSurface {
    let mut closed = ReadSurface::new(Reader::locked_only(ProductGate::default()), locale);
    closed.disable_reads();
    closed
}

fn dormant_spec(title: &'static str) -> AppSpec<ReadSurface> {
    let mut spec = AppSpec::new(title, WINDOW_SIZE, || unavailable(Locale::En), view_frame);
    spec.min_size = Some(MIN_WINDOW_SIZE);
    spec.poll = Some(ReadSurface::poll);
    spec
}

fn dormant_app_titled(locale: Locale, title: &'static str) -> App<ReadSurface> {
    App::new(dormant_spec(title))
        .color_scheme(rune::ColorScheme::Dark)
        .init(move || unavailable(locale))
}

fn read_app<P: ReadTransport + 'static>(
    reader: Reader,
    connect: impl FnOnce() -> Result<P, BridgeError> + Send + 'static,
    locale: Locale,
) -> App<ReadSurface> {
    read_app_titled(reader, connect, locale, "Peaks")
}

fn read_app_titled<P: ReadTransport + 'static>(
    reader: Reader,
    connect: impl FnOnce() -> Result<P, BridgeError> + Send + 'static,
    locale: Locale,
    title: &'static str,
) -> App<ReadSurface> {
    read_app_titled_configured(reader, connect, locale, title, |_| {})
}

fn read_app_titled_configured<P: ReadTransport + 'static>(
    reader: Reader,
    connect: impl FnOnce() -> Result<P, BridgeError> + Send + 'static,
    locale: Locale,
    title: &'static str,
    setup: impl FnOnce(&mut ReadSurface) + 'static,
) -> App<ReadSurface> {
    let app = dormant_app_titled(locale, title);
    let handle = app.handle();
    let on_blur = handle.clone();
    app.on_window_focus(move |event| {
        #[cfg(feature="daily")]
        {
            let focused = event.focused();
            on_blur.update_if(move |s,tx| s.focus_daily(focused,tx));
        }
        #[cfg(not(feature="daily"))]
        if !event.focused() {
            on_blur.update_if(ReadSurface::clear_unlock_for_blur);
        }
    })
    .on_quit_cleanup(QUIT_GRACE, |surface, cleanup, _| {
        if let Some(worker) = surface.take_dispatcher_for_shutdown() {
            worker.finish_on_quit(cleanup);
        }
    })
    .init(move || {
        let mut surface = ReadSurface::new(reader, locale);
        setup(&mut surface);
        if let Ok(dispatcher) = LockedDispatcher::start(connect, handle) {
            surface.set_locked_dispatcher(dispatcher);
        } else {
            // A worker-thread failure is an unavailable surface, not a reason
            // to create a different port or queue unserviceable reads.
            surface.disable_reads();
        }
        surface
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::product_bridge::{Completion, Ticket};
    use rune::{Env, rune_a11y::Action};
    use std::{
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
        time::{Duration, Instant},
    };

    #[test]
    fn native_product_uses_electron_window_dimensions_and_existing_brand() {
        let spec = dormant_spec("Peaks");
        assert_eq!(spec.title, "Peaks");
        assert_eq!(spec.size, (1440., 900.));
        assert_eq!(spec.min_size, Some((1080., 680.)));
        let png = product_brand_icon().expect("existing Windows ICO PNG frame");
        assert!(png.len() < 32 * 1024);
        let image = rune::image::png_rgba8(png).expect("brand PNG decodes");
        assert_eq!(image.dimensions(), (256, 256));
        let rgba = image.into_raw();
        assert_eq!(rgba.len(), 256 * 256 * 4);
        assert!(rgba.chunks_exact(4).any(|p| p[0] > 240 && p[1] > 240 && p[2] > 240 && p[3] > 0));
        // No app launch, native process registration or real profile access;
        // the shipped bytes are checked through the same decoder Rune uses.
    }

    struct NoWire;
    impl ReadTransport for NoWire {
        fn execute(&self, _: Ticket) -> Completion {
            panic!("no port was supplied")
        }
    }

    #[test]
    fn native_host_only_opens_transport_after_explicit_action_and_never_uses_fallback() {
        let count = Arc::new(AtomicUsize::new(0));
        let env = Env {
            system_dark: true,
            scale: 1.,
        };
        let build = |count: Arc<AtomicUsize>| {
            read_app(
                Reader::locked_only(ProductGate::default()),
                move || {
                    count.fetch_add(1, Ordering::SeqCst);
                    Err::<NoWire, _>(BridgeError::Unavailable)
                },
                Locale::En,
            )
        };
        let mut closed = build(count.clone()).headless_runtime((1080., 680.), env);
        closed.step_headless(0.);
        assert!(closed.find("product-refresh").is_some());
        drop(closed);
        assert_eq!(count.load(Ordering::SeqCst), 0);

        let mut rt = build(count.clone()).headless_runtime((1080., 680.), env);
        rt.step_headless(0.);
        assert!(rt.accessibility_action("product-refresh", Action::Click, None));
        let until = Instant::now() + Duration::from_secs(2);
        while rt.find("product-startup-error").is_none() {
            assert!(Instant::now() < until);
            thread::sleep(Duration::from_millis(5));
            rt.step_headless(0.017);
        }
        assert_eq!(count.load(Ordering::SeqCst), 1);
        assert!(rt.find("product-refresh").is_none());
        assert!(rt.find("product-locked").is_none());
        assert!(rt.find("product-accounts").is_none());
        assert!(rt.state.take_job().is_none());
    }
}
