//! Protected native passcode editor; no demo PIN, plaintext rendering,
//! generic input paste, clipboard call, persistence, or recovery action.
use super::{Locale, ReadSurface, status};
use crate::{
    bridge_pin_frame::PinDigits,
    native_ui::{action, body, panel},
};
use rune::{El, InputMode, Key, KeyEvent, SecretInput, Tx, secret_input, tok::TextStyle};

pub(super) const KEY: &str = "product-unlock-pin";

pub(super) struct Editor {
    secret: SecretInput,
    invalid: bool,
    edited: bool,
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            secret: SecretInput::empty(),
            invalid: false,
            edited: false,
        }
    }
}

impl Editor {
    pub(super) fn clear(&mut self) -> bool {
        let changed = self.secret.char_count() != 0 || self.invalid || self.edited;
        self.secret.clear_and_hide();
        self.invalid = false;
        self.edited = false;
        changed
    }

    pub(super) fn take(&mut self) -> Option<PinDigits> {
        let pin = self.secret.expose_secret(PinDigits::parse);
        self.clear();
        self.invalid = pin.is_none();
        pin
    }

    #[cfg(feature = "daily")]
    pub(super) fn complete(&self) -> bool {
        self.secret.char_count() == 4
    }

    fn key_input(s: &mut ReadSurface, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if !s.editing_pin() {
            return false;
        }
        let editor = &mut s.unlock_editor;
        match &ev.key {
            Key::Tab => return false,
            Key::Text(text)
                if !ev.mods.cmd
                    && !ev.mods.ctrl
                    && !ev.mods.alt
                    && text.len() == 1
                    && text.as_bytes()[0].is_ascii_digit() =>
            {
                if editor.secret.char_count() < 4 {
                    editor.secret.set_caret(editor.secret.char_count());
                    editor.secret.insert(text);
                    editor.invalid = false;
                    editor.edited = true;
                    #[cfg(feature="dev-vault")]
                    if s.reader.is_dev_read_only() && editor.secret.char_count()==4 {s.submit_unlock(tx);}
                }
            }
            Key::Backspace => {
                editor.secret.set_caret(editor.secret.char_count());
                let _ = editor.secret.key(ev, None);
                editor.invalid = false;
                editor.edited = true;
            }
            Key::Escape => {
                editor.clear();
            }
            Key::Enter if !tx.key_repeat() => s.submit_unlock(tx),
            // Don't delegate to the generic editing, keymap or clipboard
            // path. Read-only also blocks native menu paste and AT SetValue.
            _ => {}
        }
        true
    }
}

pub(super) fn form(s: &ReadSurface, l: Locale, compact: bool) -> El {
    let name = l.text([
        "Four-digit security code",
        "Code de sécurité à quatre chiffres",
        "네 자리 보안 코드",
    ]);
    let submit = l.text([
        "Unlock the vault",
        "Déverrouiller le coffre",
        "금고 잠금 해제",
    ]);
    #[cfg(feature="dev-vault")]
    if s.reader.is_dev_read_only() {
        use rune::{Color,row,el,col};
        let count=s.unlock_editor.secret.char_count();
        let (size, gap) = if compact { (14., 12.) } else { (48., 20.) };
        let mut dots = row().gap(gap).center().a11y_hidden();
        for pos in 0..4 {
            let fill = if pos < count { crate::theme::primary() } else { Color::srgb(0x474748) };
            dots = dots.child(el().size(size, size).radius(size / 2.).fill(fill));
        }
        let input=secret_input(&s.unlock_editor.secret,TextStyle::new(1.,400.))
            .key(KEY).label(name).single_line().read_only(true).max_len(4)
            .input_mode(InputMode::Numeric).w_full().h_full().color(Color::TRANSPARENT)
            .absolute(0.,0.).fill(Color::TRANSPARENT).border(0.,Color::TRANSPARENT)
            .focus_border(Color::TRANSPARENT)
            .on_secret_edit(|s:&mut ReadSurface|&mut s.unlock_editor.secret)
            .on_input_key(Editor::key_input);
        let field = row().size(size * 4. + gap * 3., 48.).center().child(dots).child(input);
        let mut form = if compact {
            use crate::{native_lucide::{Glyph, icon}, theme as t};
            let title = l.text(["Unlock", "Déverrouiller", "잠금 해제"]);
            row().center_y().gap(12.).px(16.).radius(16.)
                .border(1., t::edge()).fill(t::surface())
                .child(icon(Glyph::LockKeyhole, 16., t::secondary()))
                .child(body(title).key("product-locked"))
                .child(field)
                .on_press(|_: &mut ReadSurface, tx: &mut Tx| {
                    tx.focus_when_shown_in(super::ROOT, KEY, false);
                })
        } else {
            col().w_full().items_center()
                .child(crate::native_ui::subdued(l.text(["Enter your four-digit code to continue.","Saisis ton code à quatre chiffres pour continuer.","계속하려면 네 자리 코드를 입력하세요."])))
                .child(el().h(36.)).child(field).child(el().h(28.))
        }.key("product-unlock-form");
        if s.reader.unlock_rejected() && !s.unlock_editor.edited {
            form=form.child(status("product-unlock-rejected", if matches!(s.reader.page(), super::Page::Locked(crate::product_bridge::PinMode::Create)) {
                "Les codes ne correspondent pas. Recommence."
            } else if compact {
                l.text(["Try again", "Réessaie", "다시 시도하세요"])
            } else { "Code incorrect ou nouvelle tentative trop rapide" }));
        }
        return form;
    }
    let mut surface = panel()
        .key("product-unlock-form")
        .role("region")
        .label(name)
        .px(16.)
        .py(12.)
        .gap(8.)
        .child(body(name))
        .child(
            secret_input(&s.unlock_editor.secret, TextStyle::new(20., 600.))
                .key(KEY)
                .label(name)
                .single_line()
                .read_only(true)
                .max_len(4)
                .input_mode(InputMode::Numeric)
                .h(40.)
                .px(10.)
                .border(1., crate::theme::edge())
                .focus_border(crate::theme::accent())
                .on_secret_edit(|s: &mut ReadSurface| &mut s.unlock_editor.secret)
                .on_input_key(Editor::key_input),
        )
        .child(
            action("product-unlock-submit", submit)
                .child(body(submit))
                .on_press(|s: &mut ReadSurface, tx: &mut Tx| s.submit_unlock(tx)),
        );
    if s.unlock_editor.invalid {
        surface = surface.child(status(
            "product-unlock-invalid",
            l.text([
                "Enter exactly four digits.",
                "Saisis exactement quatre chiffres.",
                "숫자 네 자리를 입력하세요.",
            ]),
        ));
    } else if s.reader.unlock_rejected() && !s.unlock_editor.edited {
        surface = surface.child(status(
            "product-unlock-rejected",
            l.text([
                "The code was not accepted. The vault is still locked.",
                "Le code n’a pas été accepté. Le coffre est toujours verrouillé.",
                "코드가 수락되지 않았습니다. 금고는 여전히 잠겨 있습니다.",
            ]),
        ));
    }
    surface
}
