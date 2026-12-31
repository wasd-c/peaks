//! The actual Reader surface, using the existing fixture peer.
//! Language must be a presentation-only preference, not a settings command.
use super::*;
use rune::{Key, KeyEvent};

const EN: &str = "product-language-en";
const FR: &str = "product-language-fr";
const KO: &str = "product-language-ko";
const LANG: &str = "product-language-selector";

fn name(rt: &Runtime<ReadSurface>, key: &str) -> String {
    keyed(&rt.accessibility_json(), key).expect(key)["name"]
        .as_str()
        .expect("named node")
        .to_owned()
}

fn selection(rt: &Runtime<ReadSurface>, selected: &str) {
    let tree = rt.accessibility_json();
    assert_eq!(
        keyed(&tree, LANG).expect("language group")["role"],
        "radio-group"
    );
    for key in [EN, FR, KO] {
        let node = keyed(&tree, key).expect(key);
        assert_eq!(node["role"], "radio-button");
        let states = node["states"].as_array().expect("radio states");
        assert_eq!(
            states.iter().any(|s| s == "checked"),
            key == selected,
            "{key}"
        );
    }
}

fn no_wire(rt: &mut Runtime<ReadSurface>, peer: &Peer) {
    assert!(rt.state.take_job().is_none());
    assert!(peer.requests.try_recv().is_err());
}

fn key(rt: &mut Runtime<ReadSurface>, key: Key) {
    rt.key(KeyEvent::from(key));
    rt.step_headless(0.017);
}

#[test]
fn language_changes_before_connect_and_while_locked_without_issuing_jobs() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::En);
    selection(&rt, EN);
    assert_eq!(name(&rt, "product-refresh"), "Connect to service");
    press(&mut rt, FR);
    selection(&rt, FR);
    assert_eq!(name(&rt, "product-refresh"), "Connecter le service");
    assert!(focussed(&rt.accessibility_json(), FR));
    no_wire(&mut rt, &peer);

    press(&mut rt, "product-refresh");
    assert!(rt.find(LANG).is_none());
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "state");
        state(true, vec![], None, false)
    });
    selection(&rt, FR);
    assert_eq!(name(&rt, "product-locked"), "Coffre verrouill\u{E9}");
    assert!(rt.find("product-account-0").is_none());

    press(&mut rt, KO);
    selection(&rt, KO);
    assert!(focussed(&rt.accessibility_json(), KO));
    assert_ne!(name(&rt, "product-locked"), "Coffre verrouill\u{E9}");
    key(&mut rt, Key::Right);
    selection(&rt, EN);
    assert!(focussed(&rt.accessibility_json(), EN));
    assert_eq!(name(&rt, "product-locked"), "Vault locked");
    assert!(rt.find("product-account-0").is_none());
    no_wire(&mut rt, &peer);
}

#[test]
fn language_setting_updates_shared_routes_not_the_bridge_and_stays_session_local() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::En);
    start(&mut rt, &worker, &peer, false);
    assert!(rt.find(LANG).is_none());
    press(&mut rt, "product-settings");
    press(&mut rt, "product-settings-appearance");
    selection(&rt, EN);
    press(&mut rt, FR);
    assert_eq!(name(&rt, "product-settings-heading"), "Param\u{E8}tres");
    assert_eq!(name(&rt, "product-back"), "Retour");
    assert!(
        rt.accessibility_json()
            .to_string()
            .contains("fermeture de Peaks")
    );
    selection(&rt, FR);
    no_wire(&mut rt, &peer);

    press(&mut rt, "product-back");
    assert_eq!(name(&rt, "product-accounts"), "Comptes");
    assert_eq!(name(&rt, "product-settings"), "Param\u{E8}tres");
    assert!(rt.find(LANG).is_none());
    press(&mut rt, "product-settings");
    press(&mut rt, "product-settings-appearance");
    selection(&rt, FR);
    no_wire(&mut rt, &peer);

    // The local UI setting must not surface a privileged route or data
    // after the existing privacy boundary is crossed.
    rt.update(|s, _| s.set_private(true));
    rt.step_headless(0.017);
    assert!(rt.find("product-private").is_some());
    assert!(rt.find("product-settings-content").is_none());
    assert!(rt.find(LANG).is_none());
    no_wire(&mut rt, &peer);

    // A fresh Reader starts with the host's default, not an implicit
    // filesystem or legacy Electron localStorage write.
    let (_gate, _worker, _peer) = pair();
    let fresh = new_runtime(_gate, Locale::En);
    selection(&fresh, EN);
}

#[test]
fn language_control_does_not_dispatch_or_cancel_an_existing_settings_write() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::En);
    press(&mut rt, "product-refresh");
    receive(&mut rt, &worker, &peer, |_| {
        state_motion(Some(json!(false)))
    });
    press(&mut rt, "product-settings");
    press(&mut rt, "product-settings-appearance");
    press(&mut rt, "product-reduce-motion");
    let tree = rt.accessibility_json();
    assert!(
        keyed(&tree, FR).unwrap()["states"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == "disabled")
    );
    let _ = rt.accessibility_action(FR, rune::rune_a11y::Action::Click, None);
    rt.step_headless(0.017);
    selection(&rt, EN);
    assert_eq!(name(&rt, "product-settings-heading"), "Settings");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "settings");
        assert_eq!(wire["payload"], json!({"reduceMotion":true}));
        state_motion(Some(json!(true)))
    });
    press(&mut rt, FR);
    selection(&rt, FR);
    assert!(rt.reduced_motion());
    no_wire(&mut rt, &peer);
}


#[path = "../qa/button_contrast.rs"]
mod button_contrast;

#[test]
fn active_language_has_real_raster_contrast_in_settings_and_pending_write() {
    let (gate,worker,peer)=pair();
    let mut rt=new_runtime(gate,Locale::En);
    rt.set_system_reduced_motion(true);
    rt.set_viewport((1072.,671.),1.);
    rt.step_headless(0.017);
    press(&mut rt,"product-refresh");
    receive(&mut rt,&worker,&peer,|_|state_motion(Some(json!(false))));
    press(&mut rt,"product-settings");
    press(&mut rt,"product-settings-appearance");
    for (selected,keyname) in [EN,FR,KO].into_iter().enumerate() {
        rt.update(|_,tx|tx.focus(keyname,true));rt.step_headless(0.017);
        key(&mut rt,Key::Enter);
        selection(&rt,keyname);
        for (i,k) in [EN,FR,KO].into_iter().enumerate() {
            rt.pointer_move(1.,1.);rt.step_headless(0.1);
            button_contrast::assert_button(&mut rt,k,i==selected);
            let (x,y)=rt.find(k).expect(k);rt.pointer_move(x,y);rt.step_headless(0.1);
            button_contrast::assert_button(&mut rt,k,i==selected);
        }
        let (x,y)=rt.find(keyname).expect(keyname);rt.pointer_move(x,y);rt.pointer_down(x,y);rt.step_headless(0.1);
        button_contrast::assert_button(&mut rt,keyname,true);
        rt.pointer_up(x,y);rt.step_headless(0.017);
    }
    press(&mut rt,"product-reduce-motion");
    for (i,k) in [EN,FR,KO].into_iter().enumerate() {
        let tree=rt.accessibility_json();
        assert!(keyed(&tree,k).unwrap()["states"].as_array().unwrap().iter().any(|v|v=="disabled"));
        let (x,y)=rt.find(k).unwrap();rt.pointer_move(x,y);rt.step_headless(0.1);
        button_contrast::assert_button(&mut rt,k,i==2);
    }
    receive(&mut rt,&worker,&peer,|_|state_motion(Some(json!(true))));
    selection(&rt,KO);
    no_wire(&mut rt,&peer);
}
