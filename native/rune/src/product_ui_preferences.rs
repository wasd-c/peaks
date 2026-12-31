//! Independent, non-secret native UI settings for an attested installed host.
//! Never read Electron browser storage, the Python profile, or the keyring.
//!
//! Each fixed preference directory contains one empty version/revision/value directory. No record files
//! are opened (including hardlinks); same-directory rename is the commit.
//! A writer marker serializes cooperating applications and stale snapshots
//! are rejected rather than overwritten. Crash remnants fail to session-only.
use crate::product_read_view::{AccountLayout, Locale};
use std::{
    fs::{self, File, OpenOptions},
    io::ErrorKind,
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Component, Path, PathBuf, Prefix},
};

const ROOT: &str = "PeaksRuneUI";
const LAYOUT_ROOT: &str = "PeaksRuneLayout";
const LOCK: &str = ".language-writing-v1";
const PREFIX: &str = "language-v1-";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Error {
    UnsafePath,
    Missing,
    Corrupt,
    Busy,
    Conflict,
    Unavailable,
}

fn io_error(error: std::io::Error) -> Error {
    match error.kind() {
        ErrorKind::NotFound => Error::Missing,
        ErrorKind::AlreadyExists | ErrorKind::WouldBlock => Error::Busy,
        _ if error.raw_os_error() == Some(32) => Error::Busy,
        _ => Error::Unavailable,
    }
}

trait StoredRecord: Copy + Eq {
    type Value: Copy + Eq;
    const ROOT: &'static str;
    const LOCK: &'static str;
    fn name(self) -> String;
    fn parse(name: &str) -> Option<Self>;
    fn generation(self) -> u64;
    fn value(self) -> Self::Value;
    fn next(generation: u64, value: Self::Value) -> Self;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Record {
    generation: u64,
    language: Locale,
}

impl Record {
    fn name(self) -> String {
        let language = match self.language {
            Locale::En => "en",
            Locale::Fr => "fr",
            Locale::Ko => "ko",
        };
        format!("{PREFIX}{:016x}-{language}", self.generation)
    }

    fn parse(name: &str) -> Option<Self> {
        let (generation, language) = name.strip_prefix(PREFIX)?.split_once('-')?;
        if generation.len() != 16 {
            return None;
        }
        let generation = u64::from_str_radix(generation, 16).ok()?;
        let language = match language {
            "en" => Locale::En,
            "fr" => Locale::Fr,
            "ko" => Locale::Ko,
            _ => return None,
        };
        let record = Self {
            generation,
            language,
        };
        (generation != 0 && record.name() == name).then_some(record)
    }
}

impl StoredRecord for Record {
    type Value = Locale;
    const ROOT: &'static str = ROOT;
    const LOCK: &'static str = LOCK;
    fn name(self) -> String { Record::name(self) }
    fn parse(name: &str) -> Option<Self> { Record::parse(name) }
    fn generation(self) -> u64 { self.generation }
    fn value(self) -> Locale { self.language }
    fn next(generation: u64, language: Locale) -> Self { Self {generation,language} }
}

/// These four values are presentation only: never a remembered account index,
/// identity, query, token, active session, permission or transport setting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Layout {
    pub sidebar_collapsed: bool,
    pub accounts: AccountLayout,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct LayoutRecord { generation: u64, layout: Layout }

impl StoredRecord for LayoutRecord {
    type Value = Layout;
    const ROOT: &'static str = LAYOUT_ROOT;
    const LOCK: &'static str = ".layout-writing-v1";
    fn name(self) -> String {
        format!("layout-v1-{:016x}-{}-{}", self.generation,
            if self.layout.sidebar_collapsed {"closed"} else {"open"},
            match self.layout.accounts {
                AccountLayout::Carousel => "carousel",
                // Existing daily builds stored the horizontal cards as "grid".
                AccountLayout::Cards => "grid",
                AccountLayout::Portraits => "portraits",
            })
    }
    fn parse(name: &str) -> Option<Self> {
        let mut parts = name.strip_prefix("layout-v1-")?.split('-');
        let generation = parts.next()?;
        if generation.len()!=16 {return None;}
        let generation=u64::from_str_radix(generation,16).ok()?;
        let sidebar_collapsed=match parts.next()? {"closed"=>true,"open"=>false,_=>return None};
        let accounts=match parts.next()? {
            "carousel" => AccountLayout::Carousel,
            "grid" => AccountLayout::Cards,
            "portraits" => AccountLayout::Portraits,
            _=>return None,
        };
        let record=Self{generation,layout:Layout{sidebar_collapsed,accounts}};
        (generation!=0 && parts.next().is_none() && record.name()==name).then_some(record)
    }
    fn generation(self) -> u64 { self.generation }
    fn value(self) -> Layout { self.layout }
    fn next(generation:u64,layout:Layout)->Self {Self{generation,layout}}
}

fn local_absolute(path: &Path) -> bool {
    path.is_absolute()
        && matches!(
            path.components().next(),
            Some(Component::Prefix(prefix))
                if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
        )
        && !path
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
}

fn pin_dir(path: &Path) -> Result<File, Error> {
    const FILE_READ_ATTRIBUTES: u32 = 0x80;
    const FILE_SHARE_READ: u32 = 1;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    let handle = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(io_error)?;
    let meta = handle.metadata().map_err(io_error)?;
    if !meta.is_dir() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(Error::UnsafePath);
    }
    Ok(handle)
}

fn pin_ancestors(path: &Path) -> Result<Vec<File>, Error> {
    if !local_absolute(path) {
        return Err(Error::UnsafePath);
    }
    let ancestors: Vec<_> = path.ancestors().filter(|p| p.is_absolute()).collect();
    if ancestors.len() > 64 {
        return Err(Error::UnsafePath);
    }
    ancestors.into_iter().rev().map(pin_dir).collect()
}

fn empty_dir(path: &Path) -> Result<File, Error> {
    let guard = pin_dir(path)?;
    if let Some(entry) = fs::read_dir(path).map_err(io_error)?.next() {
        entry.map_err(io_error)?;
        return Err(Error::Corrupt);
    }
    Ok(guard)
}

struct PinnedRoot {
    path: PathBuf,
    _guards: Vec<File>,
}

/// Store's parent must come from the already-attested installed permit.
/// This private type never accepts a path from CLI, settings payload, or env.
struct Store<R: StoredRecord = Record> {
    parent: PathBuf,
    record: std::marker::PhantomData<R>,
}

impl<R: StoredRecord> Store<R> {
    fn open(parent: &Path) -> Result<Self, Error> {
        let _guards = pin_ancestors(parent)?;
        let canonical = fs::canonicalize(parent).map_err(io_error)?;
        if !local_absolute(&canonical) {
            return Err(Error::UnsafePath);
        }
        Ok(Self { parent: canonical, record: std::marker::PhantomData })
    }

    /// Only the one fixed child directory may be created, and only on save.
    fn pin_root(&self, create: bool) -> Result<Option<PinnedRoot>, Error> {
        let mut guards = pin_ancestors(&self.parent)?;
        if fs::canonicalize(&self.parent).map_err(io_error)? != self.parent {
            return Err(Error::UnsafePath);
        }
        let path = self.parent.join(R::ROOT);
        let root = match pin_dir(&path) {
            Ok(root) => root,
            Err(Error::Missing) if !create => return Ok(None),
            Err(Error::Missing) => {
                match fs::create_dir(&path) {
                    Ok(()) => (),
                    Err(e) if e.kind() == ErrorKind::AlreadyExists => (),
                    Err(e) => return Err(io_error(e)),
                }
                pin_dir(&path)?
            }
            Err(e) => return Err(e),
        };
        guards.push(root);
        if fs::canonicalize(&path).map_err(io_error)? != path {
            return Err(Error::UnsafePath);
        }
        Ok(Some(PinnedRoot {
            path,
            _guards: guards,
        }))
    }

    fn load(&self) -> Result<Option<R>, Error> {
        let Some(root) = self.pin_root(false)? else {
            return Ok(None);
        };
        if marker_exists(&root.path, R::LOCK)? {
            return Err(Error::Busy);
        }
        let record = read_record::<R>(&root.path, false)?;
        if marker_exists(&root.path, R::LOCK)? {
            return Err(Error::Busy);
        }
        Ok(record)
    }

    fn save(&self, before: Option<R>, value: R::Value) -> Result<R, Error> {
        // Check fresh state, before even creating a writer marker.
        if self.load()? != before {
            return Err(Error::Conflict);
        }
        if let Some(record) = before
            && record.value() == value
        {
            return Ok(record);
        }
        let root = self.pin_root(true)?.ok_or(Error::Missing)?;
        let writer = Writer::acquire_named(&root.path, R::LOCK)?;
        if read_record::<R>(&root.path, true)? != before {
            return Err(Error::Conflict);
        }
        let generation = before
            .map_or(Some(1), |r| r.generation().checked_add(1))
            .ok_or(Error::Corrupt)?;
        let next = R::next(generation,value);
        let destination = root.path.join(next.name());
        match before {
            Some(record) => fs::rename(root.path.join(record.name()), destination),
            None => fs::create_dir(destination),
        }
        .map_err(io_error)?;
        // Verify the exact committed record and that the writer marker is
        // gone before reporting it as persisted. A competing later edit
        // means we cannot claim to own the current value.
        drop(writer);
        drop(root);
        if self.load()? == Some(next) {
            Ok(next)
        } else {
            Err(Error::Conflict)
        }
    }
}

fn marker_exists(path: &Path, lock: &str) -> Result<bool, Error> {
    match empty_dir(&path.join(lock)) {
        Ok(_) => Ok(true),
        Err(Error::Missing) => Ok(false),
        Err(e) => Err(e),
    }
}

fn read_record<R: StoredRecord>(path: &Path, writing: bool) -> Result<Option<R>, Error> {
    let mut record = None;
    let mut saw_lock = false;
    for entry in fs::read_dir(path).map_err(io_error)? {
        let entry = entry.map_err(io_error)?;
        let name = entry.file_name();
        let name = name.to_str().ok_or(Error::Corrupt)?;
        if name == R::LOCK {
            if !writing {
                return Err(Error::Busy);
            }
            let _marker_guard = empty_dir(&entry.path())?;
            saw_lock = true;
            continue;
        }
        let candidate = R::parse(name).ok_or(Error::Corrupt)?;
        if record.replace(candidate).is_some() {
            return Err(Error::Corrupt);
        }
        let _guard = empty_dir(&entry.path())?;
    }
    if writing && !saw_lock {
        return Err(Error::Busy);
    }
    Ok(record)
}

struct Writer {
    path: PathBuf,
    guard: Option<File>,
}

impl Writer {
    #[cfg(test)]
    fn acquire(parent: &Path) -> Result<Self, Error> { Self::acquire_named(parent,LOCK) }

    fn acquire_named(parent:&Path,lock:&str)->Result<Self,Error> {
        let path = parent.join(lock);
        fs::create_dir(&path).map_err(io_error)?;
        // If this fresh directory cannot be verified, leave it in place.
        // Never delete an unverified replacement.
        let guard = empty_dir(&path)?;
        Ok(Self {
            path,
            guard: Some(guard),
        })
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        self.guard.take();
        // Only this transaction's newly created empty marker. No recursive
        // deletion or recovery of an abandoned/unknown marker.
        let _ = fs::remove_dir(&self.path);
    }
}

/// Persistence authority follows the installed-host construction; tests use
/// a separate worktree lab. A broken or conflicting store is never repaired
/// automatically; users may continue to change only the in-memory language.
pub(crate) struct LanguagePreference {
    store: Option<(Store, Option<Record>)>,
    locale: Locale,
}

impl LanguagePreference {
    #[cfg(feature = "product-installed-host")]
    pub(crate) fn for_installed(
        permit: &crate::product_startup::InstalledPermit,
        fallback: Locale,
    ) -> Self {
        Self::open(permit.ui_preferences_parent(), fallback)
    }

    pub(crate) fn open(parent: Option<&Path>, fallback: Locale) -> Self {
        let store = parent
            .and_then(|path| Store::<Record>::open(path).ok())
            .and_then(|store| store.load().ok().map(|record| (store, record)));
        let locale = store
            .as_ref()
            .and_then(|(_, record)| *record)
            .map(|r| r.language)
            .unwrap_or(fallback);
        Self { store, locale }
    }

    pub(crate) fn locale(&self) -> Locale {
        self.locale
    }

    pub(crate) fn available(&self) -> bool {
        self.store.is_some()
    }

    pub(crate) fn saved(&self) -> bool {
        self.store
            .as_ref()
            .and_then(|(_, record)| *record)
            .is_some_and(|record| record.language == self.locale)
    }

    /// Acknowledge only a successful atomic native preference write. If it
    /// fails, apply the requested presentation locale in-session anyway.
    pub(crate) fn select(&mut self, locale: Locale) {
        self.locale = locale;
        if let Some((store, before)) = self.store.as_mut() {
            match store.save(*before, locale) {
                Ok(record) => *before = Some(record),
                Err(_) => self.store = None,
            }
        }
    }
}

/// Layout is independent of the existing language record and uses a separate
/// fixed root, so existing saved language remains readable without migration.
pub(crate) struct LayoutPreference {
    store: Option<(Store<LayoutRecord>,Option<LayoutRecord>)>,
    layout: Layout,
}

impl LayoutPreference {
    #[cfg(feature = "product-installed-host")]
    pub(crate) fn for_installed(permit: &crate::product_startup::InstalledPermit) -> Self {
        Self::open(permit.ui_preferences_parent())
    }
    pub(crate) fn open(parent: Option<&Path>) -> Self {
        let store=parent.and_then(|path| Store::<LayoutRecord>::open(path).ok())
            .and_then(|store| store.load().ok().map(|record|(store,record)));
        let layout=store.as_ref().and_then(|(_,record)|*record).map(|r|r.layout).unwrap_or_default();
        Self{store,layout}
    }
    pub(crate) fn layout(&self)->Layout {self.layout}
    pub(crate) fn available(&self)->bool {self.store.is_some()}
    pub(crate) fn saved(&self)->bool {
        self.store.as_ref().and_then(|(_,r)|*r).is_some_and(|r|r.layout==self.layout)
    }
    pub(crate) fn select(&mut self,layout:Layout) {
        self.layout=layout;
        if let Some((store,before))=self.store.as_mut(){
            match store.save(*before,layout){Ok(record)=>*before=Some(record),Err(_)=>self.store=None}
        }
    }
}

#[cfg(test)]
#[path = "product_ui_preferences_tests.rs"]
mod tests;
