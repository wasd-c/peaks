//! Local presentation preference, independent of the Reader's wire protocol.
//! The caller mounts it only before connecting, while locked, or in Settings.
use super::{Locale, ROOT, ReadSurface};
use crate::{
    native_ui::{body, selected_action, subdued},
    product_reader::Page,
    theme as t,
};
use rune::{El, Tx, col, row};

const LANGUAGES: [(Locale, &str, &str); 3] = [
    (Locale::En, "product-language-en", "English"),
    (Locale::Fr, "product-language-fr", "Fran\u{E7}ais"),
    (
        Locale::Ko,
        "product-language-ko",
        "\u{D55C}\u{AD6D}\u{C5B4}",
    ),
];

impl Locale {
    /// Same first-supported-language rule as the Electron locale selector.
    /// This consumes only a caller-provided list of language tags.
    pub fn from_preferred_languages(tags: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        tags.into_iter()
            .find_map(|tag| {
                let base = tag.as_ref().split(['-', '_']).next()?;
                if base.eq_ignore_ascii_case("fr") {
                    Some(Self::Fr)
                } else if base.eq_ignore_ascii_case("ko") {
                    Some(Self::Ko)
                } else if base.eq_ignore_ascii_case("en") {
                    Some(Self::En)
                } else {
                    None
                }
            })
            .unwrap_or(Self::En)
    }

    fn key(self) -> &'static str {
        LANGUAGES
            .iter()
            .find(|(locale, _, _)| *locale == self)
            .map(|(_, key, _)| *key)
            .expect("all supported locales have a control")
    }
}

fn enabled(s: &ReadSurface) -> bool {
    s.transport_available
        && (!s.reader.loading() || s.editing_pin())
        && (matches!(s.reader.page(), Page::Disconnected | Page::Locked(_))
            || (s.reader.page() == Page::Settings
                && s.settings_section == super::settings_view::Section::Appearance))
}

fn select(s: &mut ReadSurface, tx: &mut Tx, locale: Locale) {
    // Not a Reader intent: this never issues a bridge job, modifies a
    // preference receipt, changes privacy state or affects stored accounts.
    if !enabled(s) {
        return;
    }
    #[cfg(all(windows, any(feature = "product-installed-host", feature="daily", test)))]
    if let Some(preference) = s.language_preference.as_mut()
        && (s.locale != locale || (preference.available() && !preference.saved()))
    {
        preference.select(locale);
    }
    #[cfg(feature="dev-vault")]
    if s.dev.language_open {
        s.dev.language_open=false;
        s.locale=locale;
        tx.focus_when_shown_in(ROOT,super::unlock_view::KEY,false);
        return;
    }
    if s.locale != locale {
        s.locale = locale;
        // Avoid cross-fading obsolete copy. Keep the keyboard in this group.
        tx.instant();
        tx.focus_when_shown_in(ROOT, locale.key(), tx.focus_visible());
    }
}

pub(super) fn entry_visible(s: &ReadSurface) -> bool {
    enabled(s) && matches!(s.reader.page(), Page::Disconnected | Page::Locked(_))
}

fn controls(s: &ReadSurface) -> El {
    let active = s.locale;
    let name = active.text(["Language", "Langue", "\u{C5B8}\u{C5B4}"]);
    let disabled = !enabled(s);
    row()
        .key("product-language-selector")
        .role("radiogroup")
        .label(name)
        .center_y()
        .gap(6.)
        .focus_group()
        .children(LANGUAGES.into_iter().map(move |(locale, key, label)| {
            let selected = active == locale;
            let chrome = selected_action(key, label, selected);
            let chrome = if disabled {
                chrome.hover_fill(t::selected_fill(selected)).press_fill(t::selected_fill(selected))
            } else {
                chrome
            };
            chrome
                .h(32.)
                .radius(8.)
                .role("radio")
                .focus_selected(selected)
                .checked(selected)
                .aria_disabled(disabled)
                .border(1., if selected { t::accent() } else { t::edge() })
                .child(body(label).color(t::selected_foreground(selected)))
                .on_press(move |s: &mut ReadSurface, tx: &mut Tx| select(s, tx, locale))
        }))
}

pub(super) fn entry(s: &ReadSurface) -> El {
    #[cfg(feature="dev-vault")]
    if s.reader.is_dev_read_only() && matches!(s.reader.page(),Page::Locked(_)) && !s.dev.language_open {
        let name=s.locale.text(["English","Français","한국어"]);
        return crate::native_ui::action("dev-language",name)
            .h(28.).w(120.).radius(8.).justify_between().fill(t::card()).border(1.,t::edge())
            .child(body(name))
            .child(crate::native_lucide::icon(crate::native_lucide::Glyph::ChevronDown,14.,t::secondary()))
            .on_press(|s:&mut ReadSurface|s.dev.language_open=true);
    }
    controls(s)
}

pub(super) fn settings_controls(s: &ReadSurface) -> El {
    let l = s.locale;
    #[cfg(all(windows, any(feature = "product-installed-host", feature="daily", test)))]
    let (available, persisted) = s
        .language_preference
        .as_ref()
        .map_or((false, false), |p| (p.available(), p.saved()));
    #[cfg(not(all(windows, any(feature = "product-installed-host", feature="daily", test))))]
    let (available, persisted) = (false, false);
    let detail = if persisted {
        l.text([
            "Saved on this device.",
            "Enregistr\u{E9} sur cet appareil.",
            "\u{C774} \u{AE30}\u{AE30}\u{C5D0} \u{C800}\u{C7A5}\u{B429}\u{B2C8}\u{B2E4}.",
        ])
    } else if available {
        l.text([
            "Language changes are saved on this device.",
            "Les changements de langue sont enregistr\u{E9}s sur cet appareil.",
            "\u{C5B8}\u{C5B4} \u{BCC0}\u{ACBD}\u{C0AC}\u{D56D}\u{C740} \u{C774} \u{AE30}\u{AE30}\u{C5D0} \u{C800}\u{C7A5}\u{B429}\u{B2C8}\u{B2E4}.",
        ])
    } else {
        l.text([
            "Applies until Peaks is closed.",
            "S'applique jusqu'\u{E0} la fermeture de Peaks.",
            "Peaks\u{B97C} \u{B2EB}\u{C744} \u{B54C}\u{AE4C}\u{C9C0} \u{C801}\u{C6A9}\u{B429}\u{B2C8}\u{B2E4}.",
        ])
    };
    col()
        .key("product-language-setting")
        .gap(5.)
        .child(controls(s))
        .child(subdued(detail).key("product-language-persistence"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_supported_system_language_wins_with_english_fallback() {
        for (tags, expected) in [
            (vec!["fr-FR", "en-US"], Locale::Fr),
            (vec!["zh-CN", "KO_kr", "fr"], Locale::Ko),
            (vec!["de-DE", "EN", "fr"], Locale::En),
            (vec!["french", "france", "ko"], Locale::Ko),
            (vec!["de-DE", "es"], Locale::En),
            (vec![], Locale::En),
        ] {
            assert_eq!(Locale::from_preferred_languages(tags), expected);
        }
    }
}
