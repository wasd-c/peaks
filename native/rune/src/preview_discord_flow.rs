//! One-shot read/ack for the local-only Discord setting.
//! This controller is not a Discord driver and never sends match data.
use crate::preview_discord_native::{self as native, Controls, Fixture, Label, Request};
use crate::{Route, Shell, action, body, preference_row, subdued, theme};
use peaks_rune::bridge_commands::NativeAction;
use rune::{El, col};
use peaks_rune::native_lucide::Glyph as Lucide;

#[derive(Default)]
pub(crate) struct State {
    fixture: Fixture,
    controls: Controls,
}
impl State {
    #[cfg(test)]
    pub(crate) fn enabled(&self) -> Option<bool> {
        self.controls.state().map(|state| state.enabled)
    }

    pub fn reset(&mut self) {
        self.controls.reset();
    }
    pub fn set_unlocked(&mut self, unlocked: bool) {
        self.fixture.set_unlocked(unlocked);
        if !unlocked {
            self.reset();
        }
    }
}

pub(crate) fn request(s: &mut Shell, request: Request) {
    if !allowed(s) {
        return;
    }
    let Some(app) = s.app_handle.clone() else {
        return;
    };
    let Some(ticket) = s.discord.controls.begin(request) else {
        return;
    };
    let epoch = s.vault_epoch;
    app.update_if(move |s, _| {
        if epoch != s.vault_epoch || !allowed(s) {
            return s
                .discord
                .controls
                .complete(ticket, Err(native::Error::Cancelled));
        }
        // Capture belongs to a mounted tab; a discarded ticket must not mutate
        // the fixture while another read is pending after remount.
        if s.discord.controls.pending() != Some(ticket) {
            return false;
        }
        debug_assert_eq!(
            NativeAction::DiscordPresence.as_wire(),
            native::NATIVE_COMMAND
        );
        let wire = request.payload();
        let reply = s
            .discord
            .fixture
            .invoke(Some(&wire))
            .and_then(|state| native::State::project(&state.to_wire()));
        s.discord.controls.complete(ticket, reply)
    });
}

fn allowed(s: &Shell) -> bool {
    s.route == Route::Settings && s.settings_tab == 5 && !s.is_locked()
}

pub(crate) fn section(s: &Shell) -> El {
    let l = s.language;
    let label = Label::Share.text(l);
    let controls = &s.discord.controls;
    let key = "preview-discord-toggle";
    let same = controls.value();
    let value = if same {
        ["On", "Activé", "켜짐"][l]
    } else {
        ["Off", "Désactivé", "꺼짐"][l]
    };
    let mut button = action(key, label)
        .h(32.)
        .role("switch")
        .checked(same)
        .disabled(controls.is_disabled())
        .child(body(if controls.is_loading() { "…" } else { value }));
    if !controls.is_disabled() {
        button = button.on_press(move |s: &mut Shell| request(s, Request::set_enabled(!same)));
    }
    let mut group = col()
        .key("preview-discord-settings")
        .w_full()
        .child(preference_row(
            label,
            Some(Label::Description.text(l).into()),
            Lucide::MessageCircle,
            theme::secondary(),
            button,
        ))
        .child(
            col().w_full().px(16.0).pb(12.0).child(
                subdued(Label::PreviewNotice.text(l))
                    .role("status")
                    .key("preview-discord-offline")
                    .wrap(),
            ),
        );
    if let Some(error) = controls.error() {
        group = group.child(
            col()
                .w_full()
                .px(16.)
                .pb(12.)
                .child(subdued(error.label(l)).role("alert").wrap()),
        );
    }
    group
}
