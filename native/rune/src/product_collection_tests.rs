//! Synthetic peer and headless Rune input only. These exercise the native
//! library, including the account identity sent to the bridge after filtering.
use super::*;
use rune::{Key, KeyEvent};
#[path = "../qa/shared_watchlist_capture.rs"]
mod capture;

const RANKED: &str = "00000000000000000000000000000001";
const DUO: &str = "00000000000000000000000000000002";

fn library() -> Value {
    let rows = [
        (A, "Solstice#EUW", "Leona"),
        (B, "Lumi#LUX", "Ahri"),
        (
            "account-2dfc7f24-63a1-450d-b85e-8160ce2d04bc",
            "Orbit#S3T",
            "Lux",
        ),
        (
            "account-2dfc7f24-63a1-450d-b85e-8160ce2d04bd",
            "Kairo#01",
            "Ekko",
        ),
        (
            "account-2dfc7f24-63a1-450d-b85e-8160ce2d04be",
            "Vesper#ACE",
            "Kaisa",
        ),
        (
            "account-2dfc7f24-63a1-450d-b85e-8160ce2d04bf",
            "Riven#N1",
            "Jinx",
        ),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (id, name, champion))| {
        let league = ["diamond", "emerald", "gold", "platinum", "master", "silver"][i];
        let valorant = [
            "ascendant",
            "diamond",
            "platinum",
            "gold",
            "immortal",
            "gold",
        ][i];
        let mut row = json!({
            "id": id, "owned": true, "riotId": name, "hasTotp": i == 0,
            "accountIcon": {"game":"League of Legends","characterId":champion},
            "ranks": [
                {"game":"League of Legends","tier":league,"division":"II"},
                {"game":"VALORANT","tier":valorant,"division":"I"}
            ]
        });
        if i == 0 {
            row["ranks"].as_array_mut().unwrap().push(json!({
                "game":"Teamfight Tactics","tier":"emerald","division":"IV","rating":86
            }));
        }
        row
    })
    .collect();
    let mut snapshot = state(false, rows, Some(A), false);
    snapshot["accountCollections"] = json!({
        "items":[{"id":RANKED,"name":"Ranked","icon":"trophy"},{"id":DUO,"name":"Duo","icon":"duo"}],
        "memberships":[[RANKED, DUO],[DUO],[],[RANKED],[],[DUO]]
    });
    snapshot
}

fn open(snapshot: &Value) -> (Runtime<ReadSurface>, ProductWorker, Peer) {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(ProductGate::default(), Locale::En);
    rt.state = ReadSurface::new(Reader::dev_read_only(gate), Locale::En);
    rt.step_headless(0.);
    press(&mut rt, "product-refresh");
    receive(&mut rt, &worker, &peer, |_| snapshot.clone());
    if rt.find("product-account-cards-mode").is_some() {
        press(&mut rt,"product-account-cards-mode");
    }
    (rt, worker, peer)
}

fn capture(rt: &mut Runtime<ReadSurface>, name: &'static str) {
    if std::env::var_os("PEAKS_COLLECTION_CAPTURE").is_none() {
        return;
    }
    let deadline = std::time::Instant::now() + WAIT;
    while rt.state.account_art_counts().1 != 0 {
        assert!(
            std::time::Instant::now() < deadline,
            "Library artwork still decoding"
        );
        thread::sleep(Duration::from_millis(8));
        rt.step_headless(0.025);
    }
    capture::capture_in(rt, "product-reader-root", name, "PEAKS_COLLECTION_CAPTURE");
}

fn type_into(rt: &mut Runtime<ReadSurface>, field: &str, value: &str) {
    assert!(rt.accessibility_action(field, rune::rune_a11y::Action::Focus, None));
    rt.step_headless(0.017);
    rt.key(KeyEvent::from(Key::Text(value.into())));
    rt.step_headless(0.017);
}

fn assert_inline_creation(rt: &Runtime<ReadSurface>) {
    let tree = rt.accessibility_json();
    assert!(rt.find("collection-dialog").is_none());
    assert!(rt.find("collection-icons").is_none());
    assert!(keyed(&tree, "product-accounts-heading").is_some());
    let sidebar = keyed(&tree, "collection-sidebar").unwrap();
    let list = keyed(sidebar, "collection-rail-list").unwrap();
    let row = keyed(list, "collection-inline-new").unwrap();
    let field = &keyed(row, "collection-name").unwrap()["bounds"];
    let viewport = &list["bounds"];
    for axis in 0..2 {
        let start = field[axis].as_f64().unwrap();
        let size = field[axis + 2].as_f64().unwrap();
        let edge = viewport[axis].as_f64().unwrap();
        let end = edge + viewport[axis + 2].as_f64().unwrap();
        assert!(
            size > 0. && start >= edge && start + size <= end,
            "The field {field} must fit inside the scrollable list {viewport}"
        );
    }
}

#[test]
fn library_columns_and_scope_survive_navigation_and_search() {
    let (mut rt, _worker, _peer) = open(&library());
    let rows = |rt: &Runtime<ReadSurface>, expected: usize| {
        let (x0, y0) = rt.find("product-account-card-0").unwrap();
        let (x1, y1) = rt
            .find(&format!("product-account-card-{}", expected - 1))
            .unwrap();
        let (x2, y2) = rt
            .find(&format!("product-account-card-{expected}"))
            .unwrap();
        assert_eq!((x0, y0), (x2, y1));
        assert!(x1 > x0 && y2 > y0);
    };
    rows(&rt, 2);
    capture(&mut rt, "library-small.rgba");
    rt.set_viewport((1440., 900.), 1.);
    rt.step_headless(0.025);
    rows(&rt, 3);
    capture(&mut rt, "library.rgba");
    press(&mut rt, "collection-filter-0");
    let tree = rt.accessibility_json();
    assert!(
        keyed(&tree, "product-accounts-heading")
            .unwrap()
            .to_string()
            .contains("Ranked")
    );
    capture(&mut rt, "library-filtered.rgba");
    assert!(rt.find("product-account-0").is_some());
    assert!(rt.find("product-account-1").is_none());
    assert!(rt.find("product-account-3").is_some());
    press(&mut rt, "product-account-carousel-mode");
    assert!(rt.find("collection-sidebar").is_some());
    assert!(rt.find("product-account-1").is_none());
    assert!(rt.find("product-carousel-card-3").is_some());
    press(&mut rt, "product-carousel-next");
    assert!(rt.find("dev-connect-3").is_some());
    press(&mut rt, "product-carousel-next");
    assert!(rt.find("dev-connect-0").is_some());
    capture(&mut rt, "carousel-filtered.rgba");
    press(&mut rt, "product-account-cards-mode");
    assert!(rt.find("product-account-1").is_none());
    type_into(&mut rt, "product-account-filter", "lUmI#LUX");
    assert!(rt.find("product-accounts-no-match").is_some());
    press(&mut rt, "collection-reset");
    assert!(rt.find("product-account-1").is_some());
    assert!(rt.find("product-account-0").is_none());
    press(&mut rt, "product-account-clear");
    assert!(rt.find("product-account-0").is_some());
    press(&mut rt, "collection-filter-1");
    press(&mut rt, "collection-all");
    assert!(rt.find("product-account-2").is_some());
    assert!(rt.state.take_job().is_none());
}

#[test]
fn game_columns_show_one_rank_tip_on_hover_or_keyboard_focus() {
    let mut snapshot = library();
    snapshot["accounts"][1]["ranks"][1]["division"] = json!("II");
    let (mut rt, _worker, _peer) = open(&snapshot);
    let tip = "product-rank-tip";
    assert!(rt.find(tip).is_none());
    let tree = rt.accessibility_json();
    for (slot, game, rank) in [
        (0, "League of Legends", "Diamond II"),
        (1, "VALORANT", "Ascendant 1"),
        (2, "Teamfight Tactics", "Emerald IV"),
    ] {
        let label = &keyed(&tree, &format!("product-rank-0-{slot}")).unwrap()["name"];
        assert!(label.as_str().unwrap().contains(game) && label.as_str().unwrap().contains(rank));
        let (mx, my) = rt.find(&format!("product-game-mark-0-{slot}")).unwrap();
        let (x, y) = rt.find(&format!("product-rank-emblem-0-{slot}")).unwrap();
        assert!((mx - x).abs() <= 1. && my < y);
    }
    let (x, y) = rt.find("product-rank-emblem-1-1").unwrap();
    rt.pointer_move(x, y);
    rt.step_headless(0.025);
    capture(&mut rt, "rank-hover.rgba");
    let (tx, ty) = rt.find(tip).expect("hover reveals rank");
    assert!((tx - x).abs() <= 1. && ty > y);
    assert_eq!(rt.find("product-rank-emblem-1-1"), Some((x, y)));
    rt.key(KeyEvent::from(Key::Escape));
    rt.step_headless(0.017);
    assert!(rt.find(tip).is_none());
    rt.pointer_move(5., 5.);
    rt.step_headless(0.017);
    // Last row fits at this viewport but there is no room for a tooltip below it.
    let (_, bottom_y) = rt.find("product-rank-5-1").unwrap();
    rt.set_viewport((1080., bottom_y + 42.), 1.);
    rt.step_headless(0.017);
    let (x, y) = rt.find("product-rank-5-1").unwrap();
    rt.pointer_move(x, y);
    rt.step_headless(0.025);
    capture(&mut rt, "rank-edge.rgba");
    let (tip_x, tip_y) = rt.find(tip).unwrap();
    assert!((tip_x - x).abs() <= 1. && tip_y < y);
    rt.pointer_move(5., 5.);
    rt.step_headless(0.017);
    assert!(rt.find(tip).is_none());
    rt.set_viewport((1080., 680.), 1.);
    rt.step_headless(0.017);
    assert!(rt.accessibility_action("product-account-0", rune::rune_a11y::Action::Focus, None));
    rt.step_headless(0.017);
    for slot in 0..3 {
        rt.key(KeyEvent::from(Key::Tab));
        rt.step_headless(0.017);
        let key = format!("product-rank-0-{slot}");
        assert!(focussed(&rt.accessibility_json(), &key));
        let (x, _) = rt.find(&key).unwrap();
        assert!((rt.find(tip).expect("focus reveals rank").0 - x).abs() <= 1.);
    }
    capture(&mut rt, "rank-focused.rgba");
    rt.key(KeyEvent::from(Key::Tab));
    rt.step_headless(0.017);
    assert!(rt.find(tip).is_none());
    assert!(rt.state.take_job().is_none());
}

#[test]
fn portrait_controls_keep_profile_and_collection_actions_separate() {
    let mut snapshot = library();
    snapshot["settings"]["favoriteGame"] = json!("VALORANT");
    let (mut rt, worker, peer) = open(&snapshot);
    let before = rt.find("dev-connect-1").unwrap();
    let (name_x, _) = rt.find("product-account-1").unwrap();
    let (menu_x, menu_y) = rt.find("collection-menu-1").unwrap();
    let (edit_x, edit_y) = rt.find("dev-manage-1").unwrap();
    assert!(before.0 < name_x && name_x < menu_x);
    assert_eq!(menu_x, edit_x);
    assert!(menu_y < edit_y);
    rt.pointer_move(before.0, before.1);
    for _ in 0..16 {
        rt.step_headless(0.017);
    }
    assert_eq!(rt.find("dev-connect-1"), Some(before));
    capture(&mut rt, "portrait-switch.rgba");
    assert!(rt.state.take_job().is_none());
    rt.pointer_down(before.0, before.1);
    rt.pointer_up(before.0, before.1);
    rt.step_headless(0.017);
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "connect_riot_client");
        assert_eq!(wire["payload"]["accountId"], B);
        snapshot.clone()
    });
    #[cfg(feature = "daily")]
    {
        press(&mut rt, "daily-actions-0");
        press(&mut rt, "daily-signout");
        assert!(rt.find("dev-logout").is_some());
        assert!(rt.state.take_job().is_none());
    }
}

#[test]
fn long_collection_title_keeps_search_and_layout_controls_on_screen() {
    let mut snapshot = library();
    let name = "W".repeat(64);
    snapshot["accountCollections"]["items"][0]["name"] = json!(name);
    let (mut rt, _worker, _peer) = open(&snapshot);
    assert!(rt.find("product-accounts-count").is_none());
    press(&mut rt, "collection-filter-0");
    let tree = rt.accessibility_json();
    let heading = keyed(&tree, "product-accounts-heading").unwrap();
    assert!(heading.to_string().contains(&name));
    let bounds = |key| keyed(&tree, key).unwrap()["bounds"].clone();
    let title = bounds("product-accounts-heading");
    let search = bounds("product-account-filter");
    let add = bounds("dev-add");
    assert!(title[0].as_f64().unwrap() + title[2].as_f64().unwrap() <= search[0].as_f64().unwrap());
    assert!(add[0].as_f64().unwrap() + add[2].as_f64().unwrap() <= 1080.);
    assert_eq!(search[2], 240.);
    press(&mut rt, "product-account-carousel-mode");
    assert!(rt.find("product-accounts-count").is_none());
    capture(&mut rt, "carousel-long.rgba");
    let tree = rt.accessibility_json();
    assert!(
        keyed(&tree, "product-accounts-heading")
            .unwrap()
            .to_string()
            .contains(&name)
    );
    let menu = &keyed(&tree, "collection-menu-0").unwrap()["bounds"];
    let card = &keyed(&tree, "product-carousel-card-0").unwrap()["bounds"];
    assert!(
        menu[0].as_f64().unwrap() + menu[2].as_f64().unwrap()
            <= card[0].as_f64().unwrap() + card[2].as_f64().unwrap(),
        "{menu} exceeds {card}"
    );
}

#[test]
fn carousel_filters_search_and_edits_the_original_account() {
    let mut snapshot = library();
    let (mut rt, worker, peer) = open(&snapshot);
    press(&mut rt, "product-account-carousel-mode");
    capture(&mut rt, "carousel.rgba");
    press(&mut rt, "collection-filter-1");
    type_into(&mut rt, "product-account-filter", "lUmI#LUX");
    assert!(rt.find("product-carousel-next").is_none());
    assert!(rt.find("dev-connect-1").is_some());
    let (x, y) = rt.find("collection-menu-1").unwrap();
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.step_headless(0.017);
    press(&mut rt, "collection-check-1");
    press(&mut rt, "collection-save");
    receive(&mut rt, &worker, &peer, |req| {
        assert_eq!(req["command"], "settings");
        assert_eq!(
            req["payload"],
            json!({"accountId": B,"accountCollections":{"memberships":[]}})
        );
        snapshot["accountCollections"]["memberships"][1] = json!([]);
        snapshot["devStatus"] = json!("saved");
        snapshot
    });
    assert!(rt.find("product-accounts-no-match").is_some());
    press(&mut rt, "collection-reset");
    assert!(rt.find("collection-menu-1").is_some());
    assert!(rt.find("product-account-membership-1").is_none());
    assert!(rt.find("product-account-0").is_none());
    press(&mut rt, "product-account-clear");
    press(&mut rt, "product-sidebar-toggle");
    press(&mut rt, "collection-picker");
    press(&mut rt, "collection-filter-0");
    press(&mut rt, "product-account-grid-mode");
    assert!(rt.find("product-account-3").is_some());
    assert!(rt.find("product-account-1").is_none());
    assert!(rt.state.take_job().is_none());
}

#[test]
fn library_checklist_and_drag_preserve_other_collections() {
    let mut snapshot = library();
    let (mut rt, worker, peer) = open(&snapshot);
    press(&mut rt, "collection-filter-1");
    press(&mut rt, "collection-menu-1");
    capture(&mut rt, "membership.rgba");
    press(&mut rt, "collection-check-0");
    press(&mut rt, "collection-save");
    snapshot["devStatus"] = json!("saved");
    snapshot["accountCollections"]["memberships"][1] = json!([RANKED, DUO]);
    receive(&mut rt, &worker, &peer, |req| {
        assert_eq!(req["command"], "settings");
        assert_eq!(
            req["payload"],
            json!({"accountId": B,"accountCollections":{"memberships":[RANKED, DUO]}})
        );
        snapshot.clone()
    });
    press(&mut rt, "collection-filter-0");
    assert!(rt.find("product-account-1").is_some());
    // The third visible tile still addresses original roster index 3.
    let drag = |rt: &mut Runtime<ReadSurface>, source: &str| {
        let (sx, sy) = rt.find(source).unwrap();
        let (tx, ty) = rt.find("collection-filter-1").unwrap();
        rt.pointer_move(sx, sy);
        rt.pointer_down(sx, sy);
        rt.pointer_move(sx - 12., sy);
        rt.step_headless(0.017);
        rt.pointer_move(tx, ty);
        rt.step_headless(0.017);
        rt.pointer_up(tx, ty);
        rt.step_headless(0.017);
    };
    drag(&mut rt, "product-account-face-3");
    snapshot["accountCollections"]["memberships"][3] = json!([RANKED, DUO]);
    receive(&mut rt, &worker, &peer, |req| {
        assert_eq!(req["command"], "settings");
        assert_eq!(
            req["payload"],
            json!({"accountId":snapshot["accounts"][3]["id"],
            "accountCollections":{"memberships":[RANKED, DUO]}})
        );
        snapshot.clone()
    });
    drag(&mut rt, "product-account-face-3");
    assert!(
        rt.state.take_job().is_none(),
        "duplicate drop sent another write"
    );
    assert!(rt.find("product-accounts").is_some());
    press(&mut rt, "product-account-carousel-mode");
    press(&mut rt, "collection-all");
    for _ in 0..28 {
        rt.step_headless(0.017);
    }
    drag(&mut rt, "product-account-1");
    assert!(rt.state.take_job().is_none());
    press(&mut rt, "product-carousel-next");
    for _ in 0..28 {
        rt.step_headless(0.017);
    }
    drag(&mut rt, "product-account-2");
    receive(&mut rt, &worker, &peer, |req| {
        assert_eq!(req["command"], "settings");
        assert_eq!(
            req["payload"],
            json!({"accountId":snapshot["accounts"][2]["id"],
            "accountCollections":{"memberships":[DUO]}})
        );
        snapshot["accountCollections"]["memberships"][2] = json!([DUO]);
        snapshot
    });
}

#[test]
fn library_creation_defaults_to_a_folder_then_edit_offers_game_icons() {
    let mut snapshot = library();
    let (mut rt, worker, peer) = open(&snapshot);
    press(&mut rt, "collection-new");
    assert_inline_creation(&rt);
    assert!(focussed(&rt.accessibility_json(), "collection-name"));
    assert!(rt.find("collection-icon-val").is_none());
    capture(&mut rt, "new-collection.rgba");
    // Typing immediately after + must work without first clicking the new row.
    rt.key(KeyEvent::from(Key::Text("Smurfs".into())));
    rt.step_headless(0.017);
    rt.key(KeyEvent::from(Key::Enter));
    rt.step_headless(0.017);
    receive(&mut rt, &worker, &peer, |req| {
        assert_eq!(req["command"], "settings");
        let id = req["payload"]["accountCollections"]["create"][0]["id"]
            .as_str()
            .unwrap();
        assert_eq!(id.len(), 32);
        assert_eq!(
            req["payload"],
            json!({"accountCollections":{"create":[{"id":id,"name":"Smurfs"}]}})
        );
        snapshot["accountCollections"]["items"]
            .as_array_mut()
            .unwrap()
            .push(json!({
                "id":id, "name":"Smurfs", "icon":"folder"
            }));
        snapshot["devStatus"] = json!("saved");
        snapshot.clone()
    });
    assert!(rt.find("collection-inline-new").is_none());
    assert!(rt.find("collection-filter-2").is_some());
    press(&mut rt, "collection-edit-0");
    for key in [
        "collection-icon-val",
        "collection-icon-tft",
        "collection-icon-lol",
    ] {
        assert!(rt.find(key).is_some(), "{key}");
    }
    press(&mut rt, "collection-icon-val");
    capture(&mut rt, "edit-collection.rgba");
    press(&mut rt, "collection-done");
    receive(&mut rt, &worker, &peer, |req| {
        assert_eq!(req["command"], "settings");
        assert_eq!(
            req["payload"],
            json!({"accountCollections":{"update":[{"id":RANKED,"name":"Ranked","icon":"val"}]}})
        );
        snapshot["accountCollections"]["items"][0]["icon"] = json!("val");
        snapshot
    });
    assert!(rt.find("collection-name").is_none());
}

#[test]
fn deleting_the_selected_collection_keeps_its_accounts_and_resets_the_filter() {
    let mut snapshot = library();
    let (mut rt, worker, peer) = open(&snapshot);
    press(&mut rt, "collection-filter-0");
    press(&mut rt, "collection-edit-0");
    press(&mut rt, "collection-delete");
    assert!(rt.state.take_job().is_none());
    press(&mut rt, "collection-delete-confirm");
    receive(&mut rt, &worker, &peer, |req| {
        assert_eq!(req["command"], "settings");
        assert_eq!(
            req["payload"],
            json!({"accountCollections":{"delete":[RANKED]}})
        );
        snapshot["accountCollections"]["items"]
            .as_array_mut()
            .unwrap()
            .remove(0);
        snapshot["accountCollections"]["memberships"] = json!([[DUO], [DUO], [], [], [], [DUO]]);
        snapshot["devStatus"] = json!("saved");
        snapshot
    });
    for i in 0..6 {
        assert!(rt.find(&format!("product-account-{i}")).is_some());
    }
    assert!(rt.find("product-account-membership-3").is_none());
}

#[cfg(feature = "daily")]
#[test]
fn library_hides_collection_names_in_aliases_mode() {
    let mut snapshot = state(
        false,
        vec![json!({
            "id":A,"owned":true,"nickname":"Joueur 1"
        })],
        Some(A),
        true,
    );
    snapshot["dailyAliases"] = json!(true);
    snapshot["accountCollections"] = json!({
        "items":[{"id":DUO,"name":"CollectionCanary","icon":"folder"}],
        "memberships":[[DUO]]
    });
    let (mut rt, _worker, _peer) = open(&snapshot);
    let (x, y) = rt.find("product-account-face-0").unwrap();
    rt.pointer_move(x, y);
    rt.step_headless(0.025);
    let tree = rt.accessibility_json().to_string();
    assert!(tree.contains("Player 1"));
    assert!(!tree.contains("Joueur 1"));
    assert!(!tree.contains("CollectionCanary"));
    press(&mut rt,"dev-account-menu");
    assert!(rt.find("dev-menu-edit").is_none());
    assert!(rt.find("product-lock-vault").is_some());
    press(&mut rt,"dev-menu-close");
    press(&mut rt, "product-account-carousel-mode");
    assert!(rt.find("collection-sidebar").is_none());
    assert!(rt.find("collection-menu-0").is_none());
    assert!(
        !rt.accessibility_json()
            .to_string()
            .contains("CollectionCanary")
    );
    press(&mut rt, "product-account-grid-mode");
    for key in [
        "collection-sidebar",
        "collection-menu-0",
        "dev-manage-0",
        "daily-actions-0",
    ] {
        assert!(rt.find(key).is_none());
    }
}

#[test]
fn new_collection_autofocus_validates_then_escape_cancels_without_writing() {
    let (mut rt, _worker, _peer) = open(&library());
    press(&mut rt, "collection-new");
    assert!(focussed(&rt.accessibility_json(), "collection-name"));
    for key in [Key::Enter, Key::Text("  rAnKeD  ".into()), Key::Enter] {
        rt.key(KeyEvent::from(key));
        rt.step_headless(0.017);
        assert_inline_creation(&rt);
        assert!(rt.state.take_job().is_none());
    }
    rt.key(KeyEvent::from(Key::Escape));
    rt.step_headless(0.017);
    assert!(rt.find("collection-name").is_none());
    assert!(rt.find("collection-inline-new").is_none());
    assert!(rt.state.take_job().is_none());
}

#[test]
fn sidebar_creation_reveals_the_input_in_a_scrolled_list_and_keeps_filters_interactive() {
    let mut snapshot = library();
    for n in 3..=40 {
        snapshot["accountCollections"]["items"]
            .as_array_mut()
            .unwrap()
            .push(json!({
                "id":format!("{n:032x}"),"name":format!("Collection {n}"),"icon":"folder"
            }));
    }
    let (mut rt, _worker, _peer) = open(&snapshot);
    rt.update(|_, tx| tx.scroll_to_instant("collection-rail-list", 0., 100000.));
    rt.step_headless(0.017);
    press(&mut rt, "collection-new");
    rt.step_headless(0.017);
    assert_inline_creation(&rt);
    assert!(focussed(&rt.accessibility_json(), "collection-name"));
    let (_, all) = rt.find("collection-all").unwrap();
    let (_, input) = rt.find("collection-name").unwrap();
    let (x, first) = rt.find("collection-filter-0").unwrap();
    assert!(all < input && input < first);
    rt.pointer_move(x, first);
    rt.pointer_down(x, first);
    rt.step_headless(0.017);
    rt.pointer_up(x, first);
    rt.step_headless(0.017);
    assert!(rt.find("collection-inline-new").is_none());
    assert!(rt.find("product-account-0").is_some());
    assert!(rt.find("product-account-1").is_none());
    assert!(rt.state.take_job().is_none());
}

#[test]
fn losing_the_snapshot_revokes_the_sidebar_and_any_open_editor() {
    let mut snapshot = library();
    snapshot["accountCollections"]["items"][0]["name"] = json!("PrivateCanary");
    let (mut rt, worker, _peer) = open(&snapshot);
    press(&mut rt, "collection-filter-0");
    press(&mut rt, "collection-edit-0");
    assert!(
        rt.accessibility_json()
            .to_string()
            .contains("PrivateCanary")
    );
    drop(worker);
    rt.set_viewport((1100., 680.), 1.);
    rt.step_headless(0.017);
    assert!(rt.find("collection-dialog").is_none());
    assert!(rt.find("collection-sidebar").is_none());
    assert!(
        !rt.accessibility_json()
            .to_string()
            .contains("PrivateCanary")
    );
}

#[test]
fn failed_collection_save_keeps_the_entered_name_for_retry() {
    let mut snapshot = library();
    let (mut rt, worker, peer) = open(&snapshot);
    press(&mut rt, "collection-new");
    type_into(&mut rt, "collection-name", "Weekend");
    for status in ["failed", "saved"] {
        type_into(&mut rt, "collection-name", "");
        rt.key(KeyEvent::from(Key::Enter));
        rt.step_headless(0.017);
        receive(&mut rt, &worker, &peer, |wire| {
            let created = wire["payload"]["accountCollections"]["create"]
                .as_array()
                .unwrap();
            assert_eq!(created.len(), 1);
            assert_eq!(created[0]["name"], "Weekend");
            if status == "saved" {
                snapshot["accountCollections"]["items"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({
                        "id":created[0]["id"],"name":"Weekend","icon":"folder"
                    }));
            }
            snapshot["devStatus"] = json!(status);
            snapshot.clone()
        });
        assert_eq!(rt.find("collection-name").is_some(), status == "failed");
        if status == "failed" {
            assert_inline_creation(&rt);
        }
    }
}

#[test]
fn profile_creates_and_customizes_a_membership_only_when_saved() {
    let mut snapshot = library();
    let (mut rt, worker, peer) = open(&snapshot);
    press(&mut rt, "dev-manage-0");
    press(&mut rt, "collection-new");
    assert!(focussed(&rt.accessibility_json(), "collection-name"));
    assert!(rt.find("collection-icons").is_none());
    capture(&mut rt, "profile-create.rgba");
    rt.key(KeyEvent::from(Key::Escape));
    rt.step_headless(0.017);
    assert!(rt.find("account-editor").is_some());
    assert!(rt.find("collection-name").is_none());
    press(&mut rt, "collection-new");
    type_into(&mut rt, "collection-name", "Weekend");
    rt.key(KeyEvent::from(Key::Enter));
    rt.step_headless(0.017);
    press(&mut rt, "collection-edit-2");
    press(&mut rt, "collection-icon-tft");
    press(&mut rt, "collection-done");
    assert!(rt.state.take_job().is_none());
    press(&mut rt, "dev-save");
    receive(&mut rt, &worker, &peer, |req| {
        assert_eq!(req["command"], "set_account_icon");
        assert_eq!(req["payload"]["accountId"], A);
        let changes = &req["payload"]["accountCollections"];
        let id = &changes["create"][0]["id"];
        let item = json!({"name":"Weekend","id":id,"icon":"tft"});
        assert_eq!(changes["create"], json!([{"id":id,"name":"Weekend"}]));
        assert_eq!(changes["update"], json!([item]));
        let selected = changes["memberships"].as_array().unwrap();
        assert_eq!(selected.len(), 3);
        assert!(
            selected.contains(id)
                && selected.contains(&json!(RANKED))
                && selected.contains(&json!(DUO))
        );
        snapshot["accountCollections"]["items"]
            .as_array_mut()
            .unwrap()
            .push(item);
        snapshot["accountCollections"]["memberships"][0] = json!(selected);
        snapshot["devStatus"] = json!("saved");
        snapshot
    });
    assert!(rt.find("account-editor").is_none());
    press(&mut rt, "collection-filter-2");
    assert!(rt.find("product-account-0").is_some());
    assert!(rt.find("product-account-1").is_none());
}

#[test]
fn long_library_keeps_settings_accessible_and_collapsed_filters_work() {
    let mut snapshot = library();
    for n in 3..=128 {
        snapshot["accountCollections"]["items"]
            .as_array_mut()
            .unwrap()
            .push(json!({
                "id":format!("{n:032x}"),"name":format!("Collection {n}"),"icon":"folder"
            }));
    }
    let (mut rt, _worker, _peer) = open(&snapshot);
    for compact in [false, true] {
        if compact {
            press(&mut rt, "product-sidebar-toggle");
        }
        let (_, y) = rt.find("product-settings").unwrap();
        assert!((400.0..640.).contains(&y), "Settings at {y}");
        press(&mut rt, "collection-filter-0");
        assert!(rt.find("product-account-1").is_none());
        press(&mut rt, "collection-all");
        assert!(rt.find("product-account-1").is_some());
    }
    press(&mut rt, "collection-picker");
    assert!(rt.find("collection-picker-list").is_some());
    rt.key(KeyEvent::from(Key::Escape));
    rt.step_headless(0.017);
    assert!(rt.find("collection-picker-list").is_none());
    rt.set_viewport((940., 640.), 1.);
    rt.step_headless(0.017);
    press(&mut rt, "collection-picker");
    press(&mut rt, "collection-filter-0");
    assert!(rt.find("product-account-1").is_none());
}

#[cfg(feature = "daily")]
#[test]
fn optimization_has_the_full_roster_and_leaves_the_grid_filter_intact() {
    let mut snapshot = library();
    let (mut rt, worker, peer) = open(&snapshot);
    press(&mut rt, "collection-filter-0");
    assert!(rt.find("product-account-1").is_none());
    press(&mut rt, "product-nav-optimization");
    let mut profile = json!({"maxFps":165,"limitFps":1,"reflex":2,"vsync":0,"multithreaded":1});
    crate::optimization_settings::apply_preset(&mut profile, 0);
    snapshot["optimization"] = json!({"revision":"0123456789abcdef0123456789abcdef",
        "sync":true,"profiles":[profile,profile,null,null,null,null],"status":"ready","applied":2});
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["payload"], json!({"valorantOptimization":"read"}));
        snapshot
    });
    assert!(rt.find("collection-sidebar").is_none());
    press(&mut rt, "optimization-account");
    assert!(rt.find("optimization-account-1").is_some());
    press(&mut rt, "optimization-account-0");
    press(&mut rt, "product-nav-accounts");
    assert!(rt.find("product-account-0").is_some());
    assert!(rt.find("product-account-1").is_none());
    press(&mut rt, "collection-all");
    assert!(rt.find("product-account-1").is_some());
}
