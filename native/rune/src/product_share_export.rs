//! Opt-in local PNG export. Only a user-selected path from the native Save
//! picker may reach this module. The current share receipt and unique modal
//! request are rechecked before encoding or writing. Never replace a file.
use super::{ROOT, ReadSurface, recap_view};
use crate::{native_match_view::report_copy as copy, native_ui::selected_action, theme as t};
use rune::{El, FileDialogOptions, Tx};
use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Component, Path, PathBuf},
};

const SAVE: &str = "product-share-save";
const W: u32 = 1200;
const H: u32 = 675;
const MAX_BYTES: usize = 8 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Export {
    generation: u64,
    phase: Phase,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Idle,
    Choosing,
    Saved,
    Copied,
    CopyFailed,
    Cancelled,
    InvalidPath,
    Exists,
    Unavailable,
    WriteFailed,
}
impl Export {
    pub(super) fn clear(&mut self) {
        // Clear invalidates every outstanding native callback, including a late
        // response from a closed modal reopened on the same match.
        self.generation = self.generation.wrapping_add(1);
        self.phase = Phase::Idle;
    }
}
fn available(s: &ReadSurface) -> bool {
    s.share_open && s.recap_open && s.share_preview.is_some() && recap_view::available(s)
}
fn valid_target(path: &Path) -> bool {
    if !path.is_absolute() || path.as_os_str().len() > 1024 {
        return false;
    }
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
    {
        return false;
    }
    // Existing local fixed-volume or mounted drive directory; no UNC/device
    // path, ADS, relative traversal, shell interpretation or path generation.
    let mut components = path.components();
    #[cfg(windows)]
    {
        use std::path::Prefix;
        let local = match components.next() {
            Some(Component::Prefix(p)) => {
                matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
            }
            _ => false,
        };
        if !local || !matches!(components.next(), Some(Component::RootDir)) {
            return false;
        }
    }
    #[cfg(not(windows))]
    if !matches!(components.next(), Some(Component::RootDir)) {
        return false;
    }
    let normal = |c: Component<'_>| match c {
        Component::Normal(name) => {
            let Some(name) = name.to_str() else {
                return false;
            };
            !name.is_empty()
                && !name.ends_with(['.', ' '])
                && !name
                    .chars()
                    .any(|c| c.is_control() || matches!(c, ':' | '<' | '>' | '"' | '|' | '?' | '*'))
                && !matches!(
                    name.split('.')
                        .next()
                        .unwrap_or_default()
                        .to_ascii_uppercase()
                        .as_str(),
                    "CON"
                        | "NUL"
                        | "PRN"
                        | "AUX"
                        | "COM1"
                        | "COM2"
                        | "COM3"
                        | "COM4"
                        | "COM5"
                        | "COM6"
                        | "COM7"
                        | "COM8"
                        | "COM9"
                        | "LPT1"
                        | "LPT2"
                        | "LPT3"
                        | "LPT4"
                        | "LPT5"
                        | "LPT6"
                        | "LPT7"
                        | "LPT8"
                        | "LPT9"
                )
        }
        _ => false,
    };
    if !components.all(normal) {
        return false;
    }
    // The chosen parent must resolve to an existing directory. Final links and
    // pre-existing entries are rejected atomically by create_new at open.
    let Some(parent) = path.parent() else {
        return false;
    };
    let Ok(parent_meta) = fs::metadata(parent) else {
        return false;
    };
    parent_meta.is_dir()
}
fn encode(image: &rune::Pixels) -> Option<Vec<u8>> {
    image
        .with_rgba(|w, h, bytes| {
            if (w, h) != (W, H) || bytes.len() != (W * H * 4) as usize {
                return None;
            }
            let enc = rune::encode_png_rgba8(w, h, bytes).ok()?;
            (enc.len() >= 45 && enc.len() <= MAX_BYTES).then_some(enc)
        })
        .flatten()
}
fn write_selected(path: PathBuf, image: &rune::Pixels) -> Phase {
    if !valid_target(&path) {
        return Phase::InvalidPath;
    }
    let Some(bytes) = encode(image) else {
        return Phase::Unavailable;
    };
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(1);
    }
    // `create_new` is atomic: existing file, directory, or link is never followed.
    let mut output = match options.open(&path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Phase::Exists,
        Err(_) => return Phase::WriteFailed,
    };
    // No hidden staging path or overwrite. A write failure is reported, not a
    // false success. Retain the failed partial new file rather than deleting a
    // pathname that another process might replace; a new name can be selected.
    if output
        .write_all(&bytes)
        .and_then(|_| output.sync_all())
        .is_err()
    {
        Phase::WriteFailed
    } else {
        Phase::Saved
    }
}
fn choose(s: &mut ReadSurface, tx: &mut Tx) {
    if !available(s) || s.share_export.phase == Phase::Choosing {
        return;
    }
    s.share_export.generation = s.share_export.generation.wrapping_add(1);
    let generation = s.share_export.generation;
    s.share_export.phase = Phase::Choosing;
    let title = s.locale.text([
        "Save anonymous PNG",
        "Enregistrer le PNG anonyme",
        "\u{c775}\u{ba85} PNG \u{c800}\u{c7a5}",
    ]);
    let options = FileDialogOptions {
        title: title.to_owned(),
        file_name: Some("peaks-match.png".to_owned()),
        ..Default::default()
    }
    .filter("PNG", &["png"])
    .add_to_recent(false)
    .confirm_label(title);
    tx.save_file(options, move |s: &mut ReadSurface, result, tx| {
        if !available(s)
            || s.share_export.generation != generation
            || s.share_export.phase != Phase::Choosing
        {
            return;
        }
        s.share_export.phase = match result {
            Ok(Some(path)) => {
                write_selected(path, s.share_preview.as_ref().expect("validated preview"))
            }
            Ok(None) => Phase::Cancelled,
            Err(_) => Phase::Unavailable,
        };
        tx.focus_when_shown_in(ROOT, SAVE, tx.focus_visible());
    });
}
pub(super) fn controls(s: &ReadSurface) -> El {
    let l = s.locale;
    let label = l.text(["Save PNG", "Enregistrer le PNG", "PNG \u{c800}\u{c7a5}"]);
    let enabled = available(s) && s.share_export.phase != Phase::Choosing;
    let mut root = rune::row().w_full().center_y().gap(10.).justify_end();
    let message=match s.share_export.phase {
        Phase::Idle=>None,
        Phase::Copied=>Some(l.text(["Copied","Image copiée","복사됨"])),
        Phase::CopyFailed=>Some(l.text(["Copy failed","Échec de la copie","복사 실패"])),
        Phase::Choosing=>Some(l.text(["Choose a new PNG file.","Choisis un nouveau fichier PNG.","\u{c0c8} PNG \u{d30c}\u{c77c}\u{c744} \u{c120}\u{d0dd}\u{d558}\u{c138}\u{c694}."])),
        Phase::Saved=>Some(l.text(["PNG saved.","PNG enregistr\u{e9}.","PNG \u{c800}\u{c7a5}\u{b428}."])),
        Phase::Cancelled=>Some(l.text(["Save cancelled.","Enregistrement annul\u{e9}.","\u{c800}\u{c7a5} \u{cde8}\u{c18c}."])),
        Phase::InvalidPath=>Some(l.text(["Choose a local .png file.","Choisis un fichier .png local.","\u{b85c}\u{ceec} .png \u{d30c}\u{c77c}\u{c744} \u{c120}\u{d0dd}\u{d558}\u{c138}\u{c694}."])),
        Phase::Exists=>Some(l.text(["File exists. Choose a new name.","Le fichier existe. Choisis un nouveau nom.","\u{d30c}\u{c77c}\u{c774} \u{c874}\u{c7ac}\u{d569}\u{b2c8}\u{b2e4}. \u{c0c8} \u{c774}\u{b984}\u{c744} \u{c120}\u{d0dd}\u{d558}\u{c138}\u{c694}."])),
        Phase::Unavailable=>Some(l.text(["Save unavailable.","Enregistrement indisponible.","\u{c800}\u{c7a5} \u{bd88}\u{ac00}."])),
        Phase::WriteFailed=>Some(l.text(["Save failed; a partial new file may remain.","Enregistrement \u{e9}chou\u{e9} ; un nouveau fichier partiel peut subsister.","\u{c800}\u{c7a5} \u{c2e4}\u{d328}. \u{bd80}\u{bd84} \u{d30c}\u{c77c}\u{c774} \u{b0a8}\u{c744} \u{c218} \u{c788}\u{c2b5}\u{b2c8}\u{b2e4}."])),
    };
    if let Some(message) = message {
        root = root.child(
            copy(message, 12., 550., true)
                .key("product-share-save-status")
                .role("status")
                .grow(1.)
                .min_w(0.)
                .wrap(),
        );
    }
    let copy_label = l.text(["Copy image", "Copier l’image", "이미지 복사"]);
    let clip = crate::native_ui::action("daily-copy-image", copy_label)
        .h(36.)
        .child(copy(copy_label, 13., 600., false));
    root = root.child(if enabled {
        clip.on_press(|s: &mut ReadSurface, tx: &mut Tx| {
            if !available(s) {
                return;
            }
            let generation = s.share_export.generation;
            let Some(image) = s.share_preview.as_ref().and_then(|pixels| {
                pixels.with_rgba(|w, h, b| {
                    rune::ImageCache::new(std::sync::Arc::new(|| {})).rgba(w, h, b.to_vec())
                })
            }) else {
                return;
            };
            tx.copy_image_then(&image, move |s: &mut ReadSurface, result, _| {
                if available(s) && generation == s.share_export.generation {
                    s.share_export.phase = if result.is_ok() {
                        Phase::Copied
                    } else {
                        Phase::CopyFailed
                    };
                }
            });
        })
    } else {
        clip.aria_disabled(true)
    });
    let button = selected_action(SAVE, label, enabled)
        .h(36.)
        .radius(10.)
        .fill(if enabled { t::accent() } else { t::muted() })
        .child(copy(label, 13., 650., false).color(if enabled {
            t::body()
        } else {
            t::secondary()
        }));
    root.child(if enabled {
        button.on_press(choose)
    } else {
        button
            .aria_disabled(true)
            .focusable(false)
            .hover_fill(t::muted())
            .press_fill(t::muted())
    })
}
