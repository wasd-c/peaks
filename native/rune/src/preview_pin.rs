//! Synthetic lock screen. Input stays in the secure editor; there is no vault,
//! persistence, bridge command, credential store or destructive reset here.

use crate::{Shell, theme as t};
use rune::tok::TextStyle;
use rune::{Color, El, TextEdit, col, el, row, text, text_input};
use peaks_rune::native_lucide::{Glyph,icon};

// Public, intentionally different from the Electron fixture, never a real PIN.
const DEMO_CODE: &str = "0427";
const PIN_LABEL: [&str; 3] = [
    "Four-digit demo code",
    "Code fictif à quatre chiffres",
    "네 자리 데모 코드",
];
const TITLE: [&str; 3] = [
    "Peaks is locked",
    "Peaks est verrouillé",
    "Peaks가 잠겨 있어요",
];
const INTRO: [&str; 3] = [
    "Enter the four-digit demo code to continue.",
    "Saisis le code de démo à quatre chiffres pour continuer.",
    "계속하려면 네 자리 데모 코드를 입력하세요.",
];
const USE_DEMO: [&str; 3] = [
    "Demo only. Never enter your actual code.",
    "Démo uniquement. Ne saisis pas ton vrai code.",
    "데모 전용입니다. 실제 코드를 입력하지 마세요.",
];
const CODE_CAPTION: [&str; 3] = ["Demo code", "Code de démo", "데모 코드"];
const INVALID: [&str; 3] = [
    "Enter exactly four digits.",
    "Saisis exactement quatre chiffres.",
    "숫자 네 자리를 입력하세요.",
];
const WRONG: [&str; 3] = [
    "Incorrect demo code.",
    "Code fictif incorrect.",
    "데모 코드가 틀렸습니다.",
];
const FORGOT: [&str; 3] = ["Forgot your code?", "Code oublié ?", "코드를 잊으셨나요?"];
const HELP: [&str; 3] = [
    "There is no vault reset in this preview.",
    "Cet aperçu ne permet pas de réinitialiser un coffre.",
    "이 데모에서는 금고를 초기화할 수 없습니다.",
];
const LANGUAGES: [&str; 3] = ["English", "Français", "한국어"];
const LANGUAGE: [&str; 3] = ["Language", "Langue", "언어"];
const DOT_COUNT: usize = DEMO_CODE.len();

#[derive(Default, Debug, PartialEq, Eq)]
enum Feedback {
    #[default]
    Idle,
    Invalid,
    Wrong,
}

pub(crate) struct State {
    edit: TextEdit,
    feedback: Feedback,
    help: bool,
    locale_open: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            edit: TextEdit::default().secure(),
            feedback: Feedback::Idle,
            help: false,
            locale_open: false,
        }
    }
}

impl State {
    fn edited(&mut self, submit: bool) -> bool {
        let text = self.edit.text.as_str();
        let wanted = text.len() == DOT_COUNT;
        if !text.bytes().all(|c| c.is_ascii_digit())
            || text.len() > DOT_COUNT
            || (submit && !wanted)
        {
            self.edit = TextEdit::default().secure();
            self.feedback = Feedback::Invalid;
            return false;
        }
        if !wanted {
            self.feedback = Feedback::Idle;
            return false;
        }
        let accepted = text == DEMO_CODE;
        self.edit = TextEdit::default().secure();
        self.feedback = if accepted {
            Feedback::Idle
        } else {
            Feedback::Wrong
        };
        accepted
    }

    fn feedback(&self, l: usize) -> Option<&'static str> {
        match self.feedback {
            Feedback::Idle => None,
            Feedback::Invalid => Some(INVALID[l]),
            Feedback::Wrong => Some(WRONG[l]),
        }
    }

    /// The dot tree contains positions, not characters from the editor.
    fn dots(&self) -> [bool; DOT_COUNT] {
        let count = self.edit.text.as_str().len().min(DOT_COUNT);
        std::array::from_fn(|i| i < count)
    }

    #[cfg(test)]
    pub(crate) fn set_test_input(&mut self, demo: &str) {
        self.edit.replace_text(demo);
    }
}

fn caption(content: impl Into<String>) -> El {
    text(content.into())
        .font(TextStyle::new(11.0, 400.0))
        .color(t::secondary())
}

fn button(key: &'static str, label: &'static str) -> El {
    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .press_on_return()
        .focus_border(t::accent())
        .radius(t::step(2.0))
        .hover_fill(t::muted())
}

fn locale(s: &Shell) -> El {
    let l = s.language;
    let mut language = col().key("lock-language").w(t::step(30.0)).child(
        button("locale", LANGUAGE[l])
            .label(format!("{} : {}", LANGUAGE[l], LANGUAGES[l]))
            .w_full()
            .h(t::step(7.0))
            .px(t::step(2.0))
            .center_y()
            .fill(t::card())
            .border(1.0, t::edge())
            .child(
                text(LANGUAGES[l])
                    .font(TextStyle::new(13.0, 400.0))
                    .color(t::primary()),
            )
            .child(el().grow(1.0))
            .child(icon(Glyph::ChevronDown,12.,t::secondary()))
            .on_press(|s: &mut Shell, tx: &mut rune::Tx| {
                tx.instant();
                s.preview_pin.locale_open = !s.preview_pin.locale_open;
            }),
    );
    if s.preview_pin.locale_open {
        let menu = LANGUAGES
            .iter()
            .zip(["lock-en", "lock-fr", "lock-ko"])
            .enumerate()
            .fold(
                col()
                    .key("lock-language-choices")
                    .absolute(0.0, 32.0)
                    .w_full()
                    .px(4.0)
                    .py(4.0)
                    .radius(8.0)
                    .border(1.0, t::edge())
                    .fill(t::card()),
                |menu, (index, (&label, key))| {
                    menu.child(
                        button(key, label)
                            .h(32.0)
                            .w_full()
                            .px(8.0)
                            .center_y()
                            .child(
                                text(label)
                                    .font(TextStyle::new(13.0, 400.0))
                                    .color(t::primary()),
                            )
                            .on_press(move |s: &mut Shell, tx: &mut rune::Tx| {
                                tx.instant();
                                s.preview_pin.locale_open = false;
                                s.update_preview_language(index);
                                tx.focus("preview-pin", true);
                            }),
                    )
                },
            );
        language = language.child(menu);
    }
    language
}

fn round(size: f32, color: Color) -> El {
    row()
        .size(size, size)
        .radius(size / 2.0)
        .center()
        .fill(color)
}

fn heading(l: usize) -> El {
    col()
        .items_center()
        .child(
            round(128.0, t::primary().alpha(0.01)).child(
                round(104.0, t::primary().alpha(0.02)).child(
                    round(80.0, t::surface())
                        .key("preview-lock-emblem")
                        .border(1.0, t::edge())
                        .child(icon(Glyph::LockKeyhole,20.,t::primary())),
                ),
            ),
        )
        .child(el().h(20.0))
        .child(
            text(TITLE[l])
                .font(TextStyle::new(30.0, 700.0))
                .color(t::primary())
                .role("heading")
                .level(1),
        )
        .child(el().h(8.0))
        .child(
            text(INTRO[l])
                .font(TextStyle::new(12.0, 400.0))
                .color(t::secondary()),
        )
}

fn form(s: &Shell) -> El {
    let l = s.language;
    let p = &s.preview_pin;
    const SIZE: f32 = 48.0;
    const GAP: f32 = 20.0;
    const WIDTH: f32 = SIZE * DOT_COUNT as f32 + GAP * (DOT_COUNT - 1) as f32;
    let dots = p
        .dots()
        .into_iter()
        .zip(["pin-dot-0", "pin-dot-1", "pin-dot-2", "pin-dot-3"])
        .fold(row().gap(GAP).center(), |dots, (filled, key)| {
            let paint = match (filled, &p.feedback) {
                (_, Feedback::Wrong) => Color::srgb(0xf87171),
                (true, _) => t::primary(),
                (false, _) => t::primary().alpha(0.22),
            };
            dots.child(round(SIZE, paint).key(key).a11y_hidden())
        });
    let count = p.dots().into_iter().filter(|filled| *filled).count();
    let progress = match l {
        1 => format!("{count} chiffre(s) sur {DOT_COUNT} saisi(s)"),
        2 => format!("숫자 {DOT_COUNT}자리 중 {count}자리 입력"),
        _ => format!("{count} of {DOT_COUNT} digits entered"),
    };
    let field = text_input(&p.edit, TextStyle::new(12.0, 400.0))
        .key("preview-pin")
        .label(PIN_LABEL[l])
        .secure()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .radius(12.0)
        .border(1.0, Color::TRANSPARENT)
        .focus_border(t::accent().alpha(0.72))
        .color(Color::TRANSPARENT)
        .caret_color(Color::TRANSPARENT)
        .selection_color(Color::TRANSPARENT)
        .on_edit(|s: &mut Shell| &mut s.preview_pin.edit)
        .on_input_change(|s: &mut Shell, tx: &mut rune::Tx| submit(s, tx, false))
        .on_submit(|s: &mut Shell, tx: &mut rune::Tx| submit(s, tx, true));

    col()
        .key("mock-pin-form")
        .items_center()
        .child(
            row()
                .key("mock-pin-mask")
                .size(WIDTH, SIZE)
                .role("group")
                .label(progress)
                .center()
                .child(dots)
                .child(field),
        )
        .child(el().h(56.0))
        .child(
            col()
                .items_center()
                .gap(4.0)
                .child(
                    row()
                        .key("mock-pin-feedback")
                        .role("status")
                        .child(caption(p.feedback(l).unwrap_or(USE_DEMO[l]))),
                )
                .child(caption(format!("{}{} {DEMO_CODE}", CODE_CAPTION[l], if l==1 { " :" } else { ":" }))),
        )
}

pub(crate) fn view(s: &Shell, footer: El) -> El {
    let l = s.language;
    let brand = row()
        .key("preview-lock-brand")
        .gap(8.0)
        .center_y()
        .child(icon(Glyph::Mountain,20.,t::primary()))
        .child(
            text("P E A K S")
                .label("Peaks")
                .font(TextStyle::new(12.0, 650.0))
                .color(t::primary()),
        );
    let status = col()
        .key("lock-simulated-activity")
        .grow(1.0)
        .min_w(0.0)
        .child(footer);
    let recovery = col().items_end().gap(4.0);
    let recovery = if s.preview_pin.help {
        recovery.child(
            row()
                .key("preview-pin-help-status")
                .role("status")
                .child(caption(HELP[l])),
        )
    } else {
        recovery
    };
    let recovery = recovery.child(
        button("preview-pin-help", FORGOT[l])
            .h(38.0)
            .px(8.0)
            .center()
            .child(
                text(FORGOT[l])
                    .font(TextStyle::new(13.0, 450.0))
                    .color(t::primary()),
            )
            .on_press(|s: &mut Shell, tx: &mut rune::Tx| {
                tx.instant();
                s.preview_pin.help = !s.preview_pin.help;
            }),
    );
    col()
        .key("preview-locked")
        // Focus the existing secure editor once per entry to the lock screen.
        // Ordinary fixture replies and layout changes must not steal Tab focus.
        .on_mount(|s: &mut Shell, tx: &mut rune::Tx| {
            if s.is_locked() {
                tx.focus_when_shown("preview-pin", false);
            }
        })
        // A background press has no tab stop and does not intercept the
        // locale, recovery or simulated session buttons. Like Electron,
        // blank space or passive text lets the user immediately type.
        .on_background_press(|s: &mut Shell, tx: &mut rune::Tx| {
            if s.is_locked() {
                tx.focus_when_shown("preview-pin", false);
            }
        })
        .press_on_down()
        .w_full()
        .h_full()
        .grow(1.0)
        .min_w(0.0)
        .fill(t::body())
        .radial_gradient(
            [0.5, 0.4],
            [416.0, 316.0],
            [(0.0, t::muted()), (1.0, t::body())],
        )
        .child(
            row()
                .key("lock-entry-header")
                .h(72.0)
                .pt(24.0)
                .px(40.0)
                .center_y()
                .w_full()
                .child(brand),
        )
        .child(
            col()
                .key("lock-entry-content")
                .grow(1.0)
                .min_h(0.0)
                .pb(28.0)
                .w_full()
                .center()
                .child(heading(l))
                .child(el().h(36.0))
                .child(form(s)),
        )
        .child(
            row()
                .h(88.0)
                .w_full()
                .gap(12.0)
                .px(28.0)
                .pt(5.0)
                .pb(23.0)
                .items_end()
                .child(status)
                .child(recovery),
        )
        // Appended last so the locale menu, when expanded, is above the body.
        .child(locale(s).pin(None, Some(24.0), Some(32.0), None))
}

fn submit(s: &mut Shell, tx: &mut rune::Tx, explicit: bool) {
    s.check_preview_pin(explicit);
    // Wiping and replacing the secure editor on error removes its native
    // input focus. Target the new empty editor so the next attempt simply works.
    if s.is_locked() && s.preview_pin.feedback != Feedback::Idle {
        tx.focus_when_shown("preview-pin", false);
    }
}

impl Shell {
    pub(crate) fn check_preview_pin(&mut self, submit: bool) {
        if self.is_locked() && self.preview_pin.edited(submit) {
            self.set_preview_locked(false)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_digits_extra_digits_and_short_submissions() {
        let mut state = State::default();
        for candidate in ["12", "0000", "04270", "abcd", "０４２７", "0 427"] {
            state.set_test_input(candidate);
            assert!(!state.edited(true));
            assert_eq!(state.dots(), [false; 4]);
            assert!(state.edit.text.as_str().is_empty());
            assert!(state.edit.is_secure());
        }
    }

    #[test]
    fn masks_only_length_and_clears_after_wrong_or_correct_entry() {
        let mut state = State::default();
        for partial in ["042", "917"] {
            state.set_test_input(partial);
            assert!(!state.edited(false));
            assert!(state.edit.is_secure());
            assert_eq!(state.dots(), [true, true, true, false]);
        }
        state.set_test_input("9172");
        assert!(!state.edited(false));
        assert_eq!(state.feedback, Feedback::Wrong);
        assert!(state.edit.is_secure());
        assert_eq!(state.dots(), [false; 4]);

        state.set_test_input(DEMO_CODE);
        assert!(state.edited(false));
        assert_eq!(state.feedback, Feedback::Idle);
        assert!(state.edit.is_secure());
        assert_eq!(state.dots(), [false; 4]);
        assert!(state.edit.text.as_str().is_empty());
    }
}
