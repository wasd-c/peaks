use super::{RELEASE_TRAY_GPU, enqueue_shell_effect, release_tray_gpu};
use rune::{App, AppSpec, Cx, El, Env, el};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

#[test]
fn renderer_release_is_explicit_and_never_implicit_on_tray_startup() {
    assert!(!release_tray_gpu(["--peaks-startup"]));
    assert!(!release_tray_gpu(["--peaks-release-tray-gpu=false"]));
    assert!(release_tray_gpu(["--peaks-startup", RELEASE_TRAY_GPU]));
}

fn counted_view(counter: &Arc<AtomicUsize>, _: &mut Cx<Arc<AtomicUsize>>) -> El {
    counter.fetch_add(1, Ordering::Relaxed);
    el().key("static")
}

fn scenario(optimized: bool, turns: usize) -> (usize, usize) {
    let views = Arc::new(AtomicUsize::new(0));
    let seen = Arc::new(AtomicUsize::new(0));
    let size = (120.0, 80.0);
    let app = App::new(AppSpec::new(
        "shell-only-events",
        size,
        Arc::default,
        counted_view,
    ));
    let handle = app.handle();
    let app = app.init({
        let views = views.clone();
        move || views.clone()
    });
    let mut runtime = app.headless_runtime(size, Env::default());
    runtime.step_headless(0.0);
    let before = views.load(Ordering::Relaxed);
    for _ in 0..turns {
        let seen = seen.clone();
        let effect = move || {
            seen.fetch_add(1, Ordering::Relaxed);
        };
        if optimized {
            enqueue_shell_effect(&handle, effect);
        } else {
            handle.update(move |_, _| effect());
        }
        runtime.step_headless(1.0 / 60.0);
    }
    (
        seen.load(Ordering::Relaxed),
        views.load(Ordering::Relaxed) - before,
    )
}

#[test]
fn shell_only_callbacks_preserve_delivery_without_rebuilding_view() {
    let turns = 128;
    let old = scenario(false, turns);
    let new = scenario(true, turns);
    eprintln!("synthetic Rune headless turns={turns}; delivered/rebuilt: old={old:?}, new={new:?}");
    assert_eq!(old, (turns, turns));
    assert_eq!(new, (turns, 0));
}
