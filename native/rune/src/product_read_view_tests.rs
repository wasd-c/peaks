//! Only Rune's in-memory Runtime and the existing synthetic NDJSON Peer.
//! No window host, process launcher, real vault, OS clipboard, or updater.
use super::*;
use crate::{
    product_read_view::{self, Locale, ReadSurface},
    product_reader::{ReadDone, Reader},
};
use rune::{App, AppSpec, Env, Runtime};

fn new_runtime(host: ProductGate, locale: Locale) -> Runtime<ReadSurface> {
    let mut spec = AppSpec::new(
        "Isolated reader test",
        (1080., 680.),
        || ReadSurface::new(Reader::new(ProductGate::default()), Locale::En),
        product_read_view::view_frame,
    );
    spec.poll = Some(ReadSurface::poll);
    let mut rt = App::new(spec).headless_runtime(
        (1080., 680.),
        Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.state = ReadSurface::new(Reader::new(host), locale);
    rt.step_headless(0.);
    rt
}

fn press(rt: &mut Runtime<ReadSurface>, key: &str) {
    assert!(
        rt.accessibility_action(key, rune::rune_a11y::Action::Click, None),
        "missing {key}"
    );
    rt.step_headless(0.017);
}

fn dump(rt: &Runtime<ReadSurface>, case: &str) -> Value {
    let tree = rt.accessibility_json();
    if std::env::var_os("PEAKS_TEST_DUMP_READ_TREES").is_some() {
        println!("PEAKS_READER_A11Y {case} {tree}");
    }
    tree
}

fn keyed<'a>(tree: &'a Value, key: &str) -> Option<&'a Value> {
    if tree.get("key").and_then(Value::as_str) == Some(key) {
        return Some(tree);
    }
    tree.get("children")
        .and_then(Value::as_array)
        .and_then(|values| values.iter().find_map(|value| keyed(value, key)))
}

fn focussed(tree: &Value, key: &str) -> bool {
    keyed(tree, key)
        .and_then(|node| node["states"].as_array())
        .is_some_and(|states| states.iter().any(|state| state.as_str() == Some("focused")))
}

fn response(
    rt: &mut Runtime<ReadSurface>,
    worker: &ProductWorker,
    peer: &Peer,
    produce: impl FnOnce(Value) -> Value,
) -> ReadDone {
    let job = rt.state.take_job().expect("sealed read requested");
    thread::scope(|ctx| {
        let pending = ctx.spawn(|| job.run(worker));
        let wire = peer.take();
        let id = wire["id"].clone();
        peer.send(json!({"id":id,"result":produce(wire)}));
        pending.join().unwrap()
    })
}

fn finish(rt: &mut Runtime<ReadSurface>, done: ReadDone, expected_accepted: bool) {
    rt.update(|s, tx| assert_eq!(s.complete(done, tx), expected_accepted));
    rt.step_headless(0.017);
}

fn receive(
    rt: &mut Runtime<ReadSurface>,
    worker: &ProductWorker,
    peer: &Peer,
    produce: impl FnOnce(Value) -> Value,
) {
    let done = response(rt, worker, peer, produce);
    finish(rt, done, true);
}

fn start(rt: &mut Runtime<ReadSurface>, worker: &ProductWorker, peer: &Peer, locked: bool) {
    press(rt, "product-refresh");
    assert!(rt.find("product-loading").is_some());
    receive(rt, worker, peer, |wire| {
        assert_eq!(wire["command"], "state");
        if locked {
            state(true, vec![], None, false)
        } else {
            state(false, vec![owned(A)], Some(A), false)
        }
    });
}

#[path = "product_account_grid_tests.rs"]
mod grid_tests;
#[cfg(feature = "dev-vault")]
#[path = "product_collection_tests.rs"]
mod collection_tests;
#[cfg(feature="daily")]
#[path = "optimization_tests.rs"]
mod optimization_tests;
#[path = "product_game_preferences_tests.rs"]
mod game_preferences_tests;
#[path = "product_language_tests.rs"]
mod language_tests;
#[path = "product_report_parity_tests.rs"]
mod report_parity_tests;
#[path = "product_history_filter_tests.rs"]
mod history_filter_tests;
#[path = "product_search_tests.rs"]
mod search_tests;
#[path = "product_share_tests.rs"]
mod share_tests;
#[path = "product_unlock_tests.rs"]
mod unlock_flow_tests;
#[path = "product_watchlist_tests.rs"]
mod watchlist_tests;

#[test]
fn product_account_cards_show_owned_snapshot_titles_and_rank_units_only() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::Fr);
    press(&mut rt, "product-refresh");
    const C: &str = "account-5ed99bcb-8475-4cdd-95e3-1d7b1a116933";
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "state");
        state(
            false,
            vec![
                json!({"id":B,"owned":false,"riotId":"Foreign#HIDE","nickname":"NeverShowForeign"}),
                json!({"id":A,"owned":true,"riotId":"Crépuscule#TagCanary","nickname":"Compte du foyer",
                "puuid":"provider-id-canary","ranks":[
                    {"game":"VALORANT","tier":"ascendant","division":"2","rating":74},
                    {"game":"League of Legends","tier":"diamond","division":"IV","rating":0},
                    {"game":"Teamfight Tactics","tier":"emerald","division":"II","rating":null}]}),
                json!({"id":C,"riotId":"Legacy#Ignore","nickname":"LegacyCanary"}),
            ],
            Some(B),
            false,
        )
    });
    let text = dump(&rt, "owned-snapshot-cards").to_string();
    for label in [
        "Compte du foyer",
        "Compte 2",
        "Diamant IV · 0 LP",
        "Ascendant 2 · 74 RR",
        "Émeraude II",
    ] {
        assert!(text.contains(label), "missing {label}");
    }
    for hidden in [
        A,
        B,
        C,
        "TagCanary",
        "NeverShowForeign",
        "provider-id-canary",
        "LegacyCanary",
        "• actif",
        "Émeraude II · 0 LP",
    ] {
        assert!(!text.contains(hidden), "unexpected {hidden}");
    }
    assert!(text.find("Diamant IV").unwrap() < text.find("Ascendant 2").unwrap());
    press(&mut rt, "product-account-0");
    let late = response(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "account_activity");
        assert_eq!(wire["payload"], json!({"accountId":A}));
        archive_fixture(0)
    });
    rt.update(|s, _| s.set_private(true));
    finish(&mut rt, late, false);
    let tree = dump(&rt, "private-snapshot-cards").to_string();
    assert!(!tree.contains("Compte du foyer") && !tree.contains("Ascendant"));
}

const MAPS: [&str; 9] = [
    "Abyss", "Ascent", "Bind", "Breeze", "Haven", "Icebox", "Lotus", "Pearl", "Split",
];

fn archive_fixture(size: usize) -> Value {
    json!({"matches":(0..size).map(|p|json!({"id":format!("reader-archive-{p}")})).collect::<Vec<_>>(),
           "ranks":[],"identities":[],"connectionDays":[],"matchBatchSize":3})
}

fn archived(id: &str) -> Value {
    let n: usize = id.strip_prefix("reader-archive-").unwrap().parse().unwrap();
    let mut data = report(id);
    data["map"] = json!(MAPS[n]);
    if n == 1 {
        data.as_object_mut().unwrap().remove("durationSeconds");
    }
    data["teams"] = json!([
        {"players":[{"riotId":"not-rendered-in-summary","puuid":"player-private-marker","self":true,
                      "stats":{"kills":24,"deaths":13,"assists":6,"performanceScore":355,"combatScore":6678,"roundsPlayed":21}},
                     {"name":"protected-player","hidden":true,"stats":{"kills":987654}}]},
        {"players":[]},
        {"players":null},
        {}
    ]);
    data
}

fn batch_response(wire: Value, positions: &[usize]) -> Value {
    assert_eq!(wire["command"], "account_match");
    assert_eq!(wire["payload"]["accountId"], A);
    let ids = wire["payload"]["matchIds"].as_array().unwrap();
    assert_eq!(
        ids,
        &positions
            .iter()
            .map(|pos| json!(format!("reader-archive-{pos}")))
            .collect::<Vec<_>>()
    );
    json!(
        ids.iter()
            .rev()
            .map(|id| archived(id.as_str().unwrap()))
            .collect::<Vec<_>>()
    )
}

#[test]
fn product_surface_reads_and_pages_archive_with_focus_and_privacy() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::Fr);
    assert!(rt.find("product-unavailable").is_some());
    assert!(peer.requests.try_recv().is_err(), "no implicit connection");
    start(&mut rt, &worker, &peer, false);
    let roster = dump(&rt, "roster-fr");
    assert!(keyed(&roster, "product-account-0").is_some());
    assert!(!roster.to_string().contains(A));
    press(&mut rt, "product-account-0");
    assert!(focussed(&dump(&rt, "history-begin"), "product-back"));
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "account_activity");
        assert_eq!(wire["payload"], json!({ "accountId":A }));
        archive_fixture(9)
    });
    for positions in [&[0, 1, 2][..], &[3, 4, 5][..], &[6, 7][..]] {
        assert!(rt.find("product-loading").is_some());
        assert!(
            rt.find("product-report-0").is_none(),
            "must not render partial result"
        );
        receive(&mut rt, &worker, &peer, |wire| {
            batch_response(wire, positions)
        });
    }
    let first = dump(&rt, "history-page-one");
    let first_text = first.to_string();
    assert!(first_text.find("Abyss") < first_text.find("Ascent"));
    for marker in ["VALORANT", "Victoire", "Competitive", "+21 RR"] {
        assert!(
            keyed(&first, "product-report-0")
                .unwrap()
                .to_string()
                .contains(marker)
        );
    }
    assert!(
        keyed(&first, "product-report-0")
            .unwrap()
            .to_string()
            .contains("0 s")
    );
    assert!(
        !keyed(&first, "product-report-1")
            .unwrap()
            .to_string()
            .contains("0 s")
    );
    assert!(rt.find("product-history-next").is_some());
    assert!(rt.find("product-history-back").is_none());
    press(&mut rt, "product-history-next");
    receive(&mut rt, &worker, &peer, |wire| batch_response(wire, &[8]));
    let second = dump(&rt, "history-page-two");
    assert!(
        keyed(&second, "product-report-0")
            .unwrap()
            .to_string()
            .contains("Split")
    );
    assert!(rt.find("product-report-1").is_none());
    assert!(rt.find("product-history-next").is_none());
    assert!(rt.find("product-history-back").is_some());

    press(&mut rt, "product-report-0");
    assert!(focussed(&dump(&rt, "report-pending"), "product-back"));
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(
            wire["payload"],
            json!({ "accountId":A,"matchId":"reader-archive-8" })
        );
        let mut detail = archived("reader-archive-8");
        detail["roundTimeline"] =
            json!([{"won":true,"events":["plant"]},{"won":false,"events":["kill"]}]);
        detail
    });
    let text = dump(&rt, "report-ready").to_string();
    for marker in [
        "Split",
        "K/D/A 24/13/6",
        "Manches: 2",
        "0 s",
        "\u{00c9}quipe 2 \u{2022} 0",
    ] {
        assert!(text.contains(marker), "missing {marker}");
    }
    assert!(
        !text.contains("\u{00c9}quipe 3 \u{2022} 0")
            && !text.contains("\u{00c9}quipe 4 \u{2022} 0")
    );
    for secret in [
        A,
        "reader-archive-8",
        "not-rendered-in-summary",
        "player-private-marker",
    ] {
        assert!(!text.contains(secret));
    }
    for marker in [if cfg!(feature="daily"){"Performance"}else{"ACS"}, if cfg!(feature="daily"){"355/500"}else{"318"}, "Joueur masqu"] {
        assert!(text.contains(marker), "missing {marker}");
    }
    assert!(!text.contains("protected-player") && !text.contains("987654"));
    assert!(rt.find("product-report-round-1").is_none());
    press(&mut rt, "product-timeline-toggle");
    let rounds = dump(&rt, "expanded-report-rounds");
    assert!(
        keyed(&rounds, "product-report-round-1")
            .unwrap()
            .to_string()
            .contains("Pose du spike")
    );
    assert!(
        keyed(&rounds, "product-report-round-2")
            .unwrap()
            .to_string()
            .contains("D\u{e9}faite")
    );
    assert!(
        peer.requests.try_recv().is_err(),
        "disclosure is presentation-only"
    );
    press(&mut rt, "product-timeline-toggle");
    assert!(rt.find("product-report-round-1").is_none());
    press(&mut rt, "product-back");
    assert!(focussed(
        &dump(&rt, "return-report-origin"),
        "product-report-0"
    ));
    press(&mut rt, "product-history-back");
    for positions in [&[0, 1, 2][..], &[3, 4, 5][..], &[6, 7][..]] {
        receive(&mut rt, &worker, &peer, |wire| {
            batch_response(wire, positions)
        });
    }
    assert!(dump(&rt, "history-previous").to_string().contains("Abyss"));
    press(&mut rt, "product-back");
    assert!(focussed(
        &dump(&rt, "return-account-origin"),
        "product-account-0"
    ));

    press(&mut rt, "product-account-0");
    let late = response(&mut rt, &worker, &peer, |_| archive_fixture(9));
    rt.update(|s, _| s.set_private(true));
    finish(&mut rt, late, false);
    let private = dump(&rt, "privacy-after-late");
    assert!(!private.to_string().contains("Abyss"));
    assert!(keyed(&private, "product-private").is_some());
    assert!(rt.state.take_job().is_none());
    assert!(peer.requests.try_recv().is_err());
}

#[test]
#[cfg(feature="dev-vault")]
fn daily_history_shows_board_champion_and_round_metrics(){
    let (gate, worker, peer) = pair();
    let mut rt=new_runtime(ProductGate::default(),Locale::Fr);
    rt.state=ReadSurface::new(Reader::dev_read_only(gate),Locale::Fr);
    rt.step_headless(0.);
    start(&mut rt,&worker,&peer,false);
    press(&mut rt,"product-account-0");
    receive(&mut rt,&worker,&peer,|_|archive_fixture(3));
    let units=["DA_18_Camille","DA_18_Elise","DA_18_Caitlyn","DA_18_Diana","DA_Fiddlesticks18","DA_18_Cassiopeia","DA_18_Morgana","DA_Sentinel18"]
        .into_iter().enumerate().map(|(i,id)|json!({"id":id,"stars":if i==1{3}else{2},"items":if i<3 {vec!["DA_WarmogsArmor","DA_InfinityEdge","DA_GargoyleStoneplate"]}else{vec![]}})).collect::<Vec<_>>();
    let records=json!([
        {"id":"reader-archive-0","game":"Teamfight Tactics","result":"Top 4","mode":"Ranked","playedAtTimestamp":1780000000000u64,"durationSeconds":1981,"delta":"+32 LP","teams":[{"players":[{"self":true,"stats":{"placement":2,"level":8,"damage":79},"composition":{"setNumber":18,"units":units,"traits":[{"id":"DA_18_Defender","tier":2,"count":4}]}}]}]},
        {"id":"reader-archive-1","game":"League of Legends","result":"Defeat","map":"Summoner's Rift","mode":"Ranked","playedAtTimestamp":1780000000000u64,"durationSeconds":1800,"delta":"-18 LP","teams":[{"players":[{"self":true,"agent":"17","stats":{"kills":7,"deaths":4,"assists":9,"minions":180,"vision":15,"damage":27625}}]}]},
        {"id":"reader-archive-2","game":"VALORANT","result":"Win","map":"Abyss","mode":"Competitive","score":"13-10","playedAtTimestamp":1780000000000u64,"durationSeconds":2071,"delta":"+21 RR","teams":[{"players":[{"self":true,"agent":"Waylay","stats":{"kills":19,"deaths":12,"assists":7,"performanceScore":364.5,"combatScore":5290,"roundsPlayed":23,"headshots":21,"bodyshots":42,"legshots":4}}]}]}
    ]);
    receive(&mut rt,&worker,&peer,|_|records.clone());
    for _ in 0..30{std::thread::sleep(std::time::Duration::from_millis(8));rt.step_headless(0.017);}
    #[path="../qa/shared_watchlist_capture.rs"]
    mod capture;
    capture::capture_in(&mut rt,"product-history","daily-history.rgba","PEAKS_HISTORY_CAPTURE");
    let tree=rt.accessibility_json();
    for (i,label) in ["Elise","Teemo","Waylay"].into_iter().enumerate(){
        assert!(keyed(&tree,&format!("product-report-{i}")).unwrap().to_string().contains(label),"{label}");
    }
    #[cfg(feature="daily")]
    if std::env::var_os("PEAKS_HISTORY_CAPTURE").is_some(){
        rt.set_viewport((1900.,900.),1.);
        for _ in 0..8{rt.step_headless(0.017);}
        capture::capture_in(&mut rt,"product-history","daily-wide.rgba","PEAKS_HISTORY_CAPTURE");
        rt.set_viewport((1080.,680.),1.);
        rt.step_headless(0.017);
    }
    #[cfg(feature="daily")]
    {
        let (x,y)=rt.find("tft-unit-history-0-0-0").unwrap();
        rt.pointer_move(x,y);
        for _ in 0..18 {rt.step_headless(0.017);}
        assert!(rt.find("tft-cast-tip").is_some());
        daily_workspace_tests::capture(&mut rt,"tft-hover");
        rt.pointer_move(3.,3.);
        rt.step_headless(0.017);
        assert!(rt.find("tft-cast-tip").is_none());
    }
    press(&mut rt,"product-report-0");
    receive(&mut rt,&worker,&peer,|_|records[0].clone());
    for _ in 0..30{std::thread::sleep(std::time::Duration::from_millis(8));rt.step_headless(0.017);}
    capture::capture_in(&mut rt,"product-report-detail","daily-report.rgba","PEAKS_HISTORY_CAPTURE");
    assert!(rt.accessibility_json().to_string().contains("Elise"));
    #[cfg(feature="daily")]
    {
        press(&mut rt,"product-recap-open");
        press(&mut rt,"product-share-open");
        for _ in 0..120{
            if rt.find("product-share-image").is_some(){break;}
            std::thread::sleep(std::time::Duration::from_millis(5));
            rt.step_headless(0.017);
        }
        assert!(rt.find("product-share-image").is_some());
        assert!(rt.find("daily-copy-image").is_some());
        capture::capture_in(&mut rt,"product-reader-root","daily-tft-share.rgba","PEAKS_HISTORY_CAPTURE");
    }
}

#[test]
fn mixed_archive_labels_do_not_guess_result_map_or_points() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::En);
    start(&mut rt, &worker, &peer, false);
    press(&mut rt, "product-account-0");
    receive(&mut rt, &worker, &peer, |_| archive_fixture(3));
    let records = [
        json!({"id":"reader-archive-2","game":"future-game","result":"future-result","map":null}),
        json!({"id":"reader-archive-1","game":"League of Legends","result":"Defeat","score":"7-14","delta":"-21 LP"}),
        json!({"id":"reader-archive-0","game":"Teamfight Tactics","result":"Top 4","score":4,"delta":"0 LP","durationSeconds":0}),
    ];
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "account_match");
        json!(records)
    });
    let tree = dump(&rt, "mixed-archive");
    let tft = keyed(&tree, "product-report-0").unwrap().to_string();
    assert!(
        tft.contains("Teamfight Tactics")
            && tft.contains("Top 4")
            && tft.contains("0 LP")
            && tft.contains("0 s")
    );
    let league = keyed(&tree, "product-report-1").unwrap().to_string();
    assert!(
        league.contains("League of Legends")
            && league.contains("Defeat")
            && league.contains("-21 LP")
    );
    assert!(!league.contains("0 s"));
    let unknown = keyed(&tree, "product-report-2").unwrap().to_string();
    assert!(unknown.contains("Recorded match"));
    for marker in [
        "future-game",
        "future-result",
        "Defeat",
        "0 LP",
        "0 s",
        "reader-archive",
    ] {
        assert!(!unknown.contains(marker), "unexpected {marker}");
    }
    for (row, scene, expected) in [
        (
            0,
            "mixed-report-tft",
            "Teamfight Tactics \u{2022} Top 4 \u{2022} 4 \u{2022} 0 LP \u{2022} 0 s",
        ),
        (1, "mixed-report-league", "League of Legends \u{2022} Defeat \u{2022} 7-14 \u{2022} -21 LP"),
        (2, "mixed-report-unknown", "Recorded match"),
    ] {
        press(&mut rt, &format!("product-report-{row}"));
        receive(&mut rt, &worker, &peer, |wire| {
            assert_eq!(wire["command"], "account_match");
            assert_eq!(wire["payload"], json!({"accountId":A,"matchId":format!("reader-archive-{row}")}));
            records[2 - row].clone()
        });
        let report_tree = dump(&rt, scene);
        let summary = keyed(&report_tree, "product-report-summary").expect("authorized report summary");
        assert_eq!(summary["name"], expected);
        assert!(peer.requests.try_recv().is_err());
        press(&mut rt, "product-back");
        assert!(focussed(&rt.accessibility_json(), &format!("product-report-{row}")));
    }
    assert!(peer.requests.try_recv().is_err());
}

#[test]
fn product_surface_distinguishes_empty_missing_and_signed_out_without_leaking_badge() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::En);
    start(&mut rt, &worker, &peer, false);
    press(&mut rt, "product-account-0");
    receive(&mut rt, &worker, &peer, |_| archive_fixture(0));
    assert!(
        dump(&rt, "history-empty")
            .to_string()
            .contains("No recorded matches")
    );
    assert!(rt.state.take_job().is_none());
    assert!(peer.requests.try_recv().is_err());
    press(&mut rt, "product-back");
    press(&mut rt, "product-account-0");
    receive(&mut rt, &worker, &peer, |_| archive_fixture(2));
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "account_match");
        json!([archived("reader-archive-0")])
    });
    let failed = dump(&rt, "history-incomplete");
    assert!(failed.to_string().contains("History unavailable"));
    assert!(!failed.to_string().contains("Abyss"));
    assert!(rt.state.take_job().is_none());

    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::Ko);
    start(&mut rt, &worker, &peer, true);
    assert!(rt.find("product-locked").is_some());
    assert!(rt.find("product-account-0").is_none());
    press(&mut rt, "product-locked-check");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "locked_riot_status");
        assert_eq!(wire["payload"], json!({}));
        json!({"sessionState":"signed_out","runningGames":[],"account":{"riotId":"player-private-marker"}})
    });
    let signed_out = dump(&rt, "locked-signed-out-ko");
    assert!(
        signed_out
            .to_string()
            .contains("\u{b85c}\u{adf8}\u{c544}\u{c6c3}\u{b428}")
    );
    assert!(!signed_out.to_string().contains("player-private-marker"));
}

#[test]
fn product_surface_does_not_substitute_a_demo_when_startup_reply_is_malformed() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::En);
    press(&mut rt, "product-refresh");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "state");
        json!({"locked":"false","pinMode":"unlock","accounts":[owned(A)],
               "stateCanary":"never-render-the-malformed-response"})
    });
    let offline = dump(&rt, "malformed-startup-stays-offline");
    assert!(focussed(&offline, "product-heading"));
    assert!(keyed(&offline, "product-unavailable").is_some());
    assert!(keyed(&offline, "product-accounts").is_none());
    assert!(!offline.to_string().contains("never-render"));
    assert!(rt.state.take_job().is_none());
    assert!(peer.requests.try_recv().is_err(), "no automatic retries");

    start(&mut rt, &worker, &peer, false);
    press(&mut rt, "product-account-0");
    receive(&mut rt, &worker, &peer, |_| archive_fixture(1));
    receive(&mut rt, &worker, &peer, |wire| batch_response(wire, &[0]));
    press(&mut rt, "product-report-0");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["payload"]["matchId"], "reader-archive-0");
        Value::Null
    });
    let missing = dump(&rt, "report-valid-but-missing");
    assert!(keyed(&missing, "product-report-missing").is_some());
    assert!(keyed(&missing, "product-report-detail").is_none());
    assert!(rt.state.take_job().is_none());
    press(&mut rt, "product-back");
    assert!(focussed(
        &dump(&rt, "report-missing-return"),
        "product-report-0"
    ));
}

fn until_surface(rt: &mut Runtime<ReadSurface>, key: &str) {
    let end = std::time::Instant::now() + WAIT;
    while rt.find(key).is_none() {
        assert!(std::time::Instant::now() < end, "no native view for {key}");
        thread::sleep(Duration::from_millis(3));
        rt.step_headless(0.017);
    }
}

fn locked_runtime(worker: ProductWorker) -> Runtime<ReadSurface> {
    let app = crate::locked_product_host::locked_app(worker, Locale::Fr);
    let mut rt = app.headless_runtime(
        (1080., 680.),
        Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.step_headless(0.);
    rt
}

#[test]
fn product_locked_host_dispatches_only_with_an_explicit_action_and_releases_worker() {
    let (_, worker, peer) = pair();
    let mut rt = locked_runtime(worker);
    assert!(rt.find("product-unavailable").is_some());
    assert!(
        peer.requests.try_recv().is_err(),
        "binding the port must not read the vault"
    );
    press(&mut rt, "product-refresh");
    assert!(
        rt.state.take_job().is_none(),
        "bound surface owns the dispatch"
    );
    let wire = peer.take();
    assert_eq!(wire["command"], "state");
    assert_eq!(wire["payload"], json!({}));
    peer.send(json!({"id":wire["id"],"result":state(true, vec![], None, false)}));
    until_surface(&mut rt, "product-locked");
    assert!(rt.find("product-account-0").is_none());
    press(&mut rt, "product-locked-check");
    let read = peer.take();
    assert_eq!(read["command"], "locked_riot_status");
    assert_eq!(read["payload"], json!({}));
    peer.send(
        json!({"id":read["id"],"result":{"sessionState":"active","runningGames":[],
                  "account":{"riotId":"locked-badge-must-not-render"}}}),
    );
    until_surface(&mut rt, "product-locked-status");
    let tree = dump(&rt, "bound-host-locked-status");
    assert!(tree.to_string().contains("Client actif"));
    assert!(!tree.to_string().contains("locked-badge-must-not-render"));
    assert!(peer.requests.try_recv().is_err());
    drop(rt);
    assert!(matches!(
        peer.requests.recv_timeout(WAIT),
        Err(mpsc::RecvTimeoutError::Disconnected)
    ));
}

#[test]
fn product_locked_host_refuses_a_valid_unlocked_snapshot_without_issuing_elevated_reads() {
    let (_, worker, peer) = pair();
    let mut rt = locked_runtime(worker);
    press(&mut rt, "product-refresh");
    let wire = peer.take();
    assert_eq!(wire["command"], "state");
    peer.send(json!({"id":wire["id"],"result":state(false, vec![owned(A)], Some(A), false)}));
    until_surface(&mut rt, "product-unavailable");
    assert!(rt.find("product-accounts").is_none());
    assert!(rt.find("product-locked-check").is_none());
    assert!(rt.state.take_job().is_none());
    let refused = dump(&rt, "bound-host-unexpected-unlocked");
    assert!(!refused.to_string().contains(A));
    assert!(peer.requests.try_recv().is_err());

    // A verified, legitimate full reader can mint an activity ticket; even
    // that ticket cannot cross the separate locked transport boundary.
    let (gate, worker, peer) = pair();
    let opened = seed(
        &gate,
        &worker,
        &peer,
        state(false, vec![owned(A)], Some(A), false),
    );
    let ticket = gate.account_activity(&opened.receipt, 0).unwrap();
    let done = worker.run_locked_only(ticket);
    assert!(matches!(
        gate.complete(done),
        Some(Err(BridgeError::Remote(RemoteError::PermissionDenied)))
    ));
    assert!(
        peer.requests.try_recv().is_err(),
        "locked transport leaked an activity command"
    );
}

#[test]
fn product_locked_host_ignores_reply_after_scope_close_without_ui_thread_waiting() {
    let (_, worker, peer) = pair();
    let mut rt = locked_runtime(worker);
    press(&mut rt, "product-refresh");
    let wire = peer.take();
    peer.send(json!({"id":wire["id"],"result":state(true, vec![], None, false)}));
    until_surface(&mut rt, "product-locked-check");
    press(&mut rt, "product-locked-check");
    let read = peer.take();
    assert_eq!(read["command"], "locked_riot_status");
    rt.update(|s, _| s.set_private(true));
    rt.step_headless(0.017);
    until_surface(&mut rt, "product-private");
    // Sequence matters: the display must be gone before the remote read
    // resumes; cleanup cannot wait on a worker from the UI handler.
    drop(rt);
    peer.send(json!({"id":read["id"],"result":{"sessionState":"active","runningGames":[]}}));
    assert!(matches!(
        peer.requests.recv_timeout(WAIT),
        Err(mpsc::RecvTimeoutError::Disconnected)
    ));
}

#[test]
fn product_surface_reads_league_and_tft_without_raw_catalogue_or_hidden_values() {
    for game in ["League of Legends", "Teamfight Tactics"] {
        let (gate, worker, peer) = pair();
        let mut rt = new_runtime(gate, Locale::Fr);
        start(&mut rt, &worker, &peer, false);
        press(&mut rt, "product-account-0");
        receive(&mut rt, &worker, &peer, |_| archive_fixture(1));
        let detail = |wire: Value| {
            assert_eq!(wire["command"], "account_match");
            let mut d = archived("reader-archive-0");
            d["game"] = json!(game);
            d["roundTimeline"] = json!([{"won":true,"events":["plant"]}]);
            d["teams"] = json!([{
                "players":[{"riotId":"raw-name-marker","self":true,
                "stats":{"kills":0,"deaths":4,"gold":0,"minions":202,"level":9,"placement":2},
                "composition":{"setNumber":17,"units":[{"id":"raw-catalogue-marker","stars":2,"items":[]}],
                  "traits":[{"id":"raw-trait-marker","count":3,"tier":1}], "augments":["raw-augment-marker"]}}]
            }]);
            d
        };
        receive(&mut rt, &worker, &peer, |wire| {
            assert_eq!(wire["payload"]["matchIds"], json!(["reader-archive-0"]));
            json!([detail(wire)])
        });
        press(&mut rt, "product-report-0");
        receive(&mut rt, &worker, &peer, |wire| {
            assert_eq!(wire["payload"]["matchId"], json!("reader-archive-0"));
            detail(wire)
        });
        let tree = dump(&rt, "detailed-other-game").to_string();
        for marker in [
            "raw-name-marker",
            "raw-catalogue-marker",
            "raw-trait-marker",
            "raw-augment-marker",
            "Pose du spike",
        ] {
            assert!(!tree.contains(marker), "unexpected {marker}");
        }
        assert!(rt.find("product-timeline-toggle").is_none());
        for value in if game == "League of Legends" {
            ["K/D/A 0/4/-", "202", "Niveau"]
        } else {
            ["Plateau final", "Objets 0", "Place"]
        } {
            assert!(tree.contains(value), "{game}: missing {value} in {tree}");
        }
        rt.update(|s, _| s.revoked());
        rt.step_headless(0.017);
        assert!(rt.find("product-report-detail").is_none());
    }
}

#[test]
fn product_surface_launch_notice_deduplicates_and_expires_without_commands() {
    use crate::product_game_launch_toast::KEY;
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::Fr);
    let refresh = |rt: &mut Runtime<ReadSurface>, phase: &str| {
        press(rt, "product-refresh");
        receive(rt, &worker, &peer, |wire| {
            assert_eq!(wire["command"], "state");
            let mut reply = state(false, vec![owned(A)], Some(A), false);
            reply["gameLaunchPending"] = json!(phase == "waiting");
            reply["gameLaunchUpdate"] =
                json!({"game":"VALORANT","phase":phase,"debug":"never-visible"});
            reply
        });
    };
    refresh(&mut rt, "waiting");
    let toast = keyed(&rt.accessibility_json(), KEY).unwrap().to_string();
    assert!(toast.contains("VALORANT") && toast.contains("status"));
    assert!(!toast.contains("never-visible"));
    assert!(rt.state.take_job().is_none());
    for _ in 0..59 {
        rt.step_headless(0.1);
    }
    assert!(rt.find(KEY).is_some());
    for _ in 0..3 {
        rt.step_headless(0.1);
    }
    assert!(rt.find(KEY).is_none());
    refresh(&mut rt, "waiting");
    assert!(rt.find(KEY).is_none(), "same ACK is not announced again");
    refresh(&mut rt, "failed");
    assert!(
        keyed(&rt.accessibility_json(), KEY)
            .unwrap()
            .to_string()
            .contains("alert")
    );
    rt.update(|s, _| s.set_private(true));
    rt.step_headless(0.017);
    assert!(rt.find(KEY).is_none());
    assert!(peer.requests.try_recv().is_err());
}

#[test]
fn product_surface_badges_keep_roster_order_and_add_no_authentication_action() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::Fr);
    press(&mut rt, "product-refresh");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "state");
        let mut a = owned(A);
        let mut b = owned(B);
        a["connected"] = json!(true);
        b["connected"] = json!(false);
        b["localOnly"] = json!(true);
        b["canConnectQr"] = json!(false);
        state(false, vec![a, b], Some(A), false)
    });
    let tree = rt.accessibility_json();
    let first = keyed(&tree, "product-account-0").unwrap().to_string();
    let second = keyed(&tree, "product-account-1").unwrap().to_string();
    assert!(first.contains("Session r\u{e9}utilisable") && !first.contains("Compte local"));
    assert!(second.contains("Compte local") && !second.contains("Session r\u{e9}utilisable"));
    assert!(!tree.to_string().contains(A) && !tree.to_string().contains(B));
    assert!(rt.state.take_job().is_none());
    rt.update(|s, _| s.set_private(true));
    rt.step_headless(0.017);
    assert!(rt.find("product-account-0").is_none());
    assert!(rt.find("product-account-1").is_none());
    assert!(peer.requests.try_recv().is_err());
}

#[test]
fn explicit_vault_lock_hides_inflight_history_before_ack_and_preserves_focus() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::Fr);
    assert!(rt.find("product-lock-vault").is_none());
    start(&mut rt, &worker, &peer, false);
    press(&mut rt, "product-account-0");
    let late = response(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "account_activity");
        archive_fixture(9)
    });
    press(&mut rt, "product-lock-vault");
    assert!(rt.find("product-lock-pending").is_some());
    assert!(rt.find("product-locked").is_none());
    assert!(rt.find("product-history").is_none());
    assert!(rt.find("product-accounts").is_none());
    assert!(focussed(&rt.accessibility_json(), "product-heading"));
    finish(&mut rt, late, false);
    assert!(rt.find("product-lock-pending").is_some());
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "lock");
        assert_eq!(wire["payload"], json!({}));
        confirmed_lock()
    });
    let locked = dump(&rt, "vault-lock-confirmed");
    assert!(focussed(&locked, "product-heading"));
    assert!(rt.find("product-locked").is_some());
    assert!(rt.find("product-locked-check").is_some());
    assert!(rt.find("product-lock-vault").is_none());
    assert!(rt.find("product-history").is_none());
    assert!(peer.requests.try_recv().is_err());
}

#[test]
fn remote_lock_failure_is_never_reported_as_success_and_cannot_reconnect() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::Fr);
    start(&mut rt, &worker, &peer, false);
    press(&mut rt, "product-lock-vault");
    let job = rt.state.take_job().unwrap();
    let failed = thread::scope(|ctx| {
        let pending = ctx.spawn(|| job.run(&worker));
        let wire = peer.take();
        assert_eq!(wire["command"], "lock");
        peer.send(json!({"id":wire["id"],"error":"private marker","errorType":"PermissionError"}));
        pending.join().unwrap()
    });
    finish(&mut rt, failed, true);
    let status = dump(&rt, "vault-lock-unconfirmed");
    assert!(status.to_string().contains("Verrouillage non confirm"));
    assert!(!status.to_string().contains("private marker"));
    assert!(rt.find("product-locked").is_none());
    assert!(rt.find("product-refresh").is_none());
    assert!(rt.find("product-lock-vault").is_none());
    assert!(rt.find("product-account-0").is_none());
    rt.update(|s, _| s.set_private(true));
    rt.update(|s, _| s.set_private(false));
    rt.step_headless(0.017);
    assert!(rt.find("product-lock-unconfirmed").is_some());
    assert!(rt.state.take_job().is_none());
    assert!(peer.requests.try_recv().is_err());
}

fn state_motion(value: Option<Value>) -> Value {
    let mut reply = state(false, vec![owned(A)], Some(A), false);
    if let Some(value) = value {
        reply["settings"]["reduceMotion"] = value;
    }
    reply
}

#[test]
fn product_setting_changes_only_after_ack_and_never_disables_os_motion_preference() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::Fr);
    press(&mut rt, "product-refresh");
    receive(&mut rt, &worker, &peer, |_| {
        state_motion(Some(json!(false)))
    });
    assert!(!rt.reduced_motion());
    press(&mut rt, "product-settings");
    assert!(focussed(
        &rt.accessibility_json(),
        "product-settings-heading"
    ));
    assert!(rt.find("product-account-0").is_none());
    press(&mut rt, "product-settings-appearance");
    press(&mut rt, "product-reduce-motion");
    assert!(rt.find("product-motion-pending").is_some());
    assert!(
        !rt.reduced_motion(),
        "a local click is not an authoritative ACK"
    );
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "settings");
        assert_eq!(wire["payload"], json!({"reduceMotion":true}));
        state_motion(Some(json!(true)))
    });
    let enabled = dump(&rt, "product-motion-enabled");
    assert_eq!(
        keyed(&enabled, "product-reduce-motion").unwrap()["role"],
        "switch"
    );
    assert!(rt.reduced_motion());
    assert!(rt.find("product-motion-pending").is_none());
    rt.set_system_reduced_motion(true);
    press(&mut rt, "product-reduce-motion");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "settings");
        assert_eq!(wire["payload"], json!({"reduceMotion":false}));
        state_motion(Some(json!(false)))
    });
    assert!(
        rt.reduced_motion(),
        "explicit profile false cannot override OS true"
    );
    rt.set_system_reduced_motion(false);
    rt.step_headless(0.017);
    assert!(!rt.reduced_motion());
    press(&mut rt, "product-back");
    assert!(focussed(&rt.accessibility_json(), "product-settings"));
    assert!(peer.requests.try_recv().is_err());
}

#[test]
fn product_settings_legacy_or_failed_ack_never_show_a_write_as_success() {
    for old in [None, Some(Value::Null), Some(json!("invalid"))] {
        let (gate, worker, peer) = pair();
        let mut rt = new_runtime(gate, Locale::Fr);
        press(&mut rt, "product-refresh");
        receive(&mut rt, &worker, &peer, |_| state_motion(old));
        press(&mut rt, "product-settings");
        press(&mut rt, "product-settings-appearance");
        assert!(rt.find("product-motion-unsupported").is_some());
        assert!(rt.find("product-reduce-motion").is_none());
        assert!(rt.state.take_job().is_none());
        assert!(peer.requests.try_recv().is_err());
    }
    for wrong in [state_motion(Some(json!(false))), {
        let mut swap = state_motion(Some(json!(true)));
        swap["accounts"] = json!([owned(B)]);
        swap["activeAccountId"] = json!(B);
        swap
    }] {
        let (gate, worker, peer) = pair();
        let mut rt = new_runtime(gate, Locale::Fr);
        press(&mut rt, "product-refresh");
        receive(&mut rt, &worker, &peer, |_| {
            state_motion(Some(json!(false)))
        });
        press(&mut rt, "product-settings");
        press(&mut rt, "product-settings-appearance");
        press(&mut rt, "product-reduce-motion");
        receive(&mut rt, &worker, &peer, |wire| {
            assert_eq!(wire["payload"], json!({"reduceMotion":true}));
            wrong
        });
        assert!(rt.find("product-motion-unconfirmed").is_some());
        assert!(rt.find("product-settings-content").is_none());
        assert!(!rt.reduced_motion());
        assert!(peer.requests.try_recv().is_err());
    }
}

#[test]
fn explicit_lock_revokes_a_pending_preferences_completion() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::Fr);
    press(&mut rt, "product-refresh");
    receive(&mut rt, &worker, &peer, |_| {
        state_motion(Some(json!(false)))
    });
    press(&mut rt, "product-settings");
    press(&mut rt, "product-settings-appearance");
    press(&mut rt, "product-reduce-motion");
    let late = response(&mut rt, &worker, &peer, |_| state_motion(Some(json!(true))));
    press(&mut rt, "product-lock-vault");
    assert!(rt.find("product-lock-pending").is_some());
    finish(&mut rt, late, false);
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "lock");
        confirmed_lock()
    });
    assert!(!rt.reduced_motion() && rt.find("product-locked").is_some());
    assert!(rt.find("product-settings-content").is_none());
    assert!(peer.requests.try_recv().is_err());
}

#[test]
fn product_locked_host_quit_waits_for_owned_worker_and_closes_admission() {
    let (_, worker, peer) = pair();
    let mut rt = locked_runtime(worker);
    press(&mut rt, "product-refresh");
    let wire = peer.take();
    // Real Rune interactive quit callback: the service is awaiting its reply,
    // the UI remains responsive, and the cleanup token must stay outstanding.
    rt.request_quit(rune::QuitReason::User);
    assert_eq!(rt.quit_cleanup_status(), rune::QuitCleanupStatus::Waiting);
    assert!(rt.state.take_job().is_none());
    rt.request_quit(rune::QuitReason::User);
    assert_eq!(rt.quit_cleanup_status(), rune::QuitCleanupStatus::Waiting);
    assert!(!peer.aborted.load(std::sync::atomic::Ordering::SeqCst));
    peer.send(json!({"id":wire["id"],"result":state(true, vec![], None, false)}));
    let end = std::time::Instant::now() + WAIT;
    while rt.quit_cleanup_status() == rune::QuitCleanupStatus::Waiting {
        assert!(std::time::Instant::now() < end, "dispatcher was not joined");
        thread::sleep(Duration::from_millis(5));
        rt.step_headless(0.017);
    }
    assert_eq!(rt.quit_cleanup_status(), rune::QuitCleanupStatus::Completed);
    assert!(peer.aborted.load(std::sync::atomic::Ordering::SeqCst));
    assert!(matches!(peer.requests.recv_timeout(WAIT), Err(mpsc::RecvTimeoutError::Disconnected)));
}
#[path = "product_settings_view_tests.rs"]
mod settings_view_tests;

#[path = "product_workspace_view_tests.rs"]
mod workspace_view_tests;

#[path = "product_release_notes_tests.rs"]
mod release_notes_tests;

#[path = "product_locked_view_tests.rs"]
mod locked_view_tests;
#[cfg(feature = "daily")]
#[path = "daily_workspace_tests.rs"]
mod daily_workspace_tests;

#[test]
fn product_recovery_uses_protected_chrome_and_real_quit_shell_only() {
    let (gate,worker,peer)=pair();
    let mut rt=new_runtime(gate,Locale::Fr);
    assert!(rt.find("product-recovery-page").is_some());
    assert!(rt.find("product-recovery-emblem").is_some());
    assert!(rt.find("product-language-selector").is_some());
    assert!(rt.find("product-refresh").is_some());
    assert!(rt.find("product-recovery-quit").is_some());
    assert!(rt.state.take_job().is_none());
    assert!(peer.requests.try_recv().is_err());
    press(&mut rt,"product-refresh");
    assert!(rt.find("product-recovery-page").is_some());
    assert!(rt.find("product-loading").is_some());
    assert!(rt.find("product-refresh").is_none());
    assert!(rt.find("product-recovery-quit").is_none());
    receive(&mut rt,&worker,&peer,|_|json!({"invalid":"fixture"}));
    assert!(rt.find("product-unavailable").is_some());
    assert!(rt.find("product-account-0").is_none());
    assert!(rt.state.take_job().is_none());
    assert!(peer.requests.try_recv().is_err());
    rt.update(|s,tx| { let _=s.startup_failed(tx); });
    rt.step_headless(0.017);
    assert!(rt.find("product-startup-error").is_some());
    assert!(rt.find("product-refresh").is_none());
    assert!(rt.find("product-workspace-nav").is_none());
    assert!(rt.find("product-unlock-pin").is_none());
    assert!(rt.take_shell_request().is_none());
    press(&mut rt,"product-recovery-quit");
    assert_eq!(rt.take_shell_request(),Some(rune::Shell::Quit));
    assert!(rt.state.take_job().is_none());
    assert!(peer.requests.try_recv().is_err());
}

#[cfg(feature = "dev-vault")]
#[test]
fn add_account_uses_the_recognized_client_even_without_a_saved_session() {
    for (session, recognized, direct) in [
        ("active", true, true),
        ("active", false, false),
        ("signed_out", false, true),
        ("unavailable", false, false),
    ] {
        let (gate, worker, peer) = pair();
        let mut rt = new_runtime(ProductGate::default(), Locale::Fr);
        rt.state = ReadSurface::new(Reader::dev_read_only(gate), Locale::Fr);
        rt.step_headless(0.);
        let mut local = owned(A);
        local["localOnly"] = json!(true);
        let rows = if recognized { vec![local] } else { vec![] };
        let mut snapshot = state(false, rows, recognized.then_some(A), false);
        snapshot["riotClient"] = json!({"sessionState": session});
        press(&mut rt, "product-refresh");
        receive(&mut rt, &worker, &peer, |_| snapshot.clone());
        press(&mut rt, "dev-add");
        assert_eq!(rt.find("dev-local").is_none(), direct, "{session}");
        assert_eq!(rt.find("dev-browser").is_none(), direct, "{session}");
        if !direct {
            assert!(rt.state.take_job().is_none());
            press(&mut rt, "dev-browser");
        }
        receive(&mut rt, &worker, &peer, |wire| {
            assert_eq!(wire["command"], "add_account");
            assert_eq!(wire["payload"], json!({"source":"browser"}));
            snapshot
        });
    }
}

#[cfg(feature="dev-vault")]
#[test]
fn profile_editor_keeps_drafts_through_picker_failure_and_cancel() {
    use rune::{Key, KeyEvent};
    #[path = "../qa/shared_watchlist_capture.rs"]
    mod capture;
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(ProductGate::default(), Locale::En);
    rt.state = ReadSurface::new(Reader::dev_read_only(gate), Locale::En);
    rt.step_headless(0.);
    let fixture = || {
        let account = json!({
            "id": A, "owned": true, "riotId": "Lumi#LUX", "hasTotp": true,
            "accountIcon": {"game":"League of Legends","characterId":"Ahri"},
            "ranks": [
                {"game":"League of Legends","tier":"emerald","division":"IV"},
                {"game":"VALORANT","tier":"diamond","division":"II"}
            ],
        });
        let mut v = state(false, vec![account], None, false);
        v["accountCollections"] = json!({
            "items":[
                {"id":"00000000000000000000000000000001","name":"Ranked","icon":"trophy"},
                {"id":"00000000000000000000000000000002","name":"Duo","icon":"duo"},
                {"id":"00000000000000000000000000000003","name":"Smurfs","icon":"folder"}
            ],
            "memberships":[["00000000000000000000000000000001","00000000000000000000000000000002"]]
        });
        v
    };
    press(&mut rt, "product-refresh");
    receive(&mut rt, &worker, &peer, |_| fixture());
    press(&mut rt, "dev-manage-0");
    let tree = rt.accessibility_json();
    assert_eq!(keyed(&tree, "account-editor").unwrap()["name"], "Edit profile");
    assert_eq!(keyed(&tree, "dev-avatar").unwrap()["name"], "Choose game portrait");
    let (px, _) = rt.find("dev-avatar").unwrap();
    let (fx, _) = rt.find("dev-alias").unwrap();
    assert!(fx > px + 100.);
    capture::capture_in(&mut rt, "product-reader-root", "profile.rgba", "PEAKS_PROFILE_CAPTURE");
    press(&mut rt, "collection-edit-0");
    press(&mut rt, "collection-icon-val");
    capture::capture_in(&mut rt, "product-reader-root", "profile-icons.rgba", "PEAKS_PROFILE_CAPTURE");
    press(&mut rt, "collection-done");
    press(&mut rt, "collection-check-2");
    assert!(rt.accessibility_action("dev-alias", rune::rune_a11y::Action::Focus, None));
    rt.step_headless(0.017);
    rt.key(KeyEvent::from(Key::Text("Orbit".into())));
    rt.step_headless(0.017);
    press(&mut rt, "dev-fav-1");
    press(&mut rt, "dev-avatar");
    capture::capture_in(&mut rt, "product-reader-root", "picker.rgba", "PEAKS_PROFILE_CAPTURE");
    assert!(rt.find("dev-icon-filter").is_some());
    rt.key(KeyEvent::from(Key::Escape));
    rt.step_headless(0.017);
    assert!(rt.find("dev-alias").is_some());
    press(&mut rt, "dev-avatar");
    press(&mut rt, "dev-auto");
    press(&mut rt, "daily-remove");
    assert!(rt.find("edit-resume").is_some());
    assert!(rt.find("daily-remove-confirm").is_none());
    press(&mut rt, "edit-resume");
    for status in ["invalid", "saved"] {
        press(&mut rt, "dev-save");
        assert!(rt.find("account-editor").is_some());
        receive(&mut rt, &worker, &peer, |request| {
            assert_eq!(request["command"], "set_account_icon");
            let payload = &request["payload"];
            assert_eq!(payload["accountId"], A);
            assert_eq!(payload["nickname"], "Orbit");
            assert_eq!(payload["favoriteGame"], "VALORANT");
            assert_eq!(payload.get("icon"), Some(&Value::Null));
            assert_eq!(payload["accountCollections"]["update"][0]["icon"], "val");
            assert_eq!(payload["accountCollections"]["memberships"], json!([
                "00000000000000000000000000000001", "00000000000000000000000000000002",
                "00000000000000000000000000000003"
            ]));
            let mut v = fixture();
            v["devStatus"] = json!(status);
            if status == "saved" {
                v["accounts"][0]["nickname"] = json!("Orbit");
                v["accountCollections"]["items"][0]["icon"] = json!("val");
                v["accountCollections"]["memberships"][0] = payload["accountCollections"]["memberships"].clone();
            }
            v
        });
        assert_eq!(rt.find("profile-save-error").is_some(), status == "invalid");
    }
    assert!(rt.find("account-editor").is_none());
    press(&mut rt, "dev-manage-0");
    press(&mut rt, "dev-fav-4");
    press(&mut rt, "dev-cancel");
    assert!(rt.find("account-editor").is_none());
    assert!(rt.state.take_job().is_none());
}

#[cfg(feature="dev-vault")]
#[test]
fn dev_workspace_routes_account_actions_and_live_refresh() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(ProductGate::default(), Locale::Fr);
    rt.state=ReadSurface::new(Reader::dev_read_only(gate),Locale::Fr);
    rt.step_headless(0.);
    start(&mut rt,&worker,&peer,false);
    let send=|rt:&mut Runtime<ReadSurface>,cmd:&str|{
        receive(rt,&worker,&peer,|wire|{
            assert_eq!(wire["command"],cmd);
            if matches!(cmd,"set_account_icon"|"launch_favorite_game"|"import_session"){
                assert_eq!(wire["payload"]["accountId"],A);
            }
            if cmd=="set_account_icon" {
                assert_eq!(wire["payload"]["favoriteGame"],"Teamfight Tactics");
                assert_eq!(wire["payload"]["icon"],json!({"game":"VALORANT","characterId":"@equipped"}));
                let mut saved=state(false,vec![owned(A)],Some(A),false);
                saved["devStatus"]=json!("saved");
                return saved;
            }
            if cmd=="launch_favorite_game" {assert_eq!(wire["payload"]["game"],"VALORANT");}
            state(false,vec![owned(A)],Some(A),false)
        });
    };
    press(&mut rt, "dev-add");
    assert!(rt.find("dev-local").is_none() && rt.find("dev-browser").is_none());
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "add_account");
        assert_eq!(wire["payload"], json!({"source":"browser"}));
        // A different client account is now active and has not been recognized.
        let mut next = state(false, vec![owned(A)], None, false);
        next["riotClient"] = json!({"sessionState":"active"});
        next
    });
    press(&mut rt, "dev-add");
    assert!(rt.find("dev-browser").is_some());
    press(&mut rt, "dev-local");
    receive(&mut rt,&worker,&peer,|wire|{
        assert_eq!(wire["command"],"add_account");
        assert_eq!(wire["payload"],json!({"source":"local_client"}));
        let mut account=owned(A);
        account["equippedIcons"]=json!({"valorant":"006e03e5-4fdb-c400-4c5b-5f815980f403"});
        state(false,vec![account],Some(A),false)
    });
    press(&mut rt,"dev-manage-0");press(&mut rt,"dev-fav-3");
    press(&mut rt,"dev-avatar");
    #[path="../qa/shared_watchlist_capture.rs"]
    mod capture;
    if std::env::var_os("PEAKS_HISTORY_CAPTURE").is_some(){
        for _ in 0..25{std::thread::sleep(std::time::Duration::from_millis(10));rt.step_headless(0.017);}
        capture::capture_in(&mut rt,"product-reader-root","daily-picker.rgba","PEAKS_HISTORY_CAPTURE");
    }
    press(&mut rt,"dev-equipped-val");
    press(&mut rt,"dev-save");send(&mut rt,"set_account_icon");
    press(&mut rt,"dev-manage-0");press(&mut rt,"dev-web");press(&mut rt,"dev-browser");send(&mut rt,"import_session");
    press(&mut rt,"dev-manage-0");press(&mut rt,"dev-web");press(&mut rt,"dev-local");
    receive(&mut rt,&worker,&peer,|wire|{
        assert_eq!(wire["command"],"add_account");
        assert_eq!(wire["payload"],json!({"source":"local_client","accountId":A}));
        state(false,vec![owned(A)],Some(A),false)
    });
    press(&mut rt,"dev-connect-0");press(&mut rt,"dev-play-VALORANT");send(&mut rt,"launch_favorite_game");
    press(&mut rt,"product-settings");press(&mut rt,"product-settings-games");
    press(&mut rt,"dev-mode-ask");send(&mut rt,"settings");
    press(&mut rt,"dev-default-LoL");send(&mut rt,"settings");
    press(&mut rt,"product-live-entry");
    rt.state.poll_dev();send(&mut rt,"activity");
    assert!(rt.find("product-live").is_some());
}

#[cfg(feature="daily")]
#[test]
fn daily_pin_setup_account_mfa_and_rotation() {
    use rune::{Key, KeyEvent};
    let gate = ProductGate::fixture_unlock(Duration::from_secs(8));
    gate.0.lock().unwrap().setup_permit = true;
    let (gate, worker, peer) = pair_with_host(gate);
    let mut rt = new_runtime(ProductGate::default(), Locale::Fr);
    rt.state = ReadSurface::new(Reader::dev_read_only(gate), Locale::Fr);
    rt.step_headless(0.);
    let locked = |mode: &str| {
        let mut reply = state(true, vec![], None, false);
        reply["hasPasscode"] = json!(mode != "create");
        reply["pinMode"] = json!(mode);
        reply
    };
    let enter = |rt: &mut Runtime<ReadSurface>, reply: Value| {
        assert!(rt.find("product-unlock-pin").is_some());
        assert!(rt.find("product-accounts").is_none());
        for digit in "7416".chars() {
            rt.key(KeyEvent::from(Key::Text(digit.to_string())));
            rt.step_headless(0.017);
        }
        receive(rt, &worker, &peer, |req| {
            assert_eq!(req["command"], "pin");
            reply
        });
    };
    press(&mut rt, "product-refresh");
    receive(&mut rt, &worker, &peer, |_| locked("create"));
    enter(&mut rt, locked("confirm"));
    enter(&mut rt, state(false, vec![owned(A)], Some(A), false));
    press(&mut rt, "dev-manage-0");
    press(&mut rt, "daily-mfa");
    assert!(rt.state.take_job().is_none());
    press(&mut rt, "daily-mfa-confirm");
    receive(&mut rt, &worker, &peer, |req| {
        assert_eq!(req["command"], "enable_riot_mfa");
        assert_eq!(req["payload"], json!({"accountId":A}));
        state(false, vec![owned(A)], Some(A), false)
    });
    press(&mut rt, "dev-account-menu");
    press(&mut rt, "daily-change-pin");
    receive(&mut rt, &worker, &peer, |req| {
        assert_eq!(req["command"], "change_pin");
        locked("create")
    });
    enter(&mut rt, locked("confirm"));
    let mut current = locked("unlock");
    current["devStatus"] = json!("current_pin");
    enter(&mut rt, current);
    assert!(rt.find("product-unlock-rejected").is_none());
    enter(&mut rt, state(false, vec![owned(A)], Some(A), false));
    rt.update(|s,tx| {
        assert!(!s.focus_daily(false,tx));
        assert!(!s.auto_lock_daily(tx));
        assert!(!s.focus_daily(true,tx));
    });
    assert!(rt.find("product-account-0").is_some());
    assert!(rt.state.take_job().is_none());
    press(&mut rt,"dev-account-menu");
    press(&mut rt,"product-lock-vault");
    receive(&mut rt,&worker,&peer,|req| {
        assert_eq!(req["command"],"lock");
        confirmed_lock()
    });
    assert!(rt.find("product-unlock-pin").is_some());
}

#[cfg(feature="daily")]
#[test]
fn daily_settings_account_confirmation_and_automatic_recap(){
    let (gate,worker,peer)=pair();
    let mut rt=new_runtime(ProductGate::default(),Locale::Fr);
    rt.state=ReadSurface::new(Reader::dev_read_only(gate),Locale::Fr);
    rt.step_headless(0.);
    let daily=||{
        let mut v=state(false,vec![owned(A)],Some(A),false);
        v["desktop"]=json!({"minimizeOnClose":true,"shareDiscord":false,"startMinimized":true});
        v
    };
    press(&mut rt,"product-refresh");
    receive(&mut rt,&worker,&peer,|_|daily());
    press(&mut rt,"dev-manage-0");
    press(&mut rt,"daily-remove");
    assert!(rt.state.take_job().is_none());
    press(&mut rt,"daily-remove-cancel");
    press(&mut rt,"dev-manage-0");
    press(&mut rt,"daily-manage-riot");
    receive(&mut rt,&worker,&peer,|wire|{
        assert_eq!(wire["command"],"open_riot_account");
        assert_eq!(wire["payload"]["accountId"],A);
        daily()
    });
    press(&mut rt,"dev-manage-0");
    press(&mut rt,"daily-remove");
    press(&mut rt,"daily-remove-confirm");
    receive(&mut rt,&worker,&peer,|wire|{
        assert_eq!(wire["command"],"remove_account");
        assert_eq!(wire["payload"]["accountId"],A);
        daily()
    });
    press(&mut rt,"product-settings");
    press(&mut rt,"product-settings-startup");
    #[path="../qa/shared_watchlist_capture.rs"]
    mod capture;
    if std::env::var_os("PEAKS_HISTORY_CAPTURE").is_some(){
        capture::capture_in(&mut rt,"product-reader-root","startup.rgba","PEAKS_HISTORY_CAPTURE");
    }
    press(&mut rt,"product-settings-close");
    receive(&mut rt,&worker,&peer,|wire|{
        assert_eq!(wire["command"],"settings");
        assert_eq!(wire["payload"],json!({"minimizeOnClose":false}));
        daily()
    });
    press(&mut rt,"product-settings-riot");
    assert!(rt.find("daily-api-key").is_some());
    assert!(rt.accessibility_action("daily-api-key",rune::rune_a11y::Action::Focus,None));
    rt.step_headless(0.017);
    rt.key(rune::KeyEvent::from(rune::Key::Text("synthetic".into())));
    rt.step_headless(0.017);
    assert!(!rt.accessibility_json().to_string().contains("synthetic"));
    press(&mut rt,"daily-api-save");
    receive(&mut rt,&worker,&peer,|wire|{
        assert_eq!(wire["command"],"api_key");
        assert_eq!(wire["payload"],json!({"key":"synthetic"}));
        daily()
    });

    press(&mut rt,"product-back");
    rt.state.poll_dev();
    receive(&mut rt,&worker,&peer,|wire|{
        assert_eq!(wire["command"],"activity");
        let mut v=daily();
        v["dailyReview"]=archived("reader-archive-0");
        v
    });
    assert!(rt.find("product-recap-overlay").is_some());
    press(&mut rt,"product-recap-full-report");
    assert!(rt.find("product-recap-overlay").is_none());
    press(&mut rt,"product-back");
    assert!(rt.find("product-accounts").is_some());
}

#[cfg(feature="daily")]
#[test]
fn daily_recent_handles_are_checked_and_live_is_owner_bound(){
    let (gate,worker,peer)=pair();
    let mut rt=new_runtime(ProductGate::default(),Locale::Fr);
    rt.state=ReadSurface::new(Reader::dev_read_only(gate),Locale::Fr);
    rt.step_headless(0.);
    let token="b".repeat(32);
    let reply=||{
        let mut v=state(false,vec![owned(A)],Some(A),false);
        v["desktop"]=json!({});
        v["dailyShortcuts"]=json!([{"token":token,"index":0,"label":"Test#EUW"}]);
        v["gameDetected"]=json!(true);
        v["currentMatch"]=json!({"accountId":A,"game":"VALORANT","phase":"pregame","partySize":3});
        v
    };
    press(&mut rt,"product-refresh");
    receive(&mut rt,&worker,&peer,|_|reply());
    assert!(!rt.state.connect_recent("stale"));
    assert!(rt.state.connect_recent(&token));
    receive(&mut rt,&worker,&peer,|wire|{
        assert_eq!(wire["command"],"connect_riot_client");
        assert_eq!(wire["payload"]["accountId"],A);
        reply()
    });
    press(&mut rt,"product-live-entry");
    assert!(rt.find("daily-lobby").is_some());
    press(&mut rt,"product-nav-accounts");
    assert!(rt.find("product-accounts").is_some());
    rt.state.poll_dev();
    receive(&mut rt,&worker,&peer,|_|{
        let mut v=reply();
        v["dailyOpenLive"]=json!(true);
        v["currentMatch"]=json!({"game":"VALORANT","accountId":A,"phase":"live","freeForAll":true,
        "teams":[{"players":[{"self":true,"agent":"Jett","dailyName":"Visible#EUW"},{"hidden":true,"dailyName":"Private#EUW"}]}]});
        v
    });
    assert!(rt.find("product-live-player-1").is_some());
    let tree=rt.accessibility_json().to_string();
    assert!(tree.contains("Visible#EUW") && tree.contains("Jett") && !tree.contains("Private#EUW"));
}

#[cfg(feature="daily")]
#[test]
fn daily_history_scroll_keeps_reports_across_hundreds(){
    let (gate,worker,peer)=pair();
    let mut rt=new_runtime(ProductGate::default(),Locale::Fr);
    rt.state=ReadSurface::new(Reader::dev_read_only(gate),Locale::Fr);
    rt.step_headless(0.);
    start(&mut rt,&worker,&peer,false);
    press(&mut rt,"product-account-0");
    receive(&mut rt,&worker,&peer,|_|{
        let mut v=archive_fixture(210);
        v["matchBatchSize"]=json!(40);
        for row in v["matches"].as_array_mut().unwrap(){
            row["game"]=json!("VALORANT");row["delta"]=json!("14");row["result"]=json!("win");
            row["durationSeconds"]=json!(1850);
        }
        v
    });
    let mut offset=0;
    for size in [100,100,10]{
        let end=offset+size;
        while offset<end{
            receive(&mut rt,&worker,&peer,|wire|{
                let ids=wire["payload"]["matchIds"].as_array().unwrap();
                assert_eq!(ids.len(),40.min(end-offset));
                Value::Array(ids.iter().map(|id|{
                    assert_eq!(id,&json!(format!("reader-archive-{offset}")));
                    let mut data=archived("reader-archive-0");
                    data["id"]=id.clone();
                    data["map"]=json!(MAPS[offset%5]);
                    data["durationSeconds"]=json!(1850+offset*7);
                    data["playedAtTimestamp"]=json!(1780000000000u64-offset as u64*2600000);
                    let who=&mut data["teams"][0]["players"][0];
                    who["stats"]["performanceScore"]=json!(300+offset%125);
                    who["stats"]["headshots"]=json!(10);
                    who["stats"]["bodyshots"]=json!(19);
                    who["stats"]["legshots"]=json!(1);
                    who["agent"]=json!(["Jett","Raze","Waylay","Omen","Clove"][offset%5]);
                    if offset%2==1{data["result"]=json!("Defeat");data["delta"]=json!("-18 RR");data["score"]=json!("8-13");}
                    offset+=1;
                    data
                }).collect())
            });
        }
        for _ in 0..8{rt.step_headless(0.017);}
        assert!(rt.find("product-history-next").is_none());
        let tree=rt.accessibility_json();
        assert!(keyed(&tree,"product-history-summary-count").unwrap().to_string().contains("210"));
        assert!(!tree.to_string().contains("ACS"));
        if end==100{
            assert!(rt.find("product-report-0").is_some());
            assert!(rt.find("product-report-100").is_none());
            if std::env::var_os("PEAKS_HISTORY_CAPTURE").is_some(){
                #[path="../qa/shared_watchlist_capture.rs"]
                mod capture;
                for _ in 0..30{thread::sleep(Duration::from_millis(8));rt.step_headless(0.017);}
                capture::capture_in(&mut rt,"product-history","daily-val.rgba","PEAKS_HISTORY_CAPTURE");
            }
        }
        rt.update(|_,tx|tx.scroll_to_instant("product-history",0.,100000.));
        for _ in 0..10{rt.step_headless(0.017);}
        assert!(rt.find(&format!("product-report-{}",end-1)).is_some(),"tail {end}");
    }
    assert!(rt.state.take_job().is_none());
    rt.update(|_,tx|tx.scroll_to_instant("product-history",0.,0.));
    for _ in 0..8{rt.step_headless(0.017);}
    press(&mut rt,"product-report-0");
    receive(&mut rt,&worker,&peer,|wire|{
        assert_eq!(wire["payload"]["matchId"],"reader-archive-0");
        archived("reader-archive-0")
    });
}

#[cfg(feature="daily")]
#[test]
fn daily_filters_use_full_selection_and_real_scores(){
    let (gate,worker,peer)=pair();
    let mut rt=new_runtime(ProductGate::default(),Locale::Fr);
    rt.state=ReadSurface::new(Reader::dev_read_only(gate),Locale::Fr);
    rt.set_viewport((1900.,900.),1.);
    rt.step_headless(0.);
    press(&mut rt,"product-refresh");
    receive(&mut rt,&worker,&peer,|_|{
        let mut card=owned(A);
        card["ranks"]=json!([{"game":"VALORANT","tier":"ascendant","division":"II","rating":23},{"game":"League of Legends","tier":"diamond","division":"III","rating":57}]);
        state(false,vec![card],Some(A),false)
    });
    press(&mut rt,"product-account-0");
    let entries:Vec<_>=(0..12).map(|i|{
        let val=i<8;
        let mut m=archived("reader-archive-0");
        m["id"]=json!(format!("reader-archive-{i}"));
        m["playedAtTimestamp"]=json!(1780000000000u64-i as u64*3400000);
        m["durationSeconds"]=json!(1865+i*43);
        m["game"]=json!(if val{"VALORANT"}else{"League of Legends"});
        m["result"]=json!(if i%3==0{"Defeat"}else{"Win"});
        m["score"]=if val{json!(if i%3==0{"9-13"}else{"13-5"})}else{Value::Null};
        m["map"]=if val{json!(MAPS[i%5])}else{json!(["Summoner's Rift","Howling Abyss","Rings of Wrath","The Bandlewood"][i-8])};
        m["mode"]=if val{json!("Competitive")}else{json!(["Ranked Solo/Duo","ARAM","Arena","Brawl"][i-8])};
        m["delta"]=if val{json!(if i%3==0{"-17 RR"}else{"+21 RR"})}else{Value::Null};
        let agent=["Waylay","Jett","Clove","Omen","Skye","Phoenix","Sage","Waylay","Ahri","Teemo","Jinx","Zed"][i];
        m["teams"]=json!([{"players":[{"self":true,"agent":agent,"stats":{"kills":17+i,"deaths":13-i,"assists":6,"performanceScore":if i==6{None}else{Some(196+i*30)},"headshots":16+i,"bodyshots":25,"legshots":2,"damage":19870+i*1470,"minions":180,"vision":18}}]}]);
        m
    }).collect();
    receive(&mut rt,&worker,&peer,|_|{
        let mut index=entries.clone();
        for m in &mut index{
            m["result"]=json!(if m["result"]=="Win"{"win"}else{"loss"});
            if let Some(delta)=m["delta"].as_str(){m["delta"]=json!(delta.trim_end_matches(" RR").trim_start_matches('+'));}
        }
        let ranks:Vec<_>=[53,37,41,62,48,51,39,63,41,23].iter().enumerate().map(|(i,r)|json!({"observedAt":1778000000000u64+i as u64*86400000,"game":"VALORANT","tier":"ascendant","division":"II","rating":r})).collect();
        json!({"matches":index,"ranks":ranks,"identities":[],"connectionDays":[],"matchBatchSize":40})
    });
    receive(&mut rt,&worker,&peer,|_|json!(entries));
    for (key,range,file) in [("valorant",0..8,"daily-ranked.rgba"),("league",8..12,"daily-league.rgba")]{
        press(&mut rt,&format!("product-history-filter-{key}"));
        receive(&mut rt,&worker,&peer,|_|json!(&entries[range.clone()]));
        for _ in 0..10{rt.step_headless(0.017);}
        let tree=rt.accessibility_json();
        let header=keyed(&tree,"dev-game-stats").unwrap().to_string();
        assert!(header.contains("Parties") && !header.contains("affichées"));
        let row=keyed(&tree,"product-report-0").unwrap().to_string();
        if key=="valorant"{
            assert!(row.contains("196") && row.contains("Performance") && !row.contains("ACS"));
        }else{assert!(row.contains("Ahri") && row.contains("31630") && !row.contains("Waylay"));}
        if std::env::var_os("PEAKS_HISTORY_CAPTURE").is_some(){
            #[path="../qa/shared_watchlist_capture.rs"]
            mod capture;
            for _ in 0..45{thread::sleep(Duration::from_millis(10));rt.step_headless(0.017);}
            capture::capture_in(&mut rt,"product-history",file,"PEAKS_HISTORY_CAPTURE");
        }
    }
}


#[cfg(feature="daily")]
#[test]
fn daily_lobby_shows_solo_and_group_without_disclosing_hidden_profiles() {
    #[path="../qa/shared_watchlist_capture.rs"]
    mod capture;
    for (phase,file) in [("lobby","solo.rgba"),("matchmaking","party.rgba"),("readycheck","ready.rgba"),("pregame","selection.rgba")] {
        let (gate,worker,peer)=pair();
        let mut rt=new_runtime(ProductGate::default(),Locale::Fr);
        rt.state=ReadSurface::new(Reader::dev_read_only(gate),Locale::Fr);
        rt.step_headless(0.);
        press(&mut rt,"product-refresh");
        receive(&mut rt,&worker,&peer,|_|{
            let mut v=state(false,vec![owned(A)],Some(A),false);
            v["desktop"]=json!({});
            v["gameDetected"]=json!(true);
            let mut players=vec![json!({"self":true,"dailyName":"Aster#EUW","currentRankTier":20,"peakRankTier":23,
                "accountLevel":137,"leader":true,"ready":true,"overallStats":{"matchesPlayed":5,"kills":84,"deaths":60,
                "assists":20,"combatScore":23100,"damage":15500,"roundsPlayed":100,"headshots":30,"bodyshots":64,"legshots":6}})];
            if phase!="lobby" {
                players.push(json!({"dailyName":"Nova#EUW","rank":"Gold 2","rankTier":0,"accountLevel":72,"statsLoading":true}));
                players.push(json!({"dailyName":"Private#EUW","hidden":true,"accountLevel":767,"currentRankTier":27,"agent":"Cypher"}));
            }
            if phase=="pregame" {
                players[0]["agent"]=json!("Jett");
                players[1]["agent"]=json!("Omen");
            }
            v["currentMatch"]=json!({"accountId":A,"game":"VALORANT","phase":phase,"mode":"Competitive",
                "partySize":players.len(),"partyMax":5,"map":"Ascent","elapsed":"02:17","teams":[{"players":players}]});
            v
        });
        press(&mut rt,"product-live-entry");
        for _ in 0..400 {
            rt.step_headless(0.025);
            if rt.state.account_art_counts().2 >= 2 {break;}
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        capture::capture_in(&mut rt,"product-reader-root",file,"PEAKS_LOBBY_CAPTURE");
        assert!(rt.state.account_art_counts().2 >= 2, "{phase} {:?}",rt.state.account_art_counts());
        let tree=rt.accessibility_json().to_string();
        for expected in ["Aster#EUW","Diamant 3","Ascendant 3","16,8 / 12 / 4","231","155","30%","Compétition"] {
            assert!(tree.contains(expected),"missing {expected} in {phase}");
        }
        for hidden in ["Private#EUW","Cypher","Radiant","Niv. 767"] {
            assert!(!tree.contains(hidden));
        }
        if phase=="lobby" {
            assert!(tree.contains("1/5") && tree.contains("Chef") && !tree.contains("02:17"));
        } else {
            assert!(tree.contains("Or 2") && tree.contains("Chargement") && tree.contains("02:17"));
            assert!(rt.find("product-live-reorder-1").is_some());
            assert!(rt.find("product-live-reorder-3").is_none());
        }
        if phase=="pregame" { assert!(tree.contains("Ascent") && tree.contains("Jett")); }
        if phase=="readycheck" {assert!(tree.contains("Accepte la partie"));}
    }
}


#[cfg(feature="daily")]
#[test]
fn daily_actions_target_selected_profile_and_require_confirmation() {
    #[path="../qa/shared_watchlist_capture.rs"]
    mod capture;
    let (gate,worker,peer)=pair();
    let mut rt=new_runtime(ProductGate::default(),Locale::Fr);
    rt.state=ReadSurface::new(Reader::dev_read_only(gate),Locale::Fr);
    rt.step_headless(0.);
    let reply=||{
        let mut a=owned(A);
        a["riotId"]=json!("Aster#EUW");
        let mut b=owned(B);
        b["riotId"]=json!("Nova#EUW");
        b["hasTotp"]=json!(true);
        let mut v=state(false,vec![a,b],Some(A),false);
        v["desktop"]=json!({});
        v
    };
    press(&mut rt,"product-refresh");
    receive(&mut rt,&worker,&peer,|_|reply());
    press(&mut rt,"product-account-cards-mode");
    capture::capture_in(&mut rt,"product-reader-root","accounts-rest.rgba","PEAKS_LOBBY_CAPTURE");
    // Hidden actions retain layout and accessibility nodes. Check actual painted pixels.
    let action_pixels = |rt: &mut Runtime<ReadSurface>| {
        let mut centers = ["dev-connect-1", "dev-manage-1", "daily-actions-1"].map(|key| rt.find(key).unwrap());
        // Sample the white switch button above the fallback portrait's user glyph.
        centers[0].1 -= 17.;
        rt.capture_subtree_pixels("product-reader-root").unwrap().with_rgba(|w, _, rgba| {
            centers.map(|(x, y)| {
                let start = (y as usize * w as usize + x as usize - 10) * 4;
                rgba[start..start + 20 * 4].chunks_exact(4).map(|px| px[0]).max().unwrap()
            })
        }).unwrap()
    };
    let resting = action_pixels(&mut rt);
    let before=rt.find("daily-actions-1").unwrap();
    rt.pointer_move(before.0+10.,before.1+10.);
    for _ in 0..28 {rt.step_headless(0.025);}
    assert_eq!(before,rt.find("daily-actions-1").unwrap());
    let hovered = action_pixels(&mut rt);
    for (idle, shown) in resting.into_iter().zip(hovered) {
        assert!(idle < 40 && shown > 100, "action visibility at rest {idle}, on hover {shown}");
    }
    capture::capture_in(&mut rt,"product-reader-root","accounts.rgba","PEAKS_LOBBY_CAPTURE");
    rt.pointer_move(5., 5.);
    for _ in 0..80 { rt.step_headless(0.025); }
    assert_eq!(action_pixels(&mut rt), resting);
    press(&mut rt,"daily-actions-1");
    capture::capture_in(&mut rt,"product-reader-root","actions.rgba","PEAKS_LOBBY_CAPTURE");
    assert!(rt.find("daily-mfa").is_none());
    assert_eq!(keyed(&rt.accessibility_json(), "daily-remove").unwrap()["name"], "Retirer de Peaks");
    press(&mut rt,"daily-copy-code");
    receive(&mut rt,&worker,&peer,|req|{
        assert_eq!(req["command"],"copy_totp");
        assert_eq!(req["payload"],json!({"accountId":B}));
        reply()
    });
    press(&mut rt,"daily-actions-0");
    press(&mut rt,"daily-qr");
    press(&mut rt,"daily-qr-file");
    let (kind,options)=rt.file_dialog().unwrap();
    assert_eq!(kind,rune::FileDialogKind::Open);
    assert!(!options.add_to_recent);
    rt.resolve_file_dialog(None).unwrap();
    rt.step_headless(0.017);
    assert!(rt.state.take_job().is_none());
    press(&mut rt,"daily-qr-file");
    let path=std::env::temp_dir().join("test-qr.png");
    rt.resolve_file_dialog(Some(path.clone())).unwrap();
    rt.step_headless(0.017);
    receive(&mut rt,&worker,&peer,|req|{
        assert_eq!(req["command"],"connect_riot_qr_image");
        assert_eq!(req["payload"],json!({"accountId":A,"source":"file","path":path}));
        reply()
    });
    press(&mut rt,"daily-actions-0");
    press(&mut rt,"daily-qr");
    press(&mut rt,"daily-qr-paste");
    receive(&mut rt,&worker,&peer,|req|{
        assert_eq!(req["command"],"connect_riot_qr_image");
        assert_eq!(req["payload"],json!({"accountId":A,"source":"clipboard"}));
        reply()
    });
    press(&mut rt,"daily-actions-0");
    press(&mut rt,"daily-mfa");
    assert!(rt.state.take_job().is_none());
    press(&mut rt,"daily-mfa-cancel");
    press(&mut rt,"daily-actions-0");
    press(&mut rt,"daily-remove");
    capture::capture_in(&mut rt,"product-reader-root","remove-plain.rgba","PEAKS_LOBBY_CAPTURE");
    let plain = rt.accessibility_json().to_string();
    for expected in ["Retirer Aster#EUW de Peaks ?", "données locales", "historique des parties", "Ton compte Riot sera conservé"] {
        assert!(plain.contains(expected), "missing {expected}");
    }
    for unexpected in ["Rune", "MFA", "connecter à Riot autrement"] {
        assert!(!plain.contains(unexpected), "unexpected {unexpected}");
    }
    press(&mut rt,"daily-remove-cancel");
    assert!(rt.state.take_job().is_none());
    press(&mut rt,"product-account-1");
    receive(&mut rt,&worker,&peer,|_|archive_fixture(0));
    capture::capture_in(&mut rt,"product-reader-root","profile.rgba","PEAKS_LOBBY_CAPTURE");
    press(&mut rt,"daily-actions-1");
    press(&mut rt,"daily-remove");
    capture::capture_in(&mut rt,"product-reader-root","remove-mfa.rgba","PEAKS_LOBBY_CAPTURE");
    let protected = rt.accessibility_json();
    assert_eq!(keyed(&protected, "daily-remove-confirm").unwrap()["name"], "Retirer de Peaks");
    for expected in ["Retirer Nova#EUW de Peaks ?", "codes MFA", "connecter à Riot autrement"] {
        assert!(protected.to_string().contains(expected), "missing {expected}");
    }
    assert!(rt.state.take_job().is_none());
    press(&mut rt,"daily-remove-confirm");
    receive(&mut rt,&worker,&peer,|req|{
        assert_eq!(req["command"],"remove_account");
        assert_eq!(req["payload"],json!({"accountId":B}));
        state(false,vec![owned(A)],Some(A),false)
    });
    assert!(rt.find("daily-actions-1").is_none());
}
