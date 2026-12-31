//! Account-detail dropdown. Electron's exact action order and fixture
//! eligibility are kept separate from the profile editor. No side effect
//! escapes the preview peer. Unimplemented account flows explain that fact.
use super::*;
use rune::{Align,Color,HasPopup,Key,KeyEvent,Side,Tx};
use peaks_rune::native_lucide::{Glyph,icon};

pub(super) const TRIGGER: &str = "account-more-actions";
const MENU: &str = "account-context-menu";
const CLOSE: &str = "account-context-notice-close";
const LABEL: Lang = ["More Riot account actions","Autres actions du compte Riot","\u{B77C}\u{C774}\u{C5C7} \u{ACC4}\u{C815} \u{CD94}\u{AC00} \u{C791}\u{C5C5}"];

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(super) enum Item { Browser, Qr, Mfa, Copy, Delete }
impl Item {
    fn key(self) -> &'static str { match self {
        Self::Browser=>"account-menu-browser",Self::Qr=>"account-menu-paste-qr",Self::Mfa=>"account-menu-setup-mfa",
        Self::Copy=>"account-menu-copy-totp",Self::Delete=>"account-menu-delete",
    }}
    fn label(self,l:usize)->&'static str { (match self {
        Self::Browser=>["Open Riot account in browser","Ouvrir le compte Riot dans le navigateur","\u{BE0C}\u{B77C}\u{C6B0}\u{C800}\u{C5D0}\u{C11C} \u{B77C}\u{C774}\u{C5C7} \u{ACC4}\u{C815} \u{C5F4}\u{AE30}"],
        Self::Qr=>["Paste a QR","Coller un QR code","QR \u{BD99}\u{C5EC}\u{B123}\u{AE30}"],
        Self::Mfa=>["Set up Riot MFA","Configurer la MFA Riot","\u{B77C}\u{C774}\u{C5C7} MFA \u{C124}\u{C815}"],
        Self::Copy=>["Copy authenticator code","Copier le code d'authentification","\u{C778}\u{C99D} \u{CF54}\u{B4DC} \u{BCF5}\u{C0AC}"],
        Self::Delete=>["Delete account","Supprimer le compte","\u{ACC4}\u{C815} \u{C0AD}\u{C81C}"],
    })[l] }
    fn icon(self,color:Color)->El {
        icon(match self {
            Self::Browser=>Glyph::ExternalLink,
            Self::Qr=>Glyph::QrCode,
            Self::Mfa=>Glyph::ShieldCheck,
            Self::Copy=>Glyph::Copy,
            Self::Delete=>Glyph::Trash2,
        },16.,color)
    }
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(super) enum Context {
    Menu(usize),
    Notice(usize, Item),
}
impl Context { pub(super) fn account(self)->usize {match self {Self::Menu(i)|Self::Notice(i,_)=>i}} }

fn items(index:usize)->Vec<(Item,bool)> {
    let Some(account)=ACCOUNTS.get(index).filter(|_|index<ENROLLED_INDEX) else {return vec![]};
    // These are the same three owned synthetic accounts as Electron's bridge.ts.
    // Its canSaveRiotSession is true for all three; protected reflects hasTotp.
    let mut list=vec![(Item::Browser,true)];
    if State::can_connect(index) {list.push((Item::Qr,true));}
    if !account.protected {list.push((Item::Mfa,true));}
    list.push((Item::Copy,account.protected));
    list.push((Item::Delete,true));
    list
}
fn available(s:&Shell,index:usize)->bool {
    !s.is_locked() && !s.accounts.private && s.route==crate::Route::Accounts
        && s.player_profile.is_none() && s.accounts.panel==Panel::Profile(index)
        && index<ENROLLED_INDEX && s.accounts.has_account(index)
}
fn close(s:&mut Shell,tx:&mut Tx) {
    if let Some(context)=s.accounts.context.take() && available(s,context.account()) {
        tx.instant();tx.focus_when_shown(TRIGGER,tx.focus_visible());
    }
}
fn open(s:&mut Shell,index:usize,tx:&mut Tx) {
    if !available(s,index) {return;}
    s.accounts.context=Some(Context::Menu(index));
    tx.instant();tx.focus_when_shown(Item::Browser.key(),tx.focus_visible());
}
pub(super) fn trigger(s:&Shell,index:usize,accent:bool)->El {
    let color=if accent {t::body()} else {t::primary()};
    action(TRIGGER,LABEL[s.language]).size(34.,34.).px(0.).radius(11.).shrink_by(0.)
        .fill(if accent {t::accent()} else {t::surface()})
        .hover_fill(if accent {t::primary()} else {t::muted()})
        .has_popup(HasPopup::Menu).controls(MENU)
        .expanded(s.accounts.context==Some(Context::Menu(index)))
        .child(icon(Glyph::Ellipsis,18.,color))
        .on_press(move|s:&mut Shell,tx:&mut Tx|open(s,index,tx))
}
fn select(s:&mut Shell,index:usize,item:Item,tx:&mut Tx) {
    if s.accounts.context!=Some(Context::Menu(index)) || !available(s,index)
        || !items(index).contains(&(item,true)) {return;}
    s.accounts.context=None;
    tx.instant();
    match item {
        Item::Delete=>account_edit_flow::open_delete(s,index,tx),
        Item::Copy=>{
            s.request_preview_copy_totp(index);
            s.accounts.context=Some(Context::Notice(index,item));
            tx.focus_when_shown(CLOSE,true);
        },
        _=>{
            // No current-account browser, QR-image or MFA fixture exists.
            // Never replace these with Add Account, live browser, or real QR.
            s.accounts.context=Some(Context::Notice(index,item));
            tx.focus_when_shown(CLOSE,true);
        }
    }
}
fn popup(item:El)->El {
    // Real keyed overlay; Rune aligns right, flips when necessary and clamps
    // against the root viewport. Avoid clipping inside a card/scroll view.
    item.w(302.).min_w(0.).min_h(0.)
        .anchored_fit(TRIGGER,Side::Bottom,Align::End,4.)
        .anchored_margin(8.)
        .radius(9.).fill(Color::srgb(0x1d1d1f))
        .border(1.,Color::srgb(0x333438))
        .shadow(8.,22.,Color::srgba(0x00000088))
        .modal_tx(true,close)
}
fn notice(s:&Shell,index:usize,item:Item)->El {
    let l=s.language;
    let message=match item {
        Item::Browser=>["Preview only. No browser or Riot account opened.","Aper\u{e7}u uniquement. Aucun navigateur ni compte Riot ouvert.","\u{BBF8}\u{B9AC}\u{BCF4}\u{AE30} \u{C804}\u{C6A9}. \u{B77C}\u{C774}\u{C5C7} \u{ACC4}\u{C815}\u{C744} \u{C5F4}\u{C9C0} \u{C54A}\u{C558}\u{C2B5}\u{B2C8}\u{B2E4}."],
        Item::Qr=>["QR image connection is unavailable in this offline preview. No clipboard or image read.","Connexion par image QR indisponible dans cet aper\u{e7}u hors ligne. Aucune image ni presse-papiers lu.","\u{C624}\u{D504}\u{B77C}\u{C778} \u{BBF8}\u{B9AC}\u{BCF4}\u{AE30}\u{C5D0}\u{C11C} QR \u{C5F0}\u{ACB0}\u{C744} \u{C0AC}\u{C6A9}\u{D560} \u{C218} \u{C5C6}\u{C2B5}\u{B2C8}\u{B2E4}."],
        Item::Mfa=>["MFA setup is unavailable in this offline preview. No account or secret changed.","Configuration MFA indisponible dans cet aper\u{e7}u hors ligne. Aucun compte ni secret modifi\u{e9}.","\u{C624}\u{D504}\u{B77C}\u{C778} \u{BBF8}\u{B9AC}\u{BCF4}\u{AE30}\u{C5D0}\u{C11C} MFA\u{B97C} \u{C124}\u{C815}\u{D560} \u{C218} \u{C5C6}\u{C2B5}\u{B2C8}\u{B2E4}."],
        Item::Copy=>["Only the synthetic copy receipt is shown. No system clipboard access.","Seul le r\u{e9}sultat de la copie fictive est affich\u{e9}. Aucun acc\u{e8}s au presse-papiers syst\u{e8}me.","\u{AC00}\u{C0C1} \u{BCF5}\u{C0AC} \u{ACB0}\u{ACFC}\u{B9CC} \u{D45C}\u{C2DC}\u{D569}\u{B2C8}\u{B2E4}."],
        Item::Delete=>unreachable!("delete opens the existing confirmation"),
    }[l];
    let title=item.label(l);
    let close_label=["Close","Fermer","\u{B2EB}\u{AE30}"][l];
    let mut content=col().w_full().gap(10.).child(body(title).wrap().role("heading").level(2))
        .child(subdued(message).wrap().role("status"));
    if item==Item::Copy && let Some(status)=crate::preview_totp_flow::status(s,index) {
        content=content.child(status);
    }
    popup(col().key("account-context-notice").role("dialog").label(title).px(12.).py(12.).gap(12.)
        .child(content).child(action(CLOSE,close_label).h(32.).child(body(close_label)).on_press(close)))
}
fn menu(s:&Shell,index:usize)->El {
    let l=s.language;
    let visible=items(index);
    let keys=visible.iter().filter(|(_,enabled)|*enabled).map(|(item,_)|item.key()).collect::<Vec<_>>();
    let mut content=col().w_full().min_h(0.).gap(2.);
    for (item,enabled) in visible {
        let danger=item==Item::Delete;
        if danger {
            content=content.child(el().w_full().h(1.).fill(t::edge()).role("separator"));
        }
        let color=if danger {Color::srgb(0xff7875)} else if enabled {t::primary()} else {Color::srgb(0x6a6b70)};
        let mut item_view=row().key(item.key()).role("menuitem").label(item.label(l))
            .focusable(enabled).press_on_return().aria_disabled(!enabled)
            .w_full().min_w(0.).h(34.).px(9.).gap(10.).radius(6.).center_y()
            .hover_fill(if enabled{t::muted()}else{Color::TRANSPARENT})
            .child(item.icon(color).shrink_by(0.))
            .child(text(item.label(l)).font(rune::tok::TextStyle::new(13.,450.)).color(color).w_full().truncate_fade().a11y_hidden());
        if enabled {
            let keys=keys.clone();
            item_view=item_view.on_press(move|s:&mut Shell,tx:&mut Tx|select(s,index,item,tx))
                .on_key(move|s:&mut Shell,ev:&KeyEvent,tx:&mut Tx|{
                    if !available(s,index) || s.accounts.context!=Some(Context::Menu(index)) || ev.mods.ctrl || ev.mods.alt || ev.mods.cmd {return false;}
                    let n=keys.iter().position(|key|*key==item.key()).unwrap_or_default();
                    let target=match ev.key {Key::Up=>keys[(n+keys.len()-1)%keys.len()],Key::Down=>keys[(n+1)%keys.len()],Key::Home=>keys[0],Key::End=>keys[keys.len()-1],_=>return false};
                    tx.focus(target,true);true
                });
        }
        content=content.child(item_view);
    }
    popup(col().key(MENU).role("menu").label(LABEL[l]).px(4.).py(4.)
        .child(col().w_full().min_h(0.).scroll(rune::ScrollSpec{stick_bottom:false}).child(content)))
}
pub(crate) fn overlay(s:&Shell)->Option<El> {
    let context=s.accounts.context?;
    let index=context.account();
    if !available(s,index) {return None;}
    Some(match context {Context::Menu(i)=>menu(s,i),Context::Notice(i,item)=>notice(s,i,item)})
}
