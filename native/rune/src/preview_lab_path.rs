//! Pinned worktree-local directories, shared by isolated preview capabilities.
use std::{
    fs::{self, File},
    io,
    path::{Component, Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    #[cfg(not(windows))]
    Unsupported,
    UnsafePath,
    Missing,
    Busy,
    Io,
}

pub(crate) fn pin_profile(root: &Path, relative: &Path) -> Result<PinnedProfile, Error> {
    let path = root.join(validate_relative(relative, 3)?);
    let guards = pin_components(&path)?;
    let root = fs::canonicalize(root).map_err(operation_error)?;
    let path = fs::canonicalize(path).map_err(operation_error)?;
    if !is_local_absolute(&root) || path == root || !path.starts_with(&root) {
        return Err(Error::UnsafePath);
    }
    Ok(PinnedProfile {
        path,
        _guards: guards,
    })
}

fn operation_error(err: io::Error) -> Error {
    match err.kind() {
        io::ErrorKind::NotFound => Error::Missing,
        io::ErrorKind::AlreadyExists | io::ErrorKind::WouldBlock => Error::Busy,
        _ if err.raw_os_error() == Some(32) => Error::Busy,
        _ => Error::Io,
    }
}

pub(crate) fn validate_relative(value: &Path, max_depth: usize) -> Result<PathBuf, Error> {
    let mut relative = PathBuf::new();
    let mut depth = 0;
    for component in value.components() {
        let Component::Normal(name) = component else {
            return Err(Error::UnsafePath);
        };
        let name = name.to_str().ok_or(Error::UnsafePath)?;
        let valid = !name.is_empty()
            && name.len() <= 48
            && name.as_bytes()[0].is_ascii_alphanumeric()
            && name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
            && !matches!(name, "con" | "prn" | "aux" | "nul")
            && !(name.len() == 4
                && (name.starts_with("com") || name.starts_with("lpt"))
                && name.as_bytes()[3].is_ascii_digit());
        depth += 1;
        if !valid || depth > max_depth {
            return Err(Error::UnsafePath);
        }
        relative.push(name);
    }
    if depth == 0 {
        return Err(Error::UnsafePath);
    }
    Ok(relative)
}

pub(crate) struct PinnedProfile {
    pub(crate) path: PathBuf,
    _guards: Vec<File>,
}

pub(crate) fn pin_components(path: &Path) -> Result<Vec<File>, Error> {
    if !is_local_absolute(path) {
        return Err(Error::UnsafePath);
    }
    let parts: Vec<_> = path.ancestors().filter(|part| part.is_absolute()).collect();
    parts.into_iter().rev().map(pin_dir).collect()
}

#[cfg(windows)]
fn is_local_absolute(path: &Path) -> bool {
    // Both the unmodified absolute path and its canonical form must be
    // drive paths: no UNC share or device namespace.
    path.is_absolute()
        && matches!(
            path.components().next(),
            Some(Component::Prefix(prefix))
                if matches!(prefix.kind(), std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_))
        )
}

#[cfg(not(windows))]
fn is_local_absolute(path: &Path) -> bool {
    path.is_absolute()
}

#[cfg(windows)]
pub(crate) fn pin_dir(path: &Path) -> Result<File, Error> {
    use std::fs::OpenOptions;
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};

    const FILE_READ_ATTRIBUTES: u32 = 0x80;
    const FILE_SHARE_READ: u32 = 1;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

    // Open each ancestor in order, never following the final entry. Holding
    // these handles disallows changing/removing the checked parent paths until
    // the transaction finishes. Child records/lock use only directory ops.
    let attempt = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(operation_error)?;
    let meta = attempt.metadata().map_err(operation_error)?;
    if !meta.is_dir() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(Error::UnsafePath);
    }
    Ok(attempt)
}

#[cfg(not(windows))]
pub(crate) fn pin_dir(_path: &Path) -> Result<File, Error> {
    Err(Error::Unsupported)
}
