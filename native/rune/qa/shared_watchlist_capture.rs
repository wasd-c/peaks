//! Included only into two fixture test binaries. Nothing writes unless the
//! runner explicitly creates a fresh directory inside this crate's target.
#[allow(dead_code)] // Account-grid tests use the explicit capture directory.
pub fn capture<S: 'static>(rt: &mut rune::Runtime<S>, key: &str, name: &'static str) {
    capture_in(rt, key, name, "PEAKS_QA_WATCHLIST_COMPARE_DIR");
}

pub fn capture_in<S: 'static>(
    rt: &mut rune::Runtime<S>,
    key: &str,
    name: &'static str,
    env: &'static str,
) {
    let Some(output) = std::env::var_os(env) else {
        return;
    };
    use std::{fs, io::Write, path::Path};
    let target = fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("target")).unwrap();
    let output = fs::canonicalize(output).unwrap();
    assert!(output != target && output.starts_with(&target));
    // Measure the settled screen, not an in-progress enter transition.
    for _ in 0..36 {
        rt.step_headless(0.017);
    }
    let pixels = rt
        .capture_subtree_pixels(key)
        .expect("Rune subtree capture");
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(output.join(name))
        .unwrap();
    pixels
        .with_rgba(|w, h, rgba| {
            assert_eq!(rgba.len(), (w * h * 4) as usize);
            file.write_all(&w.to_le_bytes()).unwrap();
            file.write_all(&h.to_le_bytes()).unwrap();
            file.write_all(rgba).unwrap();
        })
        .unwrap();
    let tree_name = format!("{}.tree.json", name.strip_suffix(".rgba").unwrap());
    fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(output.join(tree_name))
        .unwrap()
        .write_all(rt.accessibility_json().to_string().as_bytes())
        .unwrap();
}
