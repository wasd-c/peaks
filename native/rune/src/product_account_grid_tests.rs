//! Actual Product app, dispatcher, Gate and Worker; only the peer data is fake.
use super::*;
use crate::locked_product_host::fixture_read_app;
use rune::{Key, KeyEvent};
use std::time::Instant;
#[path = "../qa/shared_watchlist_capture.rs"]
mod capture;

const C: &str = "account-2dfc7f24-63a1-450d-b85e-8160ce2d04bc";

fn ranks(a: (&str, &str, u32), b: (&str, &str, u32), t: Option<(&str, &str, u32)>) -> Value {
    let rank = |game, (tier, division, rating)| json!({"game":game,"tier":tier,"division":division,"rating":rating});
    let mut ranks = vec![rank("League of Legends", a), rank("VALORANT", b)];
    if let Some(t) = t {
        ranks.push(rank("Teamfight Tactics", t));
    }
    json!(ranks)
}

fn fixture() -> Value {
    let row = |id, name, has_totp, ranks| {
        json!({
            "id":id,"owned":true,"riotId":name,"hasTotp":has_totp,"ranks":ranks,"puuid":"wire-canary"
        })
    };
    state(
        false,
        vec![
            row(
                A,
                "Aurélïne#EUW",
                true,
                ranks(
                    ("diamond", "IV", 62),
                    ("ascendant", "II", 74),
                    Some(("emerald", "II", 31)),
                ),
            ),
            row(
                B,
                "peaks#0001",
                true,
                ranks(("emerald", "I", 94), ("diamond", "III", 41), None),
            ),
            row(
                C,
                "serein#quiet",
                false,
                ranks(("platinum", "II", 17), ("gold", "II", 88), None),
            ),
        ],
        Some(A),
        false,
    )
}

fn await_view(rt: &mut Runtime<ReadSurface>, key: &str) {
    let deadline = Instant::now() + WAIT;
    while rt.find(key).is_none() {
        assert!(Instant::now() < deadline, "{key} missing");
        thread::sleep(Duration::from_millis(5));
        rt.step_headless(0.017);
    }
}

fn reply(peer: &Peer, command: &str, payload: Value, result: Value) {
    let wire = peer.take();
    assert_eq!(wire["command"], command);
    assert_eq!(wire["payload"], payload);
    peer.send(json!({"id":wire["id"],"result":result}));
}

#[test]
fn shared_account_grid_product_captures_and_filters_the_actual_authorized_roster() {
    let (_, worker, peer) = pair();
    let mut rt = fixture_read_app(worker, Locale::Fr).headless_runtime(
        (860., 780.),
        Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.step_headless(0.);
    assert!(peer.requests.try_recv().is_err());
    press(&mut rt, "product-refresh");
    reply(&peer, "state", json!({}), fixture());
    await_view(&mut rt, "product-account-2");
    let tree = rt.accessibility_json().to_string();
    for title in [
        "Aurélïne",
        "peaks",
        "serein",
        "Ascendant 2 · 74 RR",
        "Platine II · 17 LP",
        "Authentificateur",
    ] {
        assert!(tree.contains(title), "missing {title}");
    }
    for hidden in [
        A,
        B,
        C,
        "#EUW",
        "#0001",
        "#quiet",
        "wire-canary",
        "product-account-sign-out",
    ] {
        assert!(!tree.contains(hidden));
    }
    for (index, file) in ["product-a.rgba", "product-b.rgba", "product-c.rgba"]
        .into_iter()
        .enumerate()
    {
        capture::capture_in(
            &mut rt,
            &format!("product-account-face-{index}"),
            file,
            "PEAKS_QA_ACCOUNT_GRID_DIR",
        );
    }
    rt.update(|_, tx| {
        tx.focus_when_shown_in("product-reader-root", "product-account-filter", true)
    });
    rt.step_headless(0.017);
    rt.key(KeyEvent::from(Key::Text("SerEin".into())));
    rt.step_headless(0.017);
    assert!(rt.find("product-account-0").is_none());
    assert!(rt.find("product-account-2").is_some());
    assert!(peer.requests.try_recv().is_err());
    press(&mut rt, "product-account-2");
    reply(
        &peer,
        "account_activity",
        json!({"accountId":C}),
        archive_fixture(0),
    );
    await_view(&mut rt, "product-history-empty");
    press(&mut rt, "product-back");
    for _ in 0..36 {
        rt.step_headless(0.017);
        if focussed(&rt.accessibility_json(), "product-account-2") {
            break;
        }
    }
    assert!(
        focussed(&rt.accessibility_json(), "product-account-2"),
        "back tree {}",
        rt.accessibility_json()
    );
    assert!(rt.find("product-account-0").is_none());
    press(&mut rt, "product-account-clear");
    assert!(rt.find("product-account-0").is_some());
    rt.update(|s, _| s.set_private(true));
    rt.step_headless(0.017);
    let tree = rt.accessibility_json().to_string();
    for hidden in ["Aurélïne", "serein", "Ascendant", "product-account-filter"] {
        assert!(!tree.contains(hidden));
    }
    assert!(peer.requests.try_recv().is_err());
}

fn portrait_pixels(rt: &mut Runtime<ReadSurface>, index: usize) -> Vec<u8> {
    rt.capture_subtree_pixels(&format!("product-account-{index}"))
        .unwrap()
        .with_rgba(|w, h, rgba| {
            assert_eq!((w, h), (132, 132));
            rgba.to_vec()
        })
        .unwrap()
}

#[test]
fn shared_account_grid_catalogue_portraits_are_local_current_and_pixel_verified() {
    let (_, worker, peer) = pair();
    let mut rt = fixture_read_app(worker, Locale::Fr).headless_runtime(
        (860., 780.),
        Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.step_headless(0.);
    press(&mut rt, "product-refresh");
    reply(&peer, "state", json!({}), fixture());
    await_view(&mut rt, "product-account-2");
    let previous: Vec<_> = (0..3)
        .map(|index| portrait_pixels(&mut rt, index))
        .collect();

    press(&mut rt, "product-refresh");
    let mut state = fixture();
    let rows = state["accounts"].as_array_mut().unwrap();
    rows[0]["accountIcon"] = json!({
        "game":"VALORANT","characterId":"8E253930-4C05-31DD-1B6C-968525494517",
        "path":"https://canary.invalid/never-requested.png",
    });
    rows[1]["accountIcon"] = json!({"game":"League of Legends","characterId":"Ahri"});
    rows[2]["accountIcon"] = json!({"game":"League of Legends","characterId":"../secret.png"});
    reply(&peer, "state", json!({}), state);
    await_view(&mut rt, "product-account-2");
    let deadline = Instant::now() + WAIT;
    while portrait_pixels(&mut rt, 0) == previous[0] || portrait_pixels(&mut rt, 1) == previous[1] {
        assert!(
            Instant::now() < deadline,
            "allowlisted portrait did not paint"
        );
        thread::sleep(Duration::from_millis(15));
        rt.step_headless(0.025);
    }
    assert_eq!(
        portrait_pixels(&mut rt, 2),
        previous[2],
        "invalid portrait changed the fallback"
    );
    let tree = rt.accessibility_json().to_string();
    for invisible in ["canary.invalid", "secret.png", "8E253930", "Ahri", "puuid"] {
        assert!(
            !tree.contains(invisible),
            "wire data escaped the renderer: {invisible}"
        );
    }
    for (index, file) in ["product-a.rgba", "product-b.rgba", "product-c.rgba"]
        .into_iter()
        .enumerate()
    {
        capture::capture_in(
            &mut rt,
            &format!("product-account-face-{index}"),
            file,
            "PEAKS_QA_ACCOUNT_PORTRAITS_DIR",
        );
    }
    assert!(peer.requests.try_recv().is_err());
    rt.update(|s, _| s.set_private(true));
    for _ in 0..10 {
        rt.step_headless(0.025);
    }
    assert!(rt.find("product-account-face-0").is_none());
    assert!(rt.find("product-account-face-1").is_none());
    assert!(peer.requests.try_recv().is_err());
}

#[test]
fn shared_account_grid_carousel_uses_the_same_verified_local_selection_and_archive() {
    let (_, worker, peer) = pair();
    let mut rt = fixture_read_app(worker, Locale::Fr).headless_runtime(
        (860., 780.),
        Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.step_headless(0.);
    press(&mut rt, "product-refresh");
    reply(&peer, "state", json!({}), fixture());
    await_view(&mut rt, "product-account-2");
    press(&mut rt, "product-account-carousel-mode");
    let bounds = |rt: &Runtime<ReadSurface>, key: &str| {
        keyed(&rt.accessibility_json(), key).unwrap()["bounds"].clone()
    };
    assert_eq!(bounds(&rt, "product-carousel-card-0")[3], 366.0);
    assert_eq!(bounds(&rt, "product-carousel-card-2")[3], 322.0);
    capture::capture_in(
        &mut rt,
        "product-accounts-carousel",
        "product-carousel-first.rgba",
        "PEAKS_QA_ACCOUNT_PORTRAITS_DIR",
    );
    rt.update(|_, tx| tx.focus_when_shown_in("product-reader-root", "product-carousel-next", true));
    rt.step_headless(0.017);
    rt.key(KeyEvent::from(Key::Enter));
    for _ in 0..36 {
        rt.step_headless(0.017);
    }
    assert_eq!(bounds(&rt, "product-carousel-card-1")[3], 366.0);
    assert!(focussed(&rt.accessibility_json(), "product-carousel-next"));
    assert!(peer.requests.try_recv().is_err());
    capture::capture_in(
        &mut rt,
        "product-accounts-carousel",
        "product-carousel-next.rgba",
        "PEAKS_QA_ACCOUNT_PORTRAITS_DIR",
    );
    press(&mut rt, "product-account-1");
    reply(
        &peer,
        "account_activity",
        json!({"accountId":B}),
        archive_fixture(0),
    );
    await_view(&mut rt, "product-history-empty");
    press(&mut rt, "product-back");
    for _ in 0..36 {
        rt.step_headless(0.017);
    }
    assert_eq!(bounds(&rt, "product-carousel-card-1")[3], 366.0);
    assert!(focussed(&rt.accessibility_json(), "product-account-1"));
    rt.update(|_, tx| {
        tx.focus_when_shown_in("product-reader-root", "product-account-filter", true)
    });
    rt.step_headless(0.017);
    rt.key(KeyEvent::from(Key::Text("serein".into())));
    for _ in 0..36 {
        rt.step_headless(0.017);
    }
    assert!(rt.find("product-carousel-card-0").is_none());
    assert!(rt.find("product-carousel-next").is_none());
    assert_eq!(bounds(&rt, "product-carousel-card-2")[3], 366.0);
    rt.update(|s, _| s.set_private(true));
    rt.step_headless(0.017);
    assert!(rt.find("product-accounts-carousel").is_none());
    assert!(peer.requests.try_recv().is_err());
}

// Synthetic but uses the same Product dispatcher, reader, receipt projection,
// local asset decode and real renderer that the native installed host uses.
#[test]
fn product_rank_art_is_painted_once_per_key_and_cleared_on_privacy() {
    let (_, worker, peer) = pair();
    let mut rt = fixture_read_app(worker, Locale::Fr).headless_runtime(
        (1080., 680.),
        Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.step_headless(0.);
    press(&mut rt, "product-refresh");
    let mut state = fixture();
    // Same exact portrait reference data as Electron #04/#05.
    let rows = state["accounts"].as_array_mut().unwrap();
    rows[0]["accountIcon"] =
        json!({"game":"VALORANT","characterId":"8e253930-4c05-31dd-1b6c-968525494517"});
    rows[1]["accountIcon"] = json!({"game":"League of Legends","characterId":"Ahri"});
    reply(&peer, "state", json!({}), state);
    await_view(&mut rt, "product-account-2");
    let deadline = Instant::now() + WAIT;
    // 2 portraits, 7 ranks, 3 marks and the original active smoke = 13 decodes.
    while rt.state.account_art_counts() != (13, 0, 13) {
        assert!(
            Instant::now() < deadline,
            "local artwork not settled: {:?}",
            rt.state.account_art_counts()
        );
        thread::sleep(Duration::from_millis(10));
        rt.step_headless(0.025);
    }
    let pixels = |rt: &mut Runtime<ReadSurface>, key| {
        rt.capture_subtree_pixels(key)
            .unwrap()
            .with_rgba(|_, _, rgba| rgba.to_vec())
            .unwrap()
    };
    let emblem = pixels(&mut rt, "product-rank-emblem-0-0");
    let marker = pixels(&mut rt, "product-game-mark-0-0");
    let colored = |b: &[u8]| {
        b.chunks_exact(4).any(|p| {
            let min = p[..3].iter().min().unwrap();
            let max = p[..3].iter().max().unwrap();
            p[3] > 64 && *max > 96 && *max - *min > 24
        })
    };
    assert!(colored(&emblem), "rank artwork stayed text-only or blank");
    assert!(colored(&marker), "game artwork stayed text-only or blank");
    capture::capture_in(
        &mut rt,
        "product-accounts",
        "parity-grid.rgba",
        "PEAKS_QA_ACCOUNT_ART_PARITY_DIR",
    );
    capture::capture_in(
        &mut rt,
        "product-reader-root",
        "parity-grid-window.rgba",
        "PEAKS_QA_ACCOUNT_ART_PARITY_DIR",
    );
    press(&mut rt, "product-account-carousel-mode");
    let deadline = Instant::now() + WAIT;
    // Rune also decodes the landscape Ahri splash alongside the square avatar.
    let count=if cfg!(feature="dev-vault") {13} else {12};
    while rt.state.account_art_counts() != (count, 0, count) {
        assert!(
            Instant::now() < deadline,
            "carousel artwork did not settle: {:?}",
            rt.state.account_art_counts()
        );
        thread::sleep(Duration::from_millis(10));
        rt.step_headless(0.025);
    }
    capture::capture_in(
        &mut rt,
        "product-accounts",
        "parity-carousel.rgba",
        "PEAKS_QA_ACCOUNT_ART_PARITY_DIR",
    );
    press(&mut rt, "product-account-grid-mode");
    rt.update(|_, tx| {
        tx.focus_when_shown_in("product-reader-root", "product-account-filter", true)
    });
    rt.step_headless(0.017);
    rt.key(KeyEvent::from(Key::Text("serein".into())));
    for _ in 0..15 {
        rt.step_headless(0.025);
    }
    // Filter retains only the two exact local rank images and marks of the remaining card.
    assert_eq!(rt.state.account_art_counts(), (4, 0, 4));
    assert!(rt.find("product-account-0").is_none());
    assert!(rt.find("product-rank-emblem-2-0").is_some());
    rt.update(|s, _| s.set_private(true));
    rt.step_headless(0.025);
    assert_eq!(rt.state.account_art_counts(), (0, 0, 0));
    assert!(rt.find("product-rank-emblem-2-0").is_none());
    assert!(peer.requests.try_recv().is_err());
}

#[test]
fn product_carousel_desktop_capture_keeps_full_native_account_panel() {
    let (_, worker, peer) = pair();
    let mut rt = fixture_read_app(worker, Locale::Fr).headless_runtime(
        (1280., 720.),
        Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.step_headless(0.);
    press(&mut rt, "product-refresh");
    let mut snapshot = fixture();
    let rows = snapshot["accounts"].as_array_mut().unwrap();
    rows[0]["accountIcon"] =
        json!({"game":"VALORANT","characterId":"8e253930-4c05-31dd-1b6c-968525494517"});
    rows[1]["accountIcon"] = json!({"game":"League of Legends","characterId":"Ahri"});
    reply(&peer, "state", json!({}), snapshot);
    await_view(&mut rt, "product-account-2");
    press(&mut rt, "product-account-carousel-mode");
    let deadline = Instant::now() + WAIT;
    // Rune also decodes the landscape Ahri splash alongside the square avatar.
    let count=if cfg!(feature="dev-vault") {13} else {12};
    while rt.state.account_art_counts() != (count, 0, count) {
        assert!(
            Instant::now() < deadline,
            "carousel artwork did not settle: {:?}",
            rt.state.account_art_counts()
        );
        thread::sleep(Duration::from_millis(10));
        rt.step_headless(0.025);
    }
    capture::capture_in(
        &mut rt,
        "product-reader-root",
        "parity-carousel-desktop.rgba",
        "PEAKS_QA_ACCOUNT_ART_PARITY_DIR",
    );
    assert!(rt.find("product-carousel-next").is_some());
    assert!(peer.requests.try_recv().is_err());
}

#[test]
fn product_empty_accounts_shares_reference_composition_without_fake_enrollment() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::Fr);
    press(&mut rt, "product-refresh");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "state");
        state(false, vec![], None, false)
    });
    let tree = rt.accessibility_json();
    let page = keyed(&tree, "product-accounts").unwrap();
    let heading = keyed(&tree, "product-accounts-empty").unwrap();
    assert_eq!(page["bounds"], json!([248., 76., 820., 592.]));
    assert_eq!(heading["role"], "heading");
    assert!(tree.to_string().contains("Aucun compte pour l'instant"));
    assert!(rt.find("product-empty-account-icon").is_some());
    assert!(rt.find("product-accounts-add-unavailable").is_some());
    for key in [
        "product-account-0",
        "accounts-add",
        "accounts-add-first",
        "product-account-filter",
    ] {
        assert!(rt.find(key).is_none());
    }
    assert!(rt.state.take_job().is_none());
    assert!(peer.requests.try_recv().is_err());
    capture::capture_in(
        &mut rt,
        "product-reader-root",
        "product-accounts-empty.rgba",
        "PEAKS_QA_EMPTY_ACCOUNT_DIR",
    );
}

#[test]
fn real_owned_profile_header_reuses_selected_snapshot_and_receipt_counts() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::Fr);
    press(&mut rt, "product-refresh");
    let mut data = fixture();
    let rows = data["accounts"].as_array_mut().unwrap();
    rows[0]["accountIcon"] = json!({"game":"VALORANT","characterId":"8e253930-4c05-31dd-1b6c-968525494517","url":"https://invalid.example/canary"});
    rows[0]["canConnectQr"] = json!(true);
    rows[1]["accountIcon"] = json!({"game":"League of Legends","characterId":"Ahri"});
    receive(&mut rt,&worker,&peer, |_|data);
    press(&mut rt,"product-account-0");
    let tree=rt.accessibility_json();
    let title=keyed(&tree,"product-owned-profile-title").unwrap();
    assert!(title.to_string().contains("Aur\u{e9}l\u{ef}ne"));
    let rank=keyed(&tree,"product-owned-profile-rank-0").unwrap().to_string();
    assert!(rank.contains("Diamant IV") && rank.contains("62 LP"));
    assert!(rt.find("product-owned-profile-activity").is_none());
    assert!(rt.find("product-loading").is_some());
    let summary_reply=|wire:Value| {
        assert_eq!(wire["command"],"account_activity");
        assert_eq!(wire["payload"],json!({"accountId":A}));
        json!({"matches":[],"ranks":[{}],"identities":[{}],"connectionDays":["2026-12-17","2026-12-18"]})
    };
    receive(&mut rt,&worker,&peer,summary_reply);
    let tree=rt.accessibility_json();
    let note=keyed(&tree,"product-owned-profile-activity").unwrap().to_string();
    for value in ["Parties enregistr\u{e9}es: 0","Jours de connexion: 2","Identit\u{e9}s observ\u{e9}es: 1","Relev\u{e9}s de rang: 1"] {assert!(note.contains(value),"missing {value}: {note}");}
    let header=keyed(&tree,"product-owned-profile").unwrap().to_string();
    for value in ["#EUW","puuid", "wire-canary", "canary", "#0001", "peaks#", A,B,C] {assert!(!header.contains(value),"unexpected {value}");}
    assert!(header.contains("Authentificateur configur\u{e9}") && header.contains("Session r\u{e9}utilisable"));
    for key in ["product-account-edit", "product-account-sign-out", "product-account-start", "open-valorant-profile"] {
        assert!(rt.find(key).is_none());
    }
    let deadline=Instant::now()+WAIT;
    // One authorized portrait, 3 marks and 3 rank emblems. All other
    // account artwork is removed as soon as the History scope mounts.
    while rt.state.account_art_counts()!=(7,0,7) {
        assert!(Instant::now()<deadline,"profile art count {:?}",rt.state.account_art_counts());
        thread::sleep(Duration::from_millis(10));rt.step_headless(0.025);
    }
    capture::capture_in(&mut rt,"product-reader-root","owned-profile-first.rgba","PEAKS_QA_OWNED_PROFILE_DIR");
    press(&mut rt,"product-back");
    assert!(rt.find("product-owned-profile").is_none());
    press(&mut rt,"product-account-1");
    let tree=rt.accessibility_json();
    let header=keyed(&tree,"product-owned-profile").unwrap().to_string();
    assert!(header.contains("peaks") && !header.contains("Aur\u{e9}l\u{ef}ne") && !header.contains("62 LP"));
    assert!(rt.find("product-owned-profile-activity").is_none());
    let late=response(&mut rt,&worker,&peer,|wire|{assert_eq!(wire["payload"],json!({"accountId":B}));archive_fixture(0)});
    rt.update(|s,_|s.set_private(true));finish(&mut rt,late,false);
    assert!(rt.find("product-owned-profile").is_none());
    assert_eq!(rt.state.account_art_counts(),(0,0,0));
    assert!(peer.requests.try_recv().is_err());
}

#[test]
fn real_owned_profile_legacy_fallback_does_not_invent_identity_status_or_rank() {
    let (gate,worker,peer)=pair();let mut rt=new_runtime(gate,Locale::En);
    press(&mut rt,"product-refresh");
    receive(&mut rt,&worker,&peer,|_|state(false,vec![json!({"id":A,"riotId":"Legacy#HIDDEN","nickname":"LegacyCanary","hasTotp":true,"canConnectQr":true})],Some(A),false));
    press(&mut rt,"product-account-0");
    let tree=rt.accessibility_json(); let view=keyed(&tree,"product-owned-profile").unwrap().to_string();
    assert!(view.contains("Account 1") && view.contains("No rank data available"));
    for label in ["LegacyCanary","HIDDEN","Authenticator configured","Active account","Reusable session"] {assert!(!view.contains(label));}
    receive(&mut rt,&worker,&peer,|_|archive_fixture(0));
    press(&mut rt,"product-back");assert!(rt.find("product-owned-profile").is_none());
    assert!(peer.requests.try_recv().is_err());
}

#[test]
fn actual_appearance_modal_is_read_only_scoped_and_closes_without_any_write() {
    let (gate,worker,peer)=pair();let mut rt=new_runtime(gate,Locale::Fr);
    press(&mut rt,"product-refresh");
    receive(&mut rt,&worker,&peer,|_|state(false,vec![json!({"id":A,"owned":true,
        "riotId":"Appearance#HIDDEN","nickname":"Mon style","favoriteGame":"VALORANT",
        "accountIcon":{"game":"VALORANT","characterId":"8e253930-4c05-31dd-1b6c-968525494517"},"puuid":"appearance-canary"}),
        json!({"id":B,"owned":true,"riotId":"Other#HIDDEN","favoriteGame":"ask","accountIcon":{"game":"League of Legends","characterId":"@equipped"}})],Some(A),false));
    press(&mut rt,"product-account-0");
    // Pending read cannot open modal using a stale action.
    let _=rt.accessibility_action("product-account-appearance-open",rune::rune_a11y::Action::Click,None);rt.step_headless(0.017);
    assert!(rt.find("product-account-appearance").is_none());
    receive(&mut rt,&worker,&peer,|wire|{assert_eq!(wire["payload"],json!({"accountId":A}));archive_fixture(0)});
    rt.update(|_,tx|tx.focus_when_shown_in("product-reader-root","product-account-appearance-open",true));rt.step_headless(0.017);
    rt.key(KeyEvent::from(Key::Enter));rt.step_headless(0.017);
    let tree=rt.accessibility_json();let modal=keyed(&tree,"product-account-appearance").unwrap();
    assert_eq!(modal["role"],"dialog");assert!(modal["states"].as_array().unwrap().iter().any(|v|v=="modal"));
    let text=modal.to_string();for value in ["Mon style","Omen","VALORANT","Lecture seule","Enregistrement indisponible"]{assert!(text.contains(value),"missing {value}");}
    for value in [A,B,"#HIDDEN","appearance-canary","8e253930","@equipped","Other","product-account-0","product-command-trigger","Supprimer le compte"] {assert!(!tree.to_string().contains(value),"leaked {value}");}
    let save=keyed(modal,"product-appearance-save-unavailable").unwrap();assert!(save["states"].as_array().unwrap().iter().any(|v|v=="disabled"));
    assert!(save["actions"].as_array().is_none_or(|actions|!actions.iter().any(|v|v=="click")));
    assert!(focussed(&tree,"product-account-appearance-close"));
    assert!(rt.state.take_job().is_none() && peer.requests.try_recv().is_err());
    capture::capture_in(&mut rt,"product-reader-root","product-appearance-modal.rgba","PEAKS_QA_ACCOUNT_APPEARANCE_DIR");
    rt.key(KeyEvent::from(Key::Escape));rt.step_headless(0.017);
    assert!(rt.find("product-account-appearance").is_none());assert!(focussed(&rt.accessibility_json(),"product-account-appearance-open"));
    press(&mut rt,"product-back");press(&mut rt,"product-account-1");
    receive(&mut rt,&worker,&peer,|wire|{assert_eq!(wire["payload"],json!({"accountId":B}));archive_fixture(0)});
    press(&mut rt,"product-account-appearance-open");
    let text=keyed(&rt.accessibility_json(),"product-account-appearance").unwrap().to_string();
    for value in ["Other","Ic\u{f4}ne \u{e9}quip\u{e9}e","League of Legends","Demander \u{e0} chaque fois","Aucun surnom"]{assert!(text.contains(value),"missing {value}");}
    assert!(!text.contains("Mon style") && !text.contains("@equipped"));
    rt.update(|s,_|s.set_private(true));rt.step_headless(0.017);
    assert!(rt.find("product-account-appearance").is_none() && rt.find("product-owned-profile").is_none());
    assert!(rt.state.take_job().is_none() && peer.requests.try_recv().is_err());
}

#[cfg(feature="dev-vault")]
#[test]
fn dev_workspace_visuals_and_navigation_during_login() {
    let (gate,worker,peer)=pair_with_host(ProductGate::fixture_unlock(Duration::from_secs(8)));
    let mut rt=new_runtime(ProductGate::default(),Locale::Fr);
    rt.state=ReadSurface::new(Reader::dev_read_only(gate),Locale::Fr);
    rt.step_headless(0.);
    let capture=|rt:&mut Runtime<ReadSurface>,name|{
        capture::capture_in(rt,"product-reader-root",name,"PEAKS_QA_DEV_SCREEN_DIR");
    };
    start(&mut rt,&worker,&peer,true);
    capture(&mut rt,"lock.rgba");
    press(&mut rt,"dev-language");
    press(&mut rt,"product-language-fr");
    assert!(rt.find("product-locked-check").is_none());
    #[cfg(feature = "daily")]
    {
        rt.state.poll_dev();
        receive(&mut rt,&worker,&peer,|req|{
            assert_eq!(req["command"],"locked_riot_status");
            json!({"sessionState":"active","runningGames":[],"account":{"riotId":"not-displayed"}})
        });
        assert!(rt.find("product-locked-status").is_some());
        assert!(!rt.accessibility_json().to_string().contains("not-displayed"));
    }
    for digit in "1234".chars(){rt.key(KeyEvent::from(Key::Text(digit.to_string())));rt.step_headless(0.017);}
    let mut model=fixture();
    model["accounts"][0]["accountIcon"]=json!({"game":"VALORANT","characterId":"8e253930-4c05-31dd-1b6c-968525494517"});
    model["accounts"][1]["accountIcon"]=json!({"game":"League of Legends","characterId":"Ahri"});
    model["settings"]["favoriteGame"]=json!("VALORANT");
    model["accounts"][0]["region"]=json!("EUW");
    model["accounts"][0]["level"]=json!(253);
    model["accounts"][1]["localOnly"]=json!(true);
    model["accounts"][1]["canConnectQr"]=json!(false);
    model["accounts"][1]["ranks"]=json!([{"game":"VALORANT","tier":"diamond","division":"III","rating":41}]);
    model["accounts"][2]["ranks"]=json!([{"game":"Teamfight Tactics","tier":"gold","division":"II","rating":88}]);
    receive(&mut rt,&worker,&peer,|req|{
        assert_eq!(req["command"],"pin");model.clone()
    });
    press(&mut rt, "product-account-cards-mode");
    for _ in 0..15 {thread::sleep(Duration::from_millis(8));rt.step_headless(0.025);}
    assert!(rt.find("product-local-marker-1").is_some());
    assert!(rt.find("product-local-marker-0").is_none());
    for (i,slot) in [(1,1),(2,2)] {
        assert!(rt.find(&format!("product-rank-emblem-{i}-{slot}")).is_some());
        let current=rt.find(&format!("product-rank-0-{slot}")).unwrap();
        let previous=rt.find(&format!("product-rank-0-{}",slot-1)).unwrap();
        assert_eq!(current.1,previous.1);
        assert!(current.0>previous.0);
        let mark=rt.find(&format!("product-game-mark-0-{slot}")).unwrap();
        let rank=rt.find(&format!("product-rank-emblem-0-{slot}")).unwrap();
        assert!((mark.0-rank.0).abs()<=1. && mark.1<rank.1);
    }
    capture(&mut rt,"grid.rgba");
    let initial=rt.find("product-account-1").unwrap();
    rt.pointer_move(initial.0,initial.1);
    for _ in 0..28 {rt.step_headless(0.025);}
    assert_eq!(rt.find("product-account-1"),Some(initial),"portrait must not move away from a click");
    assert!(rt.accessibility_json().to_string().contains("peaks#0001"));
    capture(&mut rt,"hover.rgba");
    rt.pointer_move(5.,5.);
    for _ in 0..28 {rt.step_headless(0.025);}
    assert!(!rt.accessibility_json().to_string().contains("peaks#0001"));
    press(&mut rt,"dev-manage-0");capture(&mut rt,"edit.rgba");
    press(&mut rt,"dev-avatar");capture(&mut rt,"pick.rgba");
    press(&mut rt,"dev-picker-close");press(&mut rt,"dev-back");
    press(&mut rt,"dev-account-menu");capture(&mut rt,"menu.rgba");
    press(&mut rt,"dev-play");capture(&mut rt,"chooser.rgba");
    press(&mut rt,"accounts-back");
    press(&mut rt,"product-account-carousel-mode");
    for _ in 0..10 {thread::sleep(Duration::from_millis(10));rt.step_headless(0.025);}
    assert!(rt.find("product-local-marker-1").is_some());
    capture(&mut rt,"carousel.rgba");
    let start_x=rt.find("product-account-1").unwrap().0;
    press(&mut rt,"product-carousel-next");
    for _ in 0..7 {rt.step_headless(0.025);}
    let mid_x=rt.find("product-account-1").unwrap().0;
    for _ in 0..22 {rt.step_headless(0.025);}
    let end_x=rt.find("product-account-1").unwrap().0;
    assert!(end_x<mid_x && mid_x<start_x,"carousel {start_x} {mid_x} {end_x}");
    press(&mut rt,"product-carousel-prev");
    press(&mut rt,"product-account-cards-mode");
    press(&mut rt,"dev-connect-1");
    model["devStatus"]=json!("switch");
    receive(&mut rt,&worker,&peer,|req|{assert_eq!(req["command"],"connect_riot_client");model.clone()});
    assert!(rt.find("dev-cancel").is_some());
    assert!(rt.find("dev-progress-1").is_some());
    press(&mut rt,"product-settings");
    assert!(rt.find("product-settings-content").is_some());
    press(&mut rt,"product-back");
    press(&mut rt,"product-account-0");
    receive(&mut rt,&worker,&peer,|req|{
        assert_eq!(req["command"],"account_activity");
        json!({"matches":[],"connectionDays":[],"identities":[],"ranks":[]})
    });
    assert!(rt.find("product-owned-profile").is_some());
    press(&mut rt,"product-back");
    press(&mut rt,"dev-cancel");
    receive(&mut rt,&worker,&peer,|req|{assert_eq!(req["command"],"cancel_connection");model["devStatus"]=json!("cancelled");model});
    press(&mut rt,"product-account-0");
    let matches:Vec<_>=[19,-12,21,17,-14].iter().enumerate().map(|(i,d)|json!({
        "id":format!("hist-{i}"),"game":"VALORANT","map":(["Bind","Ascent","Haven","Lotus","Split"][i]),
        "mode":"Competitive","score":if *d>0 {"13-8"}else{"6-13"},
        "result":if *d>0 {"Win"}else{"Defeat"},"delta":format!("{d:+} RR"),
        "durationSeconds":2180+i*50,"playedAtTimestamp":1780000000000u64-i as u64*2600000,
        "teams":[{"players":[{"self":true,"agent":"Omen","stats":{"kills":18+i,"deaths":10,"assists":5,"performanceScore":326,"combatScore":4140,"roundsPlayed":20,"headshots":7,"bodyshots":20,"legshots":1}}]}]
    })).collect();
    let index:Vec<_>=matches.iter().map(|m|{
        let mut item=m.clone();
        item["result"]=json!(if m["result"]=="Win"{"win"}else{"loss"});
        item["delta"]=json!(m["delta"].as_str().unwrap().trim_end_matches(" RR").trim_start_matches('+'));
        item
    }).collect();
    receive(&mut rt,&worker,&peer,|_|json!({"matches":index,"ranks":[],"identities":[],"connectionDays":[],"matchBatchSize":40}));
    receive(&mut rt,&worker,&peer,|req|{assert_eq!(req["command"],"account_match");json!(matches)});
    for _ in 0..15 {thread::sleep(Duration::from_millis(8));rt.step_headless(0.025);}
    capture(&mut rt,"details.rgba");
    press(&mut rt,"product-history-filter-valorant");
    receive(&mut rt,&worker,&peer,|req|{assert_eq!(req["command"],"account_match");json!(matches)});
    let tree=rt.accessibility_json();
    let mut stats=keyed(&tree,"dev-game-stats").unwrap().to_string();
    if cfg!(feature="daily"){stats.push_str(&keyed(&tree,"daily-recent-stats").unwrap().to_string());}
    assert!(stats.contains("+31 RR") && stats.contains("60 %") && stats.contains("20.0 / 10.0 / 5.0"),"{stats}");
    assert!(stats.contains(if cfg!(feature="daily"){"326"}else{"207"}) && stats.contains("25.0 %"));
    capture(&mut rt,"profile.rgba");
    press(&mut rt,"product-account-appearance-open");
    assert!(rt.find("dev-avatar").is_some());
    press(&mut rt,"dev-back");
    for (game,key,file,metric) in [
        ("Teamfight Tactics","product-history-filter-tft","tft.rgba","Place moyenne"),
        ("League of Legends","product-history-filter-league","league.rgba","Éliminations"),
    ] {
        press(&mut rt,"product-account-0");
        let matches:Vec<_>=(0..4).map(|i|json!({
            "id":format!("hist-{i}"),"game":game,
            "map":if game=="Teamfight Tactics" {"Convergence"}else{"Faille de l'invocateur"},
            "mode":"Classée","result":if game=="Teamfight Tactics" {"Top 4"}else{"Win"},
            "durationSeconds":1880+i*50,"playedAtTimestamp":1780000000000u64-i as u64*2600000,
            "teams":[{"players":[{"self":true,"agent":"Ahri","stats":{"kills":7+i,"deaths":2,"assists":5,"placement":1+i,"damage":97,"vision":22}}]}]
        })).collect();
        receive(&mut rt,&worker,&peer,|_|json!({"matches":matches,"ranks":[],"identities":[],"connectionDays":[],"matchBatchSize":40}));
        receive(&mut rt,&worker,&peer,|_|json!(matches));
        press(&mut rt,key);
        receive(&mut rt,&worker,&peer,|_|json!(matches));
        for _ in 0..10 {thread::sleep(Duration::from_millis(8));rt.step_headless(0.025);}
        let tree=rt.accessibility_json();
        let stats=keyed(&tree,if cfg!(feature="daily"){"daily-recent-stats"}else{"dev-game-stats"}).unwrap().to_string();
        let metric=if cfg!(feature="daily") && game=="League of Legends" {"Dégâts"}else{metric};
        assert!(stats.contains(metric) && !stats.contains("Variation cumulée"));
        capture(&mut rt,file);
        press(&mut rt,"product-back");
    }
}
