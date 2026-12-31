//! Settings and release notes backed by a strictly offline native endpoint.
//! The real installer and feed are deliberately not referenced by this module.
use crate::preview_updates_native::{Command, Fixture, Label, NOTES, Phase, Reply, Scenario};
use crate::{Route, Shell, action, body, subdued, theme};
use rune::{El, Tx, col, el, row};
use peaks_rune::native_lucide::{Glyph as Lucide, icon as lucide};
use std::ffi::OsString;
use std::time::Duration;

const NOTES_DIALOG: &str = "preview-release-notes-dialog";
const NOTES_SCROLL: &str = "preview-release-notes-scroll";
const NOTES_DONE: &str = "preview-release-notes-close";

pub(crate) fn reading_area(language: usize) -> El {
    let labels = ["Release notes", "Notes de version", "릴리스 노트"];
    col()
        .key(NOTES_SCROLL)
        .label(labels.get(language).copied().unwrap_or(labels[0]))
        .focusable(true)
        .focus_border(theme::accent())
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
}

#[derive(Default)]
pub(crate) struct State {
    fixture: Fixture,
    notes_open: bool,
    reference_notes: bool,
    ack_error: Option<crate::preview_updates_native::Error>,
}
impl State {
    pub fn new(startup: Startup) -> Self {
        Self {
            fixture: if startup.reference_notes {
                Fixture::reference_notes_074()
            } else {
                Fixture::new(startup.scenario, startup.unread_notes)
            },
            notes_open: false,
            reference_notes: startup.reference_notes,
            ack_error: None,
        }
    }
    pub fn close(&mut self) {
        self.notes_open = false;
        self.ack_error = None;
    }

    #[cfg(test)]
    pub(crate) fn fail_next_ack(&mut self) {
        self.fixture.fail_next_ack();
    }

    #[cfg(test)]
    pub(crate) fn update_phase(&self) -> Phase {
        self.fixture.update().phase
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) struct Startup {
    pub scenario: Scenario,
    pub unread_notes: bool,
    reference_notes: bool,
}
impl Startup {
    pub fn new(scenario: Scenario, unread_notes: bool) -> Self {
        Self {
            scenario,
            unread_notes,
            reference_notes: false,
        }
    }
    pub fn release_notes_reference() -> Self {
        Self {
            scenario: Scenario::Unsupported,
            unread_notes: true,
            reference_notes: true,
        }
    }
}

pub(crate) fn startup(args: impl IntoIterator<Item = OsString>) -> Result<Startup, ()> {
    let mut selected = None;
    let mut unread_notes = false;
    for arg in args.into_iter().skip(1) {
        let Some(arg) = arg.to_str() else {
            continue;
        };
        if arg == "--peaks-preview-unread-notes" {
            if unread_notes {
                return Err(());
            }
            unread_notes = true;
            continue;
        }
        let Some(value) = arg.strip_prefix("--peaks-preview-update-case=") else {
            continue;
        };
        if selected.is_some() {
            return Err(());
        }
        selected = Some(match value {
            "available" => Scenario::Available,
            "up-to-date" => Scenario::UpToDate,
            "error" => Scenario::CheckError,
            "unsupported" => Scenario::Unsupported,
            _ => return Err(()),
        });
    }
    Ok(Startup::new(selected.unwrap_or_default(), unread_notes))
}

fn check(s: &mut Shell) {
    if s.is_locked()
        || s.route != Route::Settings
        || s.settings_tab != 6
        || s.updates.fixture.update().phase.busy()
    {
        return;
    }
    let Some(app) = s.app_handle.clone() else {
        return;
    };
    if let Ok(Reply::Checking(ticket, _)) = s.updates.fixture.invoke(Command::UpdateCheck, None) {
        if std::thread::Builder::new()
            .name("peaks-demo-updates".into())
            .spawn(move || {
                std::thread::sleep(Duration::from_millis(240));
                app.update_if(move |s, _| {
                    let changed = s.updates.fixture.complete_check(ticket).is_some();
                    changed && !s.is_locked() && s.route == Route::Settings && s.settings_tab == 6
                });
            })
            .is_err()
        {
            s.updates.fixture.complete_check(ticket);
        }
    }
}

pub(crate) fn section(s: &Shell) -> El {
    let l = s.language;
    let state = s.updates.fixture.update();
    let demo = Label::Demo.text(l);
    let status = state.settings_message(l);
    let mut card = col()
        .key("preview-update-section")
        .w_full()
        .px(16.0)
        .py(18.0)
        .gap(12.0)
        .child(
            row()
                .w_full().min_w(0.).flex_wrap().gap(10.0)
                .center_y()
                .child(body(Label::SoftwareUpdates.text(l)).min_w(0.).wrap())
                .child(subdued(demo).key("preview-update-demo").min_w(0.).wrap()),
        )
        .child(
            subdued(Label::Version.format_version(l, state.current_version))
                .key("preview-update-version"),
        );
    if !status.is_empty() {
        let key = match state.phase {
            Phase::Checking => "preview-update-checking",
            Phase::Available => "preview-update-available",
            Phase::Error => "preview-update-error",
            Phase::Unsupported => "preview-update-unsupported",
            _ => "preview-update-current",
        };
        card = card.child(subdued(status).key(key).role("status").wrap());
    }
    if state.phase == Phase::Available {
        card = card.child(
            subdued(Label::InstallDisabled.text(l))
                .key("preview-update-install-disabled")
                .wrap(),
        );
    }
    if !state.phase.busy() && state.phase != Phase::Unsupported {
        let label = Label::Check.text(l);
        card = card.child(
            row().child(
                action("preview-update-check", label)
                    .gap(6.)
                    .child(lucide(Lucide::RefreshCw, 16., theme::primary()))
                    .child(body(label))
                    .on_press(check),
            ),
        );
    }
    card
}

pub(crate) fn notes_button(s: &Shell) -> El {
    let label = Label::WhatsNew.text(s.language);
    action("preview-release-notes", label)
        .gap(6.)
        .child(lucide(Lucide::FileText, 16., theme::primary()))
        .child(body(label))
        .on_press(|s: &mut Shell, tx: &mut Tx| {
            if s.route == Route::Settings
                && !s.is_locked()
                && matches!(
                    s.updates.fixture.invoke(Command::ReleaseHistory, None),
                    Ok(Reply::History(_))
                )
            {
                s.updates.notes_open = true;
                // Keyboard users start inside the reading area so arrows and
                // Space scroll without making them hunt for a pointer target.
                let ring = tx.focus_visible();
                let target = if ring { NOTES_SCROLL } else { NOTES_DONE };
                tx.focus_when_shown_in(NOTES_DIALOG, target, ring);
            }
        })
}

fn close(s: &mut Shell, tx: &mut Tx) {
    if s.is_locked() {
        return;
    }
    // The Settings opener is manual. Only automatic notes consume the unread fixture.
    if !s.updates.notes_open && s.updates.fixture.history().pending {
        if let Err(error) = s.updates.fixture.invoke(Command::ReleaseHistoryAck, None) {
            s.updates.ack_error = Some(error);
            return;
        }
    }
    s.updates.close();
    if s.route == Route::Settings {
        tx.focus_when_shown("preview-release-notes", tx.focus_visible());
    }
}

pub(crate) fn overlay(s: &Shell) -> Option<El> {
    let automatic = s
        .updates
        .fixture
        .history()
        .auto_notes_visible(!s.is_locked(), s.route != Route::Accounts);
    let manual = s.updates.notes_open && s.route == Route::Settings && !s.is_locked();
    if !automatic && !manual {
        return None;
    }
    let l = s.language;
    if s.updates.reference_notes {
        return Some(crate::preview_release_reference::overlay(
            l,
            s.updates.ack_error.map(|e| e.message(l)),
            close,
        ));
    }
    let title = Label::WhatsNew.text(l);
    let done = Label::GotIt.text(l);
    let version = s.updates.fixture.history().current_version;
    let mut contents = col().w_full().gap(22.0).px(24.0).pt(24.0).pb(16.0).child(
        col()
            .w_full()
            .gap(8.0)
            .px(20.0)
            .py(18.0)
            .radius(18.0)
            .fill(theme::surface())
            .border(1.0, theme::edge())
            .child(subdued(Label::Summary.text(l)))
            .child(
                rune::text(NOTES.summary.text(l))
                    .font(rune::tok::TextStyle::new(15.0, 650.0))
                    .color(theme::primary())
                    .wrap(),
            ),
    );
    for (n, section) in NOTES.sections.iter().enumerate() {
        if section.lines.is_empty() {
            continue;
        }
        let glyph = ["+", "◈", "↗"].get(n).copied().unwrap_or("•");
        let mut block = col()
            .key(format!("preview-release-note-{n}"))
            .w_full()
            .gap(0.0)
            .px(12.0)
            .child(
                row()
                    .h(48.0)
                    .gap(10.0)
                    .center_y()
                    .child(subdued(glyph))
                    .child(
                        rune::text(section.label.text(l))
                            .font(rune::tok::TextStyle::new(28.0, 700.0))
                            .color(theme::primary()),
                    ),
            );
        for (i, line) in section.lines.iter().enumerate() {
            if i != 0 {
                block = block.child(el().w_full().h(1.0).fill(theme::edge()));
            }
            block = block.child(
                col().w_full().min_h(82.0).justify_center().py(10.0).child(
                    rune::text(line.text(l))
                        .font(rune::tok::TextStyle::new(13.0, 500.0))
                        .color(theme::primary())
                        .wrap(),
                ),
            );
        }
        contents = contents.child(block);
    }
    if let Some(error) = s.updates.ack_error {
        contents = contents.child(subdued(error.message(l)).role("alert"));
    }
    let close_label = ["Close", "Fermer", "닫기"][l];
    let modal = col()
        .key(NOTES_DIALOG)
        .role("dialog")
        .label(title)
        .w_full()
        .max_w(672.0)
        .h_full()
        .max_h(816.0)
        .px(24.0)
        .py(24.0)
        .radius(42.0)
        .border(1.0, rune::Color::srgba(0xece8e174))
        .fill(theme::card())
        .modal_tx(false, close)
        .child(
            row()
                .w_full()
                .h(68.0)
                .px(16.0)
                .gap(10.0)
                .center_y()
                .child(
                    col()
                        .grow(1.0)
                        .gap(2.0)
                        .child(
                            row()
                                .gap(8.0)
                                .center_y()
                                .child(body(title))
                                .child(subdued(Label::Demo.text(l))),
                        )
                        .child(subdued(Label::Version.format_version(l, version))),
                )
                .child(
                    action("preview-release-notes-dismiss", close_label)
                        .child(body("×"))
                        .on_press(close),
                ),
        )
        .child(reading_area(l).child(contents))
        .child(el().w_full().h(1.0).fill(theme::edge()))
        .child(
            row()
                .w_full()
                .h(82.0)
                .px(24.0)
                .center_y()
                .justify_end()
                .fill(theme::surface())
                .child(
                    action(NOTES_DONE, done)
                        .h(34.0)
                        .radius(14.0)
                        .fill(theme::accent())
                        .child(
                            rune::text(format!("✓  {done}"))
                                .font(rune::tok::type_::BODY)
                                .color(theme::body()),
                        )
                        .on_press(close),
                ),
        );
    Some(
        col()
            .key("preview-release-notes-overlay")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .center()
            .px(16.0)
            .py(15.0)
            .fill(rune::Color::srgba(0x00000080))
            .child(modal),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_known_fixture_names_not_urls_or_installer_paths() {
        let args = |items: &[&str]| items.iter().map(OsString::from).collect::<Vec<_>>();
        assert_eq!(
            startup(args(&[
                "peaks",
                "--peaks-preview-update-case=available",
                "--peaks-preview-unread-notes"
            ])),
            Ok(Startup::new(Scenario::Available, true))
        );
        assert_eq!(
            startup(args(&[
                "peaks",
                "--peaks-preview-update-case=https://example.invalid"
            ])),
            Err(())
        );
        assert_eq!(
            startup(args(&[
                "peaks",
                "--peaks-preview-update-case=available",
                "--peaks-preview-update-case=error"
            ])),
            Err(())
        );
    }
}
