//! Real filesystem operations only in a unique, worktree-local test lab.
use super::*;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

struct TestRoot(PathBuf);

impl TestRoot {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
        let _target_guards = pin_ancestors(&target).expect("existing safe local test target");
        let name = format!(
            "ui-preference-test-{:x}-{:x}-{:x}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        );
        let path = target.join(name);
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn store(&self) -> Store {
        Store::open(&self.0).unwrap()
    }

    fn preference(&self, fallback: Locale) -> LanguagePreference {
        LanguagePreference::open(Some(&self.0), fallback)
    }

    fn root(&self) -> PathBuf {
        self.0.join(ROOT)
    }
}

impl Drop for TestRoot {
    fn drop(&mut self) {
        // Never recursive deletion. Only exact generated fixture paths.
        for root in [self.root(),self.0.join(LAYOUT_ROOT)] {
        if let Ok(entries) = fs::read_dir(&root) {
            for entry in entries.flatten() {
                if entry.file_type().is_ok_and(|t| t.is_file()) {
                    let _ = fs::remove_file(entry.path());
                } else {
                    let _ = fs::remove_dir(entry.path());
                }
            }
        }
        let _ = fs::remove_dir(root);
        }
        let _ = fs::remove_dir(&self.0);
    }
}

#[test]
fn language_record_accepts_only_canonical_version_generation_and_enum() {
    for locale in [Locale::En, Locale::Fr, Locale::Ko] {
        let record = Record {
            generation: 1,
            language: locale,
        };
        assert_eq!(Record::parse(&record.name()), Some(record));
    }
    for invalid in [
        "language-v2-0000000000000001-fr",
        "language-v1-0000000000000000-fr",
        "language-v1-0000000000000001-FR",
        "language-v1-0000000000000001-es",
        "language-v1-+000000000000001-fr",
        "language-v1-0000000000000001-fr-extra",
        "language-v1-000000000000000A-fr",
    ] {
        assert_eq!(Record::parse(invalid), None);
    }
}

#[test]
fn first_run_is_read_only_until_selection_then_persists_across_reopen() {
    let lab = TestRoot::new();
    let mut pref = lab.preference(Locale::En);
    assert!(pref.available());
    assert!(!pref.saved());
    assert_eq!(pref.locale(), Locale::En);
    assert!(!lab.root().exists());
    pref.select(Locale::Fr);
    assert!(pref.available());
    assert!(pref.saved());
    assert_eq!(lab.preference(Locale::Ko).locale(), Locale::Fr);
    pref.select(Locale::Ko);
    assert_eq!(lab.preference(Locale::Fr).locale(), Locale::Ko);
    let store = lab.store();
    assert_eq!(
        store.load().unwrap(),
        Some(Record {
            generation: 2,
            language: Locale::Ko
        })
    );
    assert_eq!(fs::read_dir(lab.root()).unwrap().count(), 1);
    pref.select(Locale::Ko);
    assert_eq!(store.load().unwrap().unwrap().generation, 2);
}

#[test]
fn conflicting_instances_preserve_newer_selection_and_degrade_to_session_only() {
    let lab = TestRoot::new();
    let mut a = lab.preference(Locale::En);
    let mut b = lab.preference(Locale::Fr);
    a.select(Locale::Ko);
    b.select(Locale::Fr);
    assert!(!b.available());
    assert_eq!(b.locale(), Locale::Fr);
    assert_eq!(lab.preference(Locale::En).locale(), Locale::Ko);
    b.select(Locale::En);
    assert_eq!(b.locale(), Locale::En);
    assert_eq!(lab.preference(Locale::Fr).locale(), Locale::Ko);
}

#[test]
fn unknown_or_nonempty_records_are_not_overwritten_or_removed() {
    let lab = TestRoot::new();
    fs::create_dir(lab.root()).unwrap();
    let unknown = lab.root().join("language-v9-0000000000000001-fr");
    fs::create_dir(&unknown).unwrap();
    let mut pref = lab.preference(Locale::En);
    assert!(!pref.available());
    pref.select(Locale::Ko);
    assert_eq!(pref.locale(), Locale::Ko);
    assert!(unknown.is_dir());
    assert_eq!(fs::read_dir(lab.root()).unwrap().count(), 1);
}

#[test]
fn a_file_is_not_a_valid_record_and_is_never_opened_as_data() {
    let lab = TestRoot::new();
    fs::create_dir(lab.root()).unwrap();
    let malicious = lab.root().join(
        Record {
            generation: 1,
            language: Locale::Fr,
        }
        .name(),
    );
    fs::write(&malicious, b"sentinel fixture").unwrap();
    let mut pref = lab.preference(Locale::En);
    assert!(!pref.available());
    pref.select(Locale::Ko);
    assert_eq!(fs::read(malicious).unwrap(), b"sentinel fixture");
}

#[test]
fn multiple_records_or_nonempty_directory_are_rejected_without_repair() {
    let lab = TestRoot::new();
    fs::create_dir(lab.root()).unwrap();
    let first = lab.root().join(
        Record {
            generation: 1,
            language: Locale::Fr,
        }
        .name(),
    );
    fs::create_dir(&first).unwrap();
    let second = lab.root().join(
        Record {
            generation: 2,
            language: Locale::Ko,
        }
        .name(),
    );
    fs::create_dir(&second).unwrap();
    assert_eq!(lab.store().load(), Err(Error::Corrupt));
    fs::remove_dir(second).unwrap();
    let content = first.join("unexpected.txt");
    fs::write(&content, b"fixture canary").unwrap();
    let mut pref = lab.preference(Locale::En);
    assert!(!pref.available());
    pref.select(Locale::Ko);
    assert_eq!(fs::read(&content).unwrap(), b"fixture canary");
    fs::remove_file(content).unwrap();
}

#[test]
fn abandoned_writer_marker_stays_intact_and_denies_writes() {
    let lab = TestRoot::new();
    let mut pref = lab.preference(Locale::Fr);
    fs::create_dir(lab.root()).unwrap();
    let marker = lab.root().join(LOCK);
    fs::create_dir(&marker).unwrap();
    pref.select(Locale::Ko);
    assert_eq!(pref.locale(), Locale::Ko);
    assert!(!pref.available());
    assert!(marker.is_dir());
    assert_eq!(fs::read_dir(lab.root()).unwrap().count(), 1);
}

#[test]
fn simultaneous_owning_writer_prevents_other_instance_load_or_save() {
    let lab = TestRoot::new();
    let store = lab.store();
    assert_eq!(store.load(), Ok(None));
    fs::create_dir(lab.root()).unwrap();
    let writer = Writer::acquire(&lab.root()).unwrap();
    assert!(matches!(Writer::acquire(&lab.root()), Err(Error::Busy)));
    assert_eq!(store.load(), Err(Error::Busy));
    assert_eq!(store.save(None, Locale::Fr), Err(Error::Busy));
    drop(writer);
    assert_eq!(store.load(), Ok(None));
    assert_eq!(store.save(None, Locale::Fr).unwrap().language, Locale::Fr);
}

#[test]
fn invalid_parent_is_fail_closed_without_resolving_relative_or_network_paths() {
    for path in [Path::new("relative"), Path::new(r"\\server\share")] {
        assert!(matches!(Store::<Record>::open(path), Err(Error::UnsafePath)));
    }
    let mut pref = LanguagePreference::open(None, Locale::En);
    pref.select(Locale::Fr);
    assert_eq!(pref.locale(), Locale::Fr);
    assert!(!pref.available());
}

#[test]
fn actual_reader_surface_saves_only_language_and_reports_session_fallback() {
    use crate::{
        product_bridge::ProductGate,
        product_read_view::{ReadSurface, view_frame},
        product_reader::Reader,
    };
    use rune::{App, AppSpec, Env, rune_a11y::Action};
    let lab = TestRoot::new();
    let make = |pref: LanguagePreference| {
        let spec = AppSpec::new(
            "Isolated UI preferences test",
            (1080., 680.),
            || ReadSurface::new(Reader::new(ProductGate::default()), Locale::En),
            view_frame,
        );
        let mut rt = App::new(spec).headless_runtime(
            (1080., 680.),
            Env {
                system_dark: true,
                scale: 1.,
            },
        );
        rt.state.attach_language_preference(pref);
        rt.step_headless(0.);
        rt
    };
    let mut rt = make(lab.preference(Locale::En));
    assert!(!lab.root().exists());
    assert!(rt.accessibility_action("product-language-fr", Action::Click, None));
    rt.step_headless(0.017);
    assert!(
        rt.accessibility_json()
            .to_string()
            .contains("Connecter le service")
    );
    assert!(rt.state.take_job().is_none());
    assert_eq!(lab.preference(Locale::En).locale(), Locale::Fr);

    fs::create_dir(lab.root().join(LOCK)).unwrap();
    assert!(rt.accessibility_action("product-language-en", Action::Click, None));
    rt.step_headless(0.017);
    assert!(
        rt.accessibility_json()
            .to_string()
            .contains("Connect to service")
    );
    assert!(rt.state.take_job().is_none());
    assert!(lab.root().join(LOCK).is_dir());
    fs::remove_dir(lab.root().join(LOCK)).unwrap();
    let rt = make(lab.preference(Locale::En));
    assert!(
        rt.accessibility_json()
            .to_string()
            .contains("Connecter le service")
    );
}

#[test]
fn layout_independent_of_existing_language_and_no_account_data() {
    let lab=TestRoot::new();
    let mut language=lab.preference(Locale::En);language.select(Locale::Fr);
    let mut layout=LayoutPreference::open(Some(&lab.0));
    assert!(layout.available()&&!layout.saved());
    assert_eq!(layout.layout(),Layout::default());
    assert!(!lab.0.join(LAYOUT_ROOT).exists());
    let next=Layout{sidebar_collapsed:true,accounts:AccountLayout::Carousel};
    layout.select(next);
    assert!(layout.saved());
    assert_eq!(LayoutPreference::open(Some(&lab.0)).layout(),next);
    assert_eq!(lab.preference(Locale::Ko).locale(),Locale::Fr);
    let names=fs::read_dir(lab.0.join(LAYOUT_ROOT)).unwrap().map(|e|e.unwrap().file_name().to_string_lossy().into_owned()).collect::<Vec<_>>();
    assert_eq!(names,vec!["layout-v1-0000000000000001-closed-carousel"]);
    let mut competing=LayoutPreference::open(Some(&lab.0));
    layout.select(Layout::default());
    competing.select(next);
    assert!(!competing.available());assert_eq!(competing.layout(),next);
    assert_eq!(LayoutPreference::open(Some(&lab.0)).layout(),Layout::default());
    assert_eq!(lab.preference(Locale::Ko).locale(),Locale::Fr);
}

#[test]
fn new_layouts_use_portraits_and_legacy_card_and_carousel_selections_survive() {
    assert_eq!(Layout::default().accounts, AccountLayout::Portraits);
    for (name, expected) in [
        ("grid", AccountLayout::Cards),
        ("carousel", AccountLayout::Carousel),
        ("portraits", AccountLayout::Portraits),
    ] {
        let filename = format!("layout-v1-0000000000000001-open-{name}");
        let record = LayoutRecord::parse(&filename).unwrap();
        assert_eq!(record.layout.accounts, expected);
        assert_eq!(record.name(),filename);
    }
}

#[test]
fn layout_record_rejects_unknown_names_or_nonempty_records_without_repair() {
    for invalid in ["layout-v1-0000000000000000-open-grid","layout-v1-0000000000000001-open-identity","layout-v1-0000000000000001-open-grid-extra","layout-v1-000000000000000A-open-grid"] {
        assert_eq!(LayoutRecord::parse(invalid),None);
    }
    let lab=TestRoot::new();
    let path=lab.0.join(LAYOUT_ROOT);
    fs::create_dir(&path).unwrap();
    let record=path.join("layout-v1-0000000000000001-open-grid");
    fs::create_dir(&record).unwrap();
    let file=record.join("canary");fs::write(&file,b"fixture-only").unwrap();
    let mut layout=LayoutPreference::open(Some(&lab.0));
    assert!(!layout.available());
    layout.select(Layout{sidebar_collapsed:true,accounts:AccountLayout::Cards});
    assert!(layout.layout().sidebar_collapsed);assert!(!layout.saved());
    assert_eq!(fs::read(&file).unwrap(),b"fixture-only");fs::remove_file(file).unwrap();
}
