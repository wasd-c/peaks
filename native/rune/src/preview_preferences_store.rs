//! Explicitly opted-in preferences for a disposable Windows preview profile.
//! Never point this at Electron userdata, the sidecar, a vault, or a real login.
//! Both the fixed lab root and the named profile must already exist.
//!
//! The single empty revision directory is the record. Encoding the six bounded
//! values in its name allows an atomic same-directory rename without reading
//! any file, accepting file hardlinks, or using unsafe code/extra dependencies.
//! An abandoned writer marker fails closed; select a new disposable profile
//! instead of having the application guess whether to break the lock.

#![forbid(unsafe_code)]

use crate::preview_account_launch::Mode;
use crate::preview_privacy_settings::Interval;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use crate::preview_lab_path::{self as lab_path, PinnedProfile, pin_dir};
#[cfg(test)]
use crate::preview_lab_path::pin_components;

const LAB: &str = "target/preview-preferences-lab";
const LOCK: &str = ".preferences-writing";
const RECORD_LIMIT: usize = 96;
const PROFILE_DEPTH_LIMIT: usize = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Language {
    En,
    #[default]
    Fr,
    Ko,
}

impl Language {
    pub const fn index(self) -> usize {
        match self {
            Self::En => 0,
            Self::Fr => 1,
            Self::Ko => 2,
        }
    }

    pub const fn from_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::En),
            1 => Some(Self::Fr),
            2 => Some(Self::Ko),
            _ => None,
        }
    }

    const fn wire(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Fr => "fr",
            Self::Ko => "ko",
        }
    }

    fn from_wire(raw: &str) -> Option<Self> {
        match raw {
            "en" => Some(Self::En),
            "fr" => Some(Self::Fr),
            "ko" => Some(Self::Ko),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Preferences {
    pub language: Language,
    pub mode: Mode,
    pub auto_lock: Interval,
    pub reduce_motion: bool,
    pub start_minimized: bool,
    pub minimize_on_close: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            language: Language::Fr,
            mode: Mode::Off,
            auto_lock: Interval::default(),
            reduce_motion: false,
            start_minimized: true,
            minimize_on_close: true,
        }
    }
}

/// No path, operating system error text, or persisted field data leaks into UI
/// errors. The caller can choose a fresh lab profile for an unsafe/corrupt one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    Unsupported,
    UnsafePath,
    MissingProfile,
    Corrupt,
    Busy,
    Conflict,
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Record {
    generation: u64,
    preferences: Preferences,
}

impl Record {
    fn name(self) -> String {
        let p = self.preferences;
        format!(
            "peaks-preview-v1-{:016x}-{}-{}-{}-{}{}{}",
            self.generation,
            p.language.wire(),
            p.mode.as_wire(),
            p.auto_lock.minutes(),
            u8::from(p.reduce_motion),
            u8::from(p.start_minimized),
            u8::from(p.minimize_on_close),
        )
    }

    fn parse(name: &str) -> Option<Self> {
        if name.len() > RECORD_LIMIT {
            return None;
        }
        let mut fields = name.strip_prefix("peaks-preview-v1-")?.split('-');
        let generation = u64::from_str_radix(fields.next()?, 16).ok()?;
        if generation == 0 {
            return None;
        }
        let language = Language::from_wire(fields.next()?)?;
        let mode = Mode::from_wire(fields.next()?)?;
        let auto_lock = Interval::from_minutes(fields.next()?.parse().ok()?)?;
        let toggles = fields.next()?.as_bytes();
        let [reduce_motion, start_minimized, minimize_on_close] = *toggles else {
            return None;
        };
        let flag = |raw| match raw {
            b'0' => Some(false),
            b'1' => Some(true),
            _ => None,
        };
        let record = Self {
            generation,
            preferences: Preferences {
                language,
                mode,
                auto_lock,
                reduce_motion: flag(reduce_motion)?,
                start_minimized: flag(start_minimized)?,
                minimize_on_close: flag(minimize_on_close)?,
            },
        };
        (fields.next().is_none() && record.name() == name).then_some(record)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Snapshot {
    path: PathBuf,
    record: Option<Record>,
}

impl Snapshot {
    pub fn preferences(&self) -> Preferences {
        self.record.map(|r| r.preferences).unwrap_or_default()
    }

    pub fn persisted(&self) -> bool {
        self.record.is_some()
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Store {
    relative: PathBuf,
}

impl Store {
    /// Call only from the preview's explicit CLI opt-in. Accept 1–3 existing
    /// descendant names (lowercase ASCII letters/digits, '-' or '_').
    /// A blank profile loads defaults in memory and is not modified on open.
    pub fn open(profile_relative: &Path) -> Result<Self, Error> {
        if !cfg!(windows) {
            return Err(Error::Unsupported);
        }
        let relative = validate_relative(profile_relative)?;
        let store = Self { relative };
        store.pin()?;
        Ok(store)
    }

    pub fn load(&self) -> Result<Snapshot, Error> {
        let profile = self.pin()?;
        if marker_exists(&profile.path)? {
            return Err(Error::Busy);
        }
        let record = read_record(&profile.path, false)?;
        if marker_exists(&profile.path)? {
            return Err(Error::Busy);
        }
        Ok(Snapshot {
            path: profile.path.clone(),
            record,
        })
    }

    /// Compare against the last acknowledged state before writing. No merge,
    /// retry, overwrite of malformed data, or default restoration on error.
    pub fn save(&self, before: &Snapshot, next: Preferences) -> Result<Snapshot, Error> {
        let profile = self.pin()?;
        if before.path != profile.path {
            return Err(Error::Conflict);
        }
        // Reject pre-existing corruption before creating even a writer marker.
        if marker_exists(&profile.path)? {
            return Err(Error::Busy);
        }
        if read_record(&profile.path, false)? != before.record {
            return Err(Error::Conflict);
        }
        if next == before.preferences() {
            return Ok(before.clone());
        }

        let writer = acquire_writer(&profile.path)?;
        let current = read_record(&profile.path, true)?;
        if current != before.record {
            return Err(Error::Conflict);
        }
        let generation = current
            .map_or(Some(1), |r| r.generation.checked_add(1))
            .ok_or(Error::Corrupt)?;
        let updated = Record {
            generation,
            preferences: next,
        };
        let destination = profile.path.join(updated.name());
        if let Some(old) = current {
            // On Windows a directory already at the destination is not
            // replaced. The rename within this pinned parent is the commit.
            fs::rename(profile.path.join(old.name()), destination).map_err(operation_error)?;
        } else {
            fs::create_dir(destination).map_err(operation_error)?;
        }
        drop(writer);
        Ok(Snapshot {
            path: profile.path.clone(),
            record: Some(updated),
        })
    }

    fn pin(&self) -> Result<PinnedProfile, Error> {
        Ok(lab_path::pin_profile(&lab_root(), &self.relative)?)
    }
}

fn lab_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(LAB)
}

fn validate_relative(value: &Path) -> Result<PathBuf, Error> {
    Ok(lab_path::validate_relative(value, PROFILE_DEPTH_LIMIT)?)
}

impl From<lab_path::Error> for Error {
    fn from(error: lab_path::Error) -> Self {
        match error {
            #[cfg(not(windows))]
            lab_path::Error::Unsupported => Self::Unsupported,
            lab_path::Error::UnsafePath => Self::UnsafePath,
            lab_path::Error::Missing => Self::MissingProfile,
            lab_path::Error::Busy => Self::Busy,
            lab_path::Error::Io => Self::Unavailable,
        }
    }
}

fn operation_error(err: io::Error) -> Error {
    match err.kind() {
        io::ErrorKind::NotFound => Error::MissingProfile,
        io::ErrorKind::AlreadyExists | io::ErrorKind::WouldBlock => Error::Busy,
        _ if err.raw_os_error() == Some(32) => Error::Busy, // Win32 sharing violation
        _ => Error::Unavailable,
    }
}

fn marker_exists(path: &Path) -> Result<bool, Error> {
    let marker = path.join(LOCK);
    match fs::symlink_metadata(&marker) {
        Ok(_) => {
            require_empty_directory(&marker)?;
            Ok(true)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(operation_error(e)),
    }
}

fn require_empty_directory(path: &Path) -> Result<(), Error> {
    let _guard = pin_dir(path).map_err(Error::from)?;
    if let Some(entry) = fs::read_dir(path).map_err(operation_error)?.next() {
        entry.map_err(operation_error)?;
        return Err(Error::Corrupt);
    }
    Ok(())
}

fn read_record(profile: &Path, writing: bool) -> Result<Option<Record>, Error> {
    let mut record = None;
    let mut saw_lock = false;
    for (index, entry) in fs::read_dir(profile).map_err(operation_error)?.enumerate() {
        if index >= 2 {
            return Err(Error::Corrupt);
        }
        let entry = entry.map_err(operation_error)?;
        let name = entry.file_name();
        let name = name.to_str().ok_or(Error::Corrupt)?;
        if name == LOCK {
            require_empty_directory(&entry.path()).map_err(directory_changed)?;
            if !writing {
                return Err(Error::Busy);
            }
            saw_lock = true;
        } else {
            let item = Record::parse(name).ok_or(Error::Corrupt)?;
            require_empty_directory(&entry.path()).map_err(directory_changed)?;
            if record.replace(item).is_some() {
                return Err(Error::Corrupt);
            }
        }
    }
    if writing && !saw_lock {
        return Err(Error::Busy);
    }
    Ok(record)
}

fn directory_changed(error: Error) -> Error {
    if error == Error::MissingProfile {
        Error::Busy
    } else {
        error
    }
}

struct WriterMarker(PathBuf);

fn acquire_writer(profile: &Path) -> Result<WriterMarker, Error> {
    let path = profile.join(LOCK);
    fs::create_dir(&path).map_err(operation_error)?;
    Ok(WriterMarker(path))
}

impl Drop for WriterMarker {
    fn drop(&mut self) {
        // Exact newly created empty marker only, never recursive cleanup.
        // On a filesystem error the record stays intact, marker fails closed.
        let _ = fs::remove_dir(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_typed_record_domain_and_canonical_encoding() {
        for language in [Language::En, Language::Fr, Language::Ko] {
            assert_eq!(Language::from_index(language.index()), Some(language));
            for mode in [Mode::Favorite, Mode::Ask, Mode::Off] {
                for interval in Interval::OPTIONS {
                    for toggles in 0..8 {
                        let record = Record {
                            generation: 1,
                            preferences: Preferences {
                                language,
                                mode,
                                auto_lock: interval,
                                reduce_motion: toggles & 1 != 0,
                                start_minimized: toggles & 2 != 0,
                                minimize_on_close: toggles & 4 != 0,
                            },
                        };
                        assert_eq!(Record::parse(&record.name()), Some(record));
                    }
                }
            }
        }
        assert_eq!(Language::from_index(3), None);
        for invalid in [
            "peaks-preview-v2-0000000000000001-fr-off-15-011",
            "peaks-preview-v1-0000000000000000-fr-off-15-011",
            "peaks-preview-v1-0000000000000001-FR-off-15-011",
            "peaks-preview-v1-0000000000000001-fr-tft-15-011",
            "peaks-preview-v1-0000000000000001-fr-off-5.0-011",
            "peaks-preview-v1-0000000000000001-fr-off-2-011",
            "peaks-preview-v1-0000000000000001-fr-off-15-201",
            "peaks-preview-v1-0000000000000001-fr-off-15-011-startAtLogin",
        ] {
            assert_eq!(Record::parse(invalid), None);
        }
        assert_eq!(Record::parse(&"x".repeat(RECORD_LIMIT + 1)), None);
    }

    #[test]
    fn only_a_bounded_portable_relative_profile_name() {
        assert_eq!(
            validate_relative(Path::new("one/tree/profile")).unwrap(),
            Path::new("one").join("tree").join("profile"),
        );
        for name in [
            "",
            "./external",
            "..",
            "p/../q",
            "/root",
            "p/arbitrary.json",
            "p:stream",
            "ad Hoc",
            "con",
            "com1",
            "aux",
            "lpt9",
            "a/b/c/d",
        ] {
            assert_eq!(validate_relative(Path::new(name)), Err(Error::UnsafePath));
        }
        assert_eq!(
            validate_relative(Path::new(&"a".repeat(49))),
            Err(Error::UnsafePath)
        );
    }

    #[cfg(windows)]
    mod windows {
        use super::*;
        use std::sync::atomic::{AtomicU64, Ordering};
        use std::time::{SystemTime, UNIX_EPOCH};

        struct TestProfile {
            name: String,
            path: PathBuf,
        }

        impl TestProfile {
            fn new() -> Self {
                static NEXT: AtomicU64 = AtomicU64::new(0);
                let name = format!(
                    "case-{:x}-{:x}-{:x}",
                    std::process::id(),
                    SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap()
                        .as_nanos(),
                    NEXT.fetch_add(1, Ordering::Relaxed),
                );
                let root = lab_root();
                let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
                let _crate_guard = pin_components(crate_dir).unwrap();
                let create = |path: &Path| match fs::create_dir(path) {
                    Ok(()) => (),
                    Err(err) if err.kind() == io::ErrorKind::AlreadyExists => (),
                    Err(err) => panic!("test directory: {err}"),
                };
                let target = root.parent().unwrap();
                create(target);
                let _target_guard = pin_dir(target).unwrap();
                create(&root);
                let _root_guard = pin_dir(&root).unwrap();
                let path = root.join(&name);
                fs::create_dir(&path).unwrap();
                Self { name, path }
            }

            fn store(&self) -> Store {
                Store::open(Path::new(&self.name)).unwrap()
            }
        }

        impl Drop for TestProfile {
            fn drop(&mut self) {
                // All test fixtures are one level deep except explicit files
                // which those tests clean themselves. Never delete recursively.
                if let Ok(entries) = fs::read_dir(&self.path) {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                            let _ = fs::remove_dir(path);
                        } else {
                            let _ = fs::remove_file(path);
                        }
                    }
                }
                let _ = fs::remove_dir(&self.path);
            }
        }

        #[test]
        fn persist_reload_missing_defaults_noop_and_cross_profile_rejection() {
            let p = TestProfile::new();
            let store = p.store();
            let initial = store.load().unwrap();
            assert!(!initial.persisted());
            assert_eq!(initial.preferences(), Preferences::default());
            assert!(
                !store
                    .save(&initial, initial.preferences())
                    .unwrap()
                    .persisted()
            );
            assert_eq!(fs::read_dir(&p.path).unwrap().count(), 0);
            let changed = Preferences {
                language: Language::Ko,
                mode: Mode::Ask,
                auto_lock: Interval::OnClose,
                reduce_motion: true,
                start_minimized: false,
                minimize_on_close: false,
            };
            let saved = store.save(&initial, changed).unwrap();
            assert!(saved.persisted());
            assert_eq!(p.store().load().unwrap().preferences(), changed);
            let other = TestProfile::new();
            assert_eq!(
                other
                    .store()
                    .save(&saved, Preferences::default())
                    .unwrap_err(),
                Error::Conflict
            );
            assert_eq!(
                other.store().load().unwrap().preferences(),
                Preferences::default()
            );
        }

        #[test]
        fn atomic_replacement_refuses_stale_and_reconstructs_defaults() {
            let p = TestProfile::new();
            let store = p.store();
            let empty = store.load().unwrap();
            let first = store
                .save(
                    &empty,
                    Preferences {
                        reduce_motion: true,
                        ..empty.preferences()
                    },
                )
                .unwrap();
            let next = store.save(&first, Preferences::default()).unwrap();
            assert_eq!(next.preferences(), Preferences::default());
            assert!(next.persisted());
            assert_eq!(fs::read_dir(&p.path).unwrap().count(), 1);
            assert_eq!(
                store.save(&empty, Preferences::default()).unwrap_err(),
                Error::Conflict
            );
            assert_eq!(
                store.save(&first, first.preferences()).unwrap_err(),
                Error::Conflict
            );
        }

        #[test]
        fn concurrent_writers_share_one_revision_and_no_partial_record() {
            let p = TestProfile::new();
            let a = p.store();
            let fresh = a.load().unwrap();
            let old = a
                .save(
                    &fresh,
                    Preferences {
                        reduce_motion: true,
                        ..fresh.preferences()
                    },
                )
                .unwrap();
            let b = p.store();
            let old_b = old.clone();
            let gate = std::sync::Barrier::new(2);
            let (left, right) = std::thread::scope(|scope| {
                let left = scope.spawn(|| {
                    gate.wait();
                    a.save(
                        &old,
                        Preferences {
                            language: Language::En,
                            ..old.preferences()
                        },
                    )
                });
                gate.wait();
                let right = b.save(
                    &old_b,
                    Preferences {
                        language: Language::Ko,
                        ..old_b.preferences()
                    },
                );
                (left.join().unwrap(), right)
            });
            assert_ne!(left.is_ok(), right.is_ok());
            let winner = left.as_ref().or(right.as_ref()).unwrap().preferences();
            let error = left.err().or(right.err()).unwrap();
            assert!(matches!(error, Error::Conflict | Error::Busy), "{error:?}");
            assert_eq!(p.store().load().unwrap().preferences(), winner);
            assert_eq!(fs::read_dir(&p.path).unwrap().count(), 1);
        }

        #[test]
        fn marker_fails_closed_and_another_writer_is_never_removed() {
            let p = TestProfile::new();
            let store = p.store();
            let current = store.load().unwrap();
            let marker = acquire_writer(&p.path).unwrap();
            assert_eq!(store.load().unwrap_err(), Error::Busy);
            let new = Preferences {
                reduce_motion: true,
                ..current.preferences()
            };
            assert_eq!(store.save(&current, new).unwrap_err(), Error::Busy);
            assert!(marker_exists(&p.path).unwrap());
            drop(marker);
            assert_eq!(store.save(&current, new).unwrap().preferences(), new);
        }

        #[test]
        fn malformed_duplicate_extra_and_nonempty_records_are_not_overwritten() {
            let p = TestProfile::new();
            let store = p.store();
            let before = store.load().unwrap();
            let next = Preferences {
                reduce_motion: true,
                ..before.preferences()
            };
            let bad = p
                .path
                .join("peaks-preview-v2-0000000000000001-fr-off-15-011");
            fs::create_dir(&bad).unwrap();
            assert_eq!(store.load().unwrap_err(), Error::Corrupt);
            assert_eq!(store.save(&before, next).unwrap_err(), Error::Corrupt);
            assert!(bad.is_dir());
            assert_eq!(fs::read_dir(&p.path).unwrap().count(), 1);
            fs::remove_dir(&bad).unwrap();
            let saved = store.save(&before, next).unwrap();
            let record = saved.record.unwrap();
            let duplicate = p.path.join(
                Record {
                    generation: 2,
                    ..record
                }
                .name(),
            );
            fs::create_dir(&duplicate).unwrap();
            assert_eq!(store.load().unwrap_err(), Error::Corrupt);
            assert_eq!(
                store.save(&saved, before.preferences()).unwrap_err(),
                Error::Corrupt
            );
            assert_eq!(fs::read_dir(&p.path).unwrap().count(), 2);
            fs::remove_dir(&duplicate).unwrap();
            let original = p.path.join(record.name());
            let child = original.join("not-preferences");
            fs::write(&child, b"synthetic fixture only").unwrap();
            assert_eq!(store.load().unwrap_err(), Error::Corrupt);
            assert_eq!(
                store.save(&saved, before.preferences()).unwrap_err(),
                Error::Corrupt
            );
            assert_eq!(fs::read(&child).unwrap(), b"synthetic fixture only");
            fs::remove_file(child).unwrap();
        }

        #[test]
        fn exhausted_generation_and_oversized_names_fail_closed() {
            let p = TestProfile::new();
            let store = p.store();
            let record = Record {
                generation: u64::MAX,
                preferences: Preferences::default(),
            };
            let path = p.path.join(record.name());
            fs::create_dir(&path).unwrap();
            let last = store.load().unwrap();
            let next = Preferences {
                reduce_motion: true,
                ..last.preferences()
            };
            assert_eq!(store.save(&last, next).unwrap_err(), Error::Corrupt);
            assert!(path.is_dir());
            fs::remove_dir(path).unwrap();
            let oversized = p.path.join("x".repeat(RECORD_LIMIT + 1));
            fs::create_dir(&oversized).unwrap();
            assert_eq!(store.load().unwrap_err(), Error::Corrupt);
            assert!(oversized.is_dir());
        }

        #[test]
        fn does_not_read_or_replace_hardlinked_file_even_with_a_valid_name() {
            let p = TestProfile::new();
            let sibling = TestProfile::new();
            let store = p.store();
            let before = store.load().unwrap();
            let next = Preferences {
                reduce_motion: true,
                ..before.preferences()
            };
            let source = sibling.path.join("unrelated-fixture");
            fs::write(&source, b"not a preferences record").unwrap();
            let file = p.path.join(
                Record {
                    generation: 1,
                    preferences: next,
                }
                .name(),
            );
            fs::hard_link(&source, &file).unwrap();
            assert_eq!(store.load().unwrap_err(), Error::UnsafePath);
            assert_eq!(store.save(&before, next).unwrap_err(), Error::UnsafePath);
            assert_eq!(fs::read(&source).unwrap(), b"not a preferences record");
            assert!(file.is_file());
        }

        #[test]
        fn absolute_missing_and_non_directory_profiles_never_created() {
            let p = TestProfile::new();
            assert_eq!(Store::open(&p.path).unwrap_err(), Error::UnsafePath);
            let absent = PathBuf::from(&p.name).join("not-created");
            assert_eq!(Store::open(&absent).unwrap_err(), Error::MissingProfile);
            assert!(!p.path.join("not-created").exists());
            fs::write(p.path.join("not-a-directory"), b"synthetic").unwrap();
            assert_eq!(
                Store::open(&PathBuf::from(&p.name).join("not-a-directory")).unwrap_err(),
                Error::UnsafePath,
            );
        }
    }
}
