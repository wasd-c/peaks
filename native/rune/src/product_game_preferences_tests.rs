//! Games settings are a receipt-scoped read-only snapshot, not an edit or launch.
use super::*;

fn frame(mode: Value, favorite: Value, old: bool) -> Value {
    let mut reply = state(false, vec![owned(A)], Some(A), false);
    reply["settings"] = json!({
        "streamerMode":false,"reduceMotion":false,"gameLaunchMode":mode,
        "autoLaunchFavoriteGame":old,"favoriteGame":favorite,"apiKey":"private-game-pref-marker"
    });
    reply
}

#[test]
fn settings_game_preferences_only_appear_in_current_unlocked_settings() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::Fr);
    press(&mut rt, "product-refresh");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "state");
        frame(json!("ask"), json!("Teamfight Tactics"), false)
    });
    assert!(rt.find("product-game-launch-mode").is_none());
    press(&mut rt, "product-settings");
    press(&mut rt, "product-settings-games");
    let tree = rt.accessibility_json();
    assert_eq!(
        keyed(&tree, "product-game-launch-mode").unwrap()["name"],
        "Demander \u{E0} chaque fois"
    );
    assert_eq!(
        keyed(&tree, "product-game-favorite").unwrap()["name"],
        "Teamfight Tactics"
    );
    let panel = keyed(&tree, "product-games-preferences")
        .unwrap()
        .to_string();
    assert!(panel.contains("Lecture seule"));
    assert!(!panel.contains("\"role\":\"button\""));
    assert!(!panel.contains("private-game-pref-marker"));
    assert!(peer.requests.try_recv().is_err());

    // The reduce-motion write ACK may disagree about sibling preferences.
    // Those fields are neither new authority nor a reason to reset this view.
    press(&mut rt, "product-settings-appearance");
    press(&mut rt, "product-reduce-motion");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "settings");
        assert_eq!(wire["payload"], json!({"reduceMotion":true}));
        let mut reply = frame(json!("favorite"), json!("VALORANT"), true);
        reply["settings"]["reduceMotion"] = json!(true);
        reply
    });
    press(&mut rt, "product-settings-games");
    let tree = rt.accessibility_json();
    assert_eq!(
        keyed(&tree, "product-game-launch-mode").unwrap()["name"],
        "Demander \u{E0} chaque fois"
    );
    assert_eq!(
        keyed(&tree, "product-game-favorite").unwrap()["name"],
        "Teamfight Tactics"
    );
    assert!(peer.requests.try_recv().is_err());

    // Only a new accepted state from an explicit refresh updates these rows.
    press(&mut rt, "product-back");
    press(&mut rt, "product-refresh");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "state");
        frame(Value::Null, json!("League of Legends"), true)
    });
    press(&mut rt, "product-settings");
    press(&mut rt, "product-settings-games");
    let tree = rt.accessibility_json();
    assert_eq!(
        keyed(&tree, "product-game-launch-mode").unwrap()["name"],
        "Jeu favori"
    );
    assert_eq!(
        keyed(&tree, "product-game-favorite").unwrap()["name"],
        "League of Legends"
    );
    rt.update(|s, _| s.set_private(true));
    rt.step_headless(0.017);
    let tree = rt.accessibility_json();
    assert!(keyed(&tree, "product-games-preferences").is_none());
    assert!(!tree.to_string().contains("League of Legends"));
    assert!(peer.requests.try_recv().is_err());
}

#[test]
fn settings_game_preferences_missing_or_invalid_not_reported() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::En);
    press(&mut rt, "product-refresh");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "state");
        frame(
            json!("private-game-pref-marker"),
            json!("bad-game-pref-marker"),
            true,
        )
    });
    press(&mut rt, "product-settings");
    press(&mut rt, "product-settings-games");
    let tree = rt.accessibility_json();
    for key in ["product-game-launch-mode", "product-game-favorite"] {
        assert_eq!(keyed(&tree, key).unwrap()["name"], "Not reported");
    }
    assert!(!tree.to_string().contains("game-pref-marker"));
    press(&mut rt, "product-lock-vault");
    assert!(rt.find("product-games-preferences").is_none());
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "lock");
        confirmed_lock()
    });
    assert!(rt.find("product-games-preferences").is_none());
    assert!(peer.requests.try_recv().is_err());
}
