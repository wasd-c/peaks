//! Only public copy receipts ever enter the view. The synthetic clipboard
//! belonging to the mock host is not displayed or sent to the OS.
use crate::demo_search::Job;
use crate::preview_totp_delivery::{Delivery, Request};
use crate::{Route, Shell, action, body, subdued};
use peaks_rune::bridge_client::BridgeError;
use rune::{El, row};
use std::sync::{Arc, Mutex};

pub(crate) type Host = Arc<Mutex<Delivery>>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Ticket {
    serial: u64,
    pub epoch: u64,
    pub account: usize,
    pub request: Request,
}

enum Notice {
    None,
    Pending(Ticket),
    Accepted(usize, u64),
    Failed(usize),
}
pub(crate) struct State {
    serial: u64,
    pub host: Host,
    notice: Notice,
}
impl Default for State {
    fn default() -> Self {
        Self {
            serial: 0,
            host: Default::default(),
            notice: Notice::None,
        }
    }
}
impl State {
    pub fn clear(&mut self) {
        self.notice = Notice::None;
        if let Ok(mut delivery) = self.host.lock() {
            delivery.purge();
        }
    }
}
impl Shell {
    pub(crate) fn request_preview_copy_totp(&mut self, account: usize) {
        if self.is_locked()
            || self.accounts.private_mode()
            || self.route != Route::Accounts
            || matches!(self.totp.notice, Notice::Pending(_))
        {
            return;
        }
        let Ok(request) = Request::new(account) else {
            return;
        };
        let Some(serial) = self.totp.serial.checked_add(1) else {
            return;
        };
        self.totp.serial = serial;
        let ticket = Ticket {
            serial,
            epoch: self.vault_epoch,
            account,
            request,
        };
        self.totp.notice = Notice::Pending(ticket);
        if self.dispatch(Job::CopyTotp(ticket)).is_err() {
            self.totp.notice = Notice::Failed(account);
        }
    }
    pub(crate) fn complete_preview_copy_totp(
        &mut self,
        ticket: Ticket,
        result: Result<u64, BridgeError>,
    ) -> bool {
        if self.is_locked()
            || self.accounts.private_mode()
            || self.route != Route::Accounts
            || ticket.epoch != self.vault_epoch
            || !matches!(self.totp.notice,Notice::Pending(active) if ticket==active)
        {
            return false;
        }
        self.totp.notice = match result {
            Ok(seconds) => Notice::Accepted(ticket.account, seconds),
            Err(_) => Notice::Failed(ticket.account),
        };
        true
    }
}
pub(crate) fn button(s: &Shell, account: usize) -> El {
    if !Request::supported(account) || s.is_locked() || s.accounts.private_mode() {
        return row();
    }
    let l = s.language;
    let label = [
        "Copy security code (demo)",
        "Copier le code (démo)",
        "보안 코드 복사 (데모)",
    ][l];
    match s.totp.notice {
        Notice::Pending(ticket) if ticket.account == account => subdued(
            [
                "Simulating copy",
                "Copie simulée en cours",
                "복사 시뮬레이션 중",
            ][l],
        )
        .role("status"),
        _ => {
            let mut view = row().gap(10.).center_y().child(
                action("account-copy-totp", label)
                    .child(body(label))
                    .on_press(move |s: &mut Shell| s.request_preview_copy_totp(account)),
            );
            if let Some(status)=status(s,account) {view=view.child(status);}
            view
        }
    }
}

/// The same synthetic receipt may be rendered in the context notice without
/// mounting a second copy command. No delivery bytes enter the view.
pub(crate) fn status(s:&Shell,account:usize)->Option<El> {
    if s.is_locked() || s.accounts.private_mode() || !Request::supported(account) {return None;}
    let l=s.language;
    match s.totp.notice {
        Notice::Pending(ticket) if ticket.account==account=>Some(subdued([
            "Simulating copy","Copie simulée en cours","\u{BCF5}\u{C0AC} \u{C2DC}\u{BBAC}\u{B808}\u{C774}\u{C158}"][l]).role("status")),
        Notice::Accepted(owner,secs) if owner==account=>{
            let msg=match l {1=>format!("Copie simulée, effacement automatique après {secs} s"),2=>format!("\u{BCF5}\u{C0AC} \u{C2DC}\u{BBAC}\u{B808}\u{C774}\u{C158}, {secs}\u{CD08} \u{D6C4} \u{C0AD}\u{C81C}"),_=>format!("Simulated copy, automatic clearing after {secs} s")};
            Some(subdued(msg).key("account-copy-totp-success").role("status"))
        },
        Notice::Failed(owner) if owner==account=>Some(subdued(["Copy simulation unavailable","Copie simulée indisponible","\u{BCF5}\u{C0AC} \u{BD88}\u{AC00}"][l]).role("status")),
        _=>None,
    }
}
