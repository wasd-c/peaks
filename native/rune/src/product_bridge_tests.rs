use super::*;
use std::{
    io::{self, BufReader, Read, Write},
    sync::mpsc::{self, Receiver, Sender},
    thread,
};

const A: &str = "account-8be8cda0-6a1a-4253-80c2-02e336fa18ab";
const B: &str = "account-a0758dc0-8d55-4141-9e45-4df4c8cb93b2";
const WAIT: Duration = Duration::from_secs(3);

struct WireRead {
    rx: Receiver<Vec<u8>>,
    chunk: io::Cursor<Vec<u8>>,
}
impl Read for WireRead {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let ready = self.chunk.read(buf)?;
        if ready != 0 || buf.is_empty() {
            return Ok(ready);
        }
        let next = self.rx.recv().unwrap_or_default();
        self.chunk = io::Cursor::new(next);
        self.chunk.read(buf)
    }
}
struct WireWrite {
    tx: Sender<Vec<u8>>,
    line: Vec<u8>,
}
impl Write for WireWrite {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.line.extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        self.tx
            .send(std::mem::take(&mut self.line))
            .map_err(|_| io::ErrorKind::BrokenPipe.into())
    }
}
struct Peer {
    requests: Receiver<Vec<u8>>,
    replies: Sender<Vec<u8>>,
    aborted: Arc<std::sync::atomic::AtomicBool>,
}
impl Peer {
    fn take(&self) -> Value {
        let line = self
            .requests
            .recv_timeout(WAIT)
            .expect("missing NDJSON request");
        assert_eq!(line.last(), Some(&b'\n'));
        serde_json::from_slice(&line).unwrap()
    }
    fn send(&self, reply: Value) {
        let mut bytes = serde_json::to_vec(&reply).unwrap();
        bytes.push(b'\n');
        self.replies.send(bytes).unwrap();
    }
    fn execute(
        &self,
        worker: &ProductWorker,
        ticket: Ticket,
        check: impl FnOnce(Value) -> Value,
    ) -> Completion {
        thread::scope(|scope| {
            let pending = scope.spawn(|| worker.run(ticket));
            let raw = self.take();
            let id = raw["id"].clone();
            let response = check(raw);
            self.send(json!({"id":id,"result":response}));
            pending.join().unwrap()
        })
    }
}
fn pair() -> (ProductGate, ProductWorker, Peer) {
    pair_with_host(ProductGate::default())
}

fn pair_with_host(host: ProductGate) -> (ProductGate, ProductWorker, Peer) {
    let (in_tx, in_rx) = mpsc::channel::<Vec<u8>>();
    let (out_tx, out_rx) = mpsc::channel::<Vec<u8>>();
    let kill = in_tx.clone();
    let aborted = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let witness = aborted.clone();
    let pipe = BridgeClient::start(
        BufReader::new(WireRead {
            rx: in_rx,
            chunk: io::Cursor::new(vec![]),
        }),
        WireWrite {
            tx: out_tx,
            line: vec![],
        },
        move || {
            witness.store(true, std::sync::atomic::Ordering::SeqCst);
            let _ = kill.send(Vec::new());
        },
        JsonBridgeCodec,
    )
    .unwrap();
    let worker = ProductWorker::new(pipe, &host);
    (
        host,
        worker,
        Peer {
            requests: out_rx,
            replies: in_tx,
            aborted,
        },
    )
}

fn state(locked: bool, rows: Vec<Value>, active: Option<&str>, streamer: bool) -> Value {
    json!({"locked":locked,"pinMode":"unlock","hasPasscode":true,"accounts":rows,"activeAccountId":active,
            "settings":{"streamerMode":streamer},"currentMatch":{},"followed":[],"searchHistory":[]})
}
fn owned(id: &str) -> Value {
    json!({"id":id,"owned":true,"riotId":"not exposed","accountIcon":"badge-private"})
}
fn seed(host: &ProductGate, worker: &ProductWorker, peer: &Peer, data: Value) -> Snapshot {
    let completion = peer.execute(worker, host.snapshot().unwrap(), |req| {
        assert_eq!(req["command"], "state");
        assert_eq!(req["payload"], json!({}));
        data
    });
    let Ok(Observation::Snapshot(snapshot)) = host.complete(completion).unwrap() else {
        panic!("expected snapshot")
    };
    snapshot
}

#[test]
fn watchlist_receipt_cannot_read_between_gates_revisions_or_privacy_modes() {
    let (host, worker, peer) = pair();
    let (foreign, foreign_worker, foreign_peer) = pair();
    let frame = |name| {
        let mut frame = state(false, vec![owned(A)], Some(A), false);
        frame["followed"] = json!([{"riotId":name,"id":"private-store-id","followed":true}]);
        frame
    };
    let first = seed(&host, &worker, &peer, frame("First#EUW"));
    let first_lease = host.watchlist(&first.receipt).unwrap();
    let other = seed(&foreign, &foreign_worker, &foreign_peer, frame("First#EUW"));
    assert!(foreign.with_watchlist(&other.receipt, &first_lease, |_| ()).is_none());
    let current = seed(&host, &worker, &peer, frame("Second#EUW"));
    // Roster unchanged, but membership in the watchlist is a separate lease.
    assert!(host.with_watchlist(&current.receipt, &first_lease, |_| ()).is_none());
    let current_lease = host.watchlist(&current.receipt).unwrap();
    assert_eq!(
        host.with_watchlist(&current.receipt, &current_lease, |rows| rows.unwrap()[0].label == "Second#EUW"),
        Some(true)
    );
    host.set_private(true);
    assert!(host.with_watchlist(&current.receipt, &current_lease, |_| ()).is_none());
    host.set_private(false);
    let renewed = seed(&host, &worker, &peer, frame("Second#EUW"));
    assert!(host.with_watchlist(&renewed.receipt, &current_lease, |_| ()).is_none());
}

#[test]
fn search_needs_a_test_permit_and_orders_jobs_until_a_queued_query_is_abandoned() {
    let (physical_policy, normal_worker, normal_peer) = pair();
    let verified = seed(&physical_policy, &normal_worker, &normal_peer, state(false, vec![owned(A)], Some(A), false));
    assert!(denied(physical_policy.search(&verified.receipt, "Example#EUW")));
    assert!(normal_peer.requests.try_recv().is_err());

    let (gate, worker, peer) = pair_with_host(ProductGate::fixture_search(WAIT));
    let verified = seed(&gate, &worker, &peer, state(false, vec![owned(A)], Some(A), false));
    let queued = gate.search(&verified.receipt, "Example#EUW").unwrap();
    assert!(matches!(gate.snapshot(), Err(BridgeError::Overloaded)));
    assert!(matches!(gate.search(&verified.receipt, "Different#EUW"), Err(BridgeError::Overloaded)));
    assert!(gate.leave_search());
    assert!(gate.complete(worker.run(queued)).is_none());
    assert!(peer.requests.try_recv().is_err());
    assert!(!peer.aborted.load(std::sync::atomic::Ordering::SeqCst));
    assert!(!gate.search_unconfirmed());
    seed(&gate, &worker, &peer, state(false, vec![owned(A)], Some(A), false));
}

fn activity_data() -> Value {
    json!({"matches":[{"id":"fixture-round-4","subject":"not exposed"}],"connectionDays":["2026-12-17"],"identities":[],"ranks":[]})
}
fn denied<T>(result: Result<T, BridgeError>) -> bool {
    matches!(
        result,
        Err(BridgeError::Remote(RemoteError::PermissionDenied))
    )
}

#[test]
fn wire_state_to_owned_activity_uses_only_snapshot_issued_id_and_projects_counts() {
    let (host, worker, peer) = pair();
    assert!(denied(host.locked_session()));
    let snap = seed(
        &host,
        &worker,
        &peer,
        state(
            false,
            vec![owned(A), json!({"id":B,"owned":false})],
            Some(A),
            false,
        ),
    );
    assert_eq!(snap.owned_account_count, 1);
    assert_eq!(snap.active_account, Some(0));
    assert!(denied(host.account_activity(&snap.receipt, 1)));
    let done = peer.execute(
        &worker,
        host.account_activity(&snap.receipt, 0).unwrap(),
        |req| {
            assert_eq!(req["command"], "account_activity");
            assert_eq!(req["payload"], json!({"accountId":A}));
            activity_data()
        },
    );
    assert!(matches!(
        host.complete(done),
        Some(Ok(Observation::AccountActivity {
            summary: ActivitySummary {
                matches: 1,
                connection_days: 1,
                identity_observations: 0,
                rank_observations: 0,
            },
            ..
        }))
    ));
}

#[test]
fn locked_badge_requires_true_lock_and_never_grants_account_activity() {
    let (host, worker, peer) = pair();
    let snap = seed(&host, &worker, &peer, state(true, vec![], None, false));
    assert_eq!(snap.vault, Vault::Locked);
    assert!(denied(host.account_activity(&snap.receipt, 0)));
    let status = peer.execute(&worker, host.locked_session().unwrap(), |req| {
        assert_eq!(req["command"], "locked_riot_status");
        assert_eq!(req["payload"], json!({}));
        json!({"sessionState":"unavailable","runningGames":[],"account":{"riotId":"ignore"} })
    });
    assert!(matches!(
        host.complete(status),
        Some(Ok(Observation::LockedSession(LockedStatus {
            session: crate::locked_session::RiotSession::Unavailable,
            running_games: 0,
        })))
    ));
    assert!(peer.requests.try_recv().is_err());
}

#[test]
fn privacy_transition_invalidates_queued_and_in_flight_commands_without_replay() {
    let (host, worker, peer) = pair();
    let snap = seed(
        &host,
        &worker,
        &peer,
        state(false, vec![owned(A)], Some(A), false),
    );
    let queued = host.account_activity(&snap.receipt, 0).unwrap();
    host.set_private(true);
    assert!(host.complete(worker.run(queued)).is_none());
    assert!(peer.requests.try_recv().is_err());
    let private = seed(
        &host,
        &worker,
        &peer,
        state(false, vec![owned(A)], Some(A), false),
    );
    assert!(private.privacy_active);
    assert_eq!(private.owned_account_count, 0);
    assert!(denied(host.account_activity(&private.receipt, 0)));
    host.set_private(false);
    let snap = seed(
        &host,
        &worker,
        &peer,
        state(false, vec![owned(A)], Some(A), false),
    );
    let done = peer.execute(
        &worker,
        host.account_activity(&snap.receipt, 0).unwrap(),
        |req| {
            assert_eq!(req["payload"]["accountId"], A);
            host.invalidate(); // Simulate an actual lock while the peer is replying.
            activity_data()
        },
    );
    assert!(host.complete(done).is_none());
    assert!(denied(host.account_activity(&snap.receipt, 0)));
    assert!(peer.requests.try_recv().is_err());
}

#[test]
fn closing_account_view_drops_its_inflight_activity_but_keeps_the_roster() {
    let (host, worker, peer) = pair();
    let snap = seed(
        &host,
        &worker,
        &peer,
        state(false, vec![owned(A), owned(B)], Some(A), false),
    );
    let ticket = host.account_activity(&snap.receipt, 0).unwrap();
    let done = peer.execute(&worker, ticket, |wire| {
        assert_eq!(wire["payload"]["accountId"], A);
        host.close_account_view();
        activity_data()
    });
    assert!(host.complete(done).is_none());
    let other = host.account_activity(&snap.receipt, 1).unwrap();
    let done = peer.execute(&worker, other, |wire| {
        assert_eq!(wire["payload"]["accountId"], B);
        activity_data()
    });
    assert!(matches!(
        host.complete(done),
        Some(Ok(Observation::AccountActivity { .. }))
    ));
}

#[test]
fn history_receipt_never_outlives_the_selected_account_view() {
    let (host, worker, peer) = pair();
    let snap = seed(
        &host,
        &worker,
        &peer,
        state(false, vec![owned(A), owned(B)], Some(A), false),
    );
    let ticket = host.account_activity(&snap.receipt, 0).unwrap();
    let done = peer.execute(&worker, ticket, |_| {
        let mut data = activity_data();
        data["matches"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id":"legacy/invalid"}));
        data
    });
    let Some(Ok(Observation::AccountActivity { summary, history })) = host.complete(done) else {
        panic!("expected activity receipt")
    };
    assert_eq!(summary.matches, 2);
    assert_eq!(host.recorded_match_slots(&history), Some(vec![true, false]));
    assert!(
        ProductGate::default()
            .recorded_match_slots(&history)
            .is_none()
    );
    let _next = host.account_activity(&snap.receipt, 1).unwrap();
    assert!(host.recorded_match_slots(&history).is_none());
    host.invalidate();
    assert!(host.recorded_match_slots(&history).is_none());
}

fn history_at(
    host: &ProductGate,
    worker: &ProductWorker,
    peer: &Peer,
    snap: &Snapshot,
) -> HistoryReceipt {
    let acquired=peer.execute(worker,host.account_activity(&snap.receipt,0).unwrap(),|req|{
        assert_eq!(req["payload"],json!({"accountId":A}));
        json!({"matches":[{"id":"fixture-round-a"},{"id":"unknown/legacy"},{"id":"fixture-round-b"}],
              "connectionDays":[],"identities":[],"ranks":[],"matchBatchSize":2})
    });
    let Some(Ok(Observation::AccountActivity { history, .. })) = host.complete(acquired) else {
        panic!("expected history receipt")
    };
    history
}
fn report(id: &str) -> Value {
    json!({"id":id,"game":"VALORANT","result":"Win","mode":"Competitive","map":"Abyss",
           "playedAtTimestamp":1_765_000_000_000_u64,"duration":"0m","durationSeconds":0,
           "score":"13-8","delta":"+21 RR","teams":[],"freeForAll":false})
}

#[test]
fn report_wire_uses_same_owned_account_and_preserves_requested_batch_order_and_missing() {
    let (host, worker, peer) = pair();
    let snap = seed(
        &host,
        &worker,
        &peer,
        state(false, vec![owned(A), owned(B)], Some(A), false),
    );
    let history = history_at(&host, &worker, &peer, &snap);
    assert_eq!(host.recorded_batch_limit(&history), Some(2));
    assert!(matches!(
        host.recorded_match_batch(&history, &[0, 2, 0]),
        Err(BridgeError::InvalidRequest)
    ));
    assert!(matches!(
        host.recorded_match(&history, 1),
        Err(BridgeError::InvalidRequest)
    ));
    assert!(matches!(
        host.recorded_match_batch(&history, &[0, 0]),
        Err(BridgeError::InvalidRequest)
    ));
    assert!(matches!(
        host.recorded_match_batch(&history, &[0; 41]),
        Err(BridgeError::InvalidRequest)
    ));
    assert!(peer.requests.try_recv().is_err());
    let done = peer.execute(
        &worker,
        host.recorded_match_batch(&history, &[2, 0]).unwrap(),
        |wire| {
            assert_eq!(wire["command"], "account_match");
            assert_eq!(
                wire["payload"],
                json!({"accountId":A,"matchIds":["fixture-round-b","fixture-round-a"]})
            );
            json!([report("fixture-round-a")])
        },
    );
    let Some(Ok(Observation::RecordedMatches(receipt))) = host.complete(done) else {
        panic!("expected reports")
    };
    assert!(matches!(
        host.recorded_report_slot(&receipt, 0),
        Some(MatchSlot::Missing)
    ));
    let Some(MatchSlot::Found(detail)) = host.recorded_report_slot(&receipt, 1) else {
        panic!("one missing and one found slot, in original request order");
    };
    assert_eq!(detail.duration_seconds, MatchField::Value(0));
    assert!(host.recorded_report_slot(&receipt, 2).is_none());
    let done = peer.execute(&worker, host.recorded_match(&history, 2).unwrap(), |wire| {
        assert_eq!(wire["command"], "account_match");
        assert_eq!(
            wire["payload"],
            json!({"accountId":A,"matchId":"fixture-round-b"})
        );
        Value::Null
    });
    let Some(Ok(Observation::RecordedMatches(single))) = host.complete(done) else {
        panic!("expected missing report")
    };
    assert!(host.recorded_report_slot(&receipt, 1).is_none());
    assert!(matches!(
        host.recorded_report_slot(&single, 0),
        Some(MatchSlot::Missing)
    ));
}

#[test]
fn report_rejects_unsolicited_rows_and_revokes_the_history_without_retry() {
    let (host, worker, peer) = pair();
    let snap = seed(
        &host,
        &worker,
        &peer,
        state(false, vec![owned(A)], Some(A), false),
    );
    let history = history_at(&host, &worker, &peer, &snap);
    let done = peer.execute(&worker, host.recorded_match(&history, 0).unwrap(), |_| {
        report("different-match")
    });
    assert!(matches!(
        host.complete(done),
        Some(Err(BridgeError::InvalidResponse))
    ));
    assert!(denied(host.recorded_match(&history, 0)));
    assert!(peer.requests.try_recv().is_err());
}

#[test]
fn account_view_close_drops_an_inflight_report_with_no_changes_to_the_roster() {
    let (host, worker, peer) = pair();
    let snap = seed(
        &host,
        &worker,
        &peer,
        state(false, vec![owned(A), owned(B)], Some(A), false),
    );
    let history = history_at(&host, &worker, &peer, &snap);
    let done = peer.execute(&worker, host.recorded_match(&history, 0).unwrap(), |_| {
        host.close_account_view();
        report("fixture-round-a")
    });
    assert!(host.complete(done).is_none());
    assert!(denied(host.recorded_match(&history, 0)));
    assert!(host.account_activity(&snap.receipt, 1).is_ok());
    assert!(peer.requests.try_recv().is_err());
}

#[test]
fn backend_streamer_snapshot_revokes_an_inflight_account_activity() {
    let (host, worker, peer) = pair();
    let snap = seed(
        &host,
        &worker,
        &peer,
        state(false, vec![owned(A)], Some(A), false),
    );
    let ticket = host.account_activity(&snap.receipt, 0).unwrap();
    thread::scope(|scope| {
        let pending = scope.spawn(|| worker.run(ticket));
        let raw = peer.take();
        assert_eq!(raw["payload"]["accountId"], A);
        let private = seed(
            &host,
            &worker,
            &peer,
            state(false, vec![owned(A)], Some(A), true),
        );
        assert!(private.privacy_active);
        assert!(private.active_account.is_none());
        assert_eq!(private.owned_account_count, 0);
        peer.send(json!({"id":raw["id"],"result":activity_data()}));
        assert!(host.complete(pending.join().unwrap()).is_none());
        assert!(denied(host.account_activity(&snap.receipt, 0)));
        assert!(denied(host.account_activity(&private.receipt, 0)));
    });
}

#[test]
fn reorder_or_foreign_receipt_cannot_read_the_other_account() {
    let (host, worker, peer) = pair();
    let first = seed(
        &host,
        &worker,
        &peer,
        state(false, vec![owned(A), owned(B)], Some(A), false),
    );
    let second = seed(
        &host,
        &worker,
        &peer,
        state(false, vec![owned(B), owned(A)], Some(A), false),
    );
    assert_eq!(second.active_account, Some(1));
    assert!(denied(host.account_activity(&first.receipt, 0)));
    let other = ProductGate::default();
    assert!(denied(other.account_activity(&second.receipt, 0)));
    let foreign = other.snapshot().unwrap();
    assert!(host.complete(worker.run(foreign)).is_none());
    assert!(peer.requests.try_recv().is_err());
}

#[test]
fn remote_permission_denial_and_process_exit_revoke_roster_and_stop_dispatch() {
    let (host, worker, peer) = pair();
    let snap = seed(
        &host,
        &worker,
        &peer,
        state(false, vec![owned(A)], Some(A), false),
    );
    let pending = host.account_activity(&snap.receipt, 0).unwrap();
    let result = thread::scope(|scope| {
        let run = scope.spawn(|| worker.run(pending));
        let raw = peer.take();
        peer.send(json!({"id":raw["id"],"errorType":"PermissionError","error":"private-error-never-publish"}));
        run.join().unwrap()
    });
    let completion = host.complete(result);
    assert!(matches!(
        completion,
        Some(Err(BridgeError::Remote(RemoteError::PermissionDenied)))
    ));
    assert!(denied(host.account_activity(&snap.receipt, 0)));
    let snap = seed(
        &host,
        &worker,
        &peer,
        state(false, vec![owned(A)], Some(A), false),
    );
    let pending = host.account_activity(&snap.receipt, 0).unwrap();
    let result = thread::scope(|scope| {
        let run = scope.spawn(|| worker.run(pending));
        let _ = peer.take();
        peer.replies.send(Vec::new()).unwrap(); // EOF in real framing, not a forged JSON response.
        run.join().unwrap()
    });
    assert!(matches!(
        host.complete(result),
        Some(Err(BridgeError::Unavailable))
    ));
    assert!(denied(host.account_activity(&snap.receipt, 0)));
    worker.shutdown();
    assert!(matches!(host.snapshot(), Err(BridgeError::Closed)));
    assert!(matches!(host.locked_session(), Err(BridgeError::Closed)));
    assert!(matches!(
        host.account_activity(&snap.receipt, 0),
        Err(BridgeError::Closed)
    ));
}

#[test]
fn new_snapshot_wins_over_out_of_order_reply_and_malformed_snapshot_fails_closed() {
    let (host, worker, peer) = pair();
    let old = host.snapshot().unwrap();
    thread::scope(|scope| {
        let old = scope.spawn(|| worker.run(old));
        let old_req = peer.take();
        let newer = host.snapshot().unwrap();
        let newer = scope.spawn(|| worker.run(newer));
        let new_req = peer.take();
        peer.send(json!({"id":new_req["id"],"result":state(true,vec![],None,false)}));
        assert!(matches!(
            host.complete(newer.join().unwrap()),
            Some(Ok(Observation::Snapshot(Snapshot {
                vault: Vault::Locked,
                ..
            })))
        ));
        peer.send(json!({"id":old_req["id"],"result":state(false,vec![owned(A)],Some(A),false)}));
        assert!(host.complete(old.join().unwrap()).is_none());
    });
    assert!(host.locked_session().is_ok());
    let invalid = peer.execute(&worker, host.snapshot().unwrap(), |_| {
        state(true, vec![owned(A)], None, false)
    });
    assert!(matches!(
        host.complete(invalid),
        Some(Err(BridgeError::InvalidResponse))
    ));
    assert!(denied(host.locked_session()));
}

#[test]
fn internal_legacy_and_fake_identity_strings_are_not_production_grants() {
    for row in [
        owned("account-a"),
        owned("account-legacy-id"),
        json!({"id":A,"owned":"yes"}),
    ] {
        assert!(matches!(
            project_state(&state(false, vec![row], None, false)),
            Err(BridgeError::InvalidResponse)
        ));
    }
    assert!(matches!(
        project_state(&state(false, vec![owned(A), owned(A)], Some(A), false)),
        Err(BridgeError::InvalidResponse)
    ));
}

#[cfg(all(windows, feature = "product-bridge"))]
#[test]
fn product_opener_from_a_qa_executable_cannot_attempt_to_spawn_a_backend() {
    assert_ne!(
        std::env::current_exe().unwrap().file_name(),
        Some(std::ffi::OsStr::new("Peaks.exe"))
    );
    let host = ProductGate::default();
    // Bound the type of the installed launcher and prove that the issuer
    // refuses even nominally eligible metadata. No test can mint a permit.
    let _: fn(
        &ProductGate,
        crate::product_startup::InstalledPermit,
    ) -> Result<ProductWorker, BridgeError> = ProductWorker::from_running_product;
    assert!(crate::product_startup::startup_authority(true, false, false).is_err());
    assert!(!lock(&host.0).unwrap().transport_claimed);
}

fn finish_report(
    host: &ProductGate,
    worker: &ProductWorker,
    peer: &Peer,
    history: &HistoryReceipt,
    respond: impl FnOnce(Value) -> Value,
) -> ReportReceipt {
    let done = peer.execute(worker, host.recorded_match(history, 0).unwrap(), respond);
    let Some(Ok(Observation::RecordedMatches(receipt))) = host.complete(done) else {
        panic!("report receipt required");
    };
    receipt
}

#[test]
fn report_view_uses_positions_and_keeps_real_zero_and_missing_rounds_distinct() {
    let (host, worker, peer) = pair();
    let snap = seed(
        &host,
        &worker,
        &peer,
        state(false, vec![owned(A)], Some(A), false),
    );
    let history = history_at(&host, &worker, &peer, &snap);
    let report = || {
        let mut value: Value =
            serde_json::from_str(include_str!("../fixtures/valorant-abyss-report.json")).unwrap();
        value["id"] = json!("fixture-round-a");
        value
    };
    let no_timeline = finish_report(&host, &worker, &peer, &history, |wire| {
        assert_eq!(
            wire["payload"],
            json!({"accountId":A,"matchId":"fixture-round-a"})
        );
        report()
    });
    let Some(MatchSlot::Found(report_without_timeline)) =
        host.recorded_report_slot(&no_timeline, 0)
    else {
        panic!("Abyss fixture required");
    };
    let MatchField::Value(teams) = &report_without_timeline.details.teams else {
        panic!("team projection required");
    };
    assert_eq!(teams.len(), 2);
    assert_eq!(teams[0].score, MatchField::Value(TeamScore::Count(13.0)));
    assert_eq!(teams[1].score, MatchField::Value(TeamScore::Count(8.0)));
    let players: Vec<_> = teams
        .iter()
        .flat_map(|team| match &team.players {
            MatchField::Value(players) => players.as_slice(),
            _ => panic!("missing team roster"),
        })
        .collect();
    assert_eq!(
        players.iter().map(|p| p.slot).collect::<Vec<_>>(),
        (1..=10).collect::<Vec<_>>()
    );
    let me: Vec<_> = players.iter().filter(|p| p.is_self).collect();
    assert_eq!(me.len(), 1);
    let MatchField::Value(PlayerStats::Valorant(stats)) = &me[0].stats else {
        panic!("personal Valorant stat line required");
    };
    assert_eq!(stats.kda.kills, MatchField::Value(24.0));
    assert_eq!(stats.kda.deaths, MatchField::Value(13.0));
    assert_eq!(stats.kda.assists, MatchField::Value(6.0));
    assert!(!format!("{teams:?}").contains("zephyr"));
    assert_eq!(
        report_without_timeline.timeline_round_count(),
        MatchField::Missing
    );

    let with_timeline = finish_report(&host, &worker, &peer, &history, |_| {
        let mut report = report();
        report["roundTimeline"] =
            json!([{"won":true,"events":["plant","headshot"]},{"won":null,"events":["defuse"]}]);
        report["teams"][0]["players"][0]["stats"]["kills"] = json!(0);
        report["teams"][0]["players"][1]["hidden"] = json!(true);
        report
    });
    assert!(host.recorded_report_slot(&no_timeline, 0).is_none());
    let Some(MatchSlot::Found(with_timeline)) = host.recorded_report_slot(&with_timeline, 0) else {
        panic!("second projection required");
    };
    assert_eq!(with_timeline.timeline_round_count(), MatchField::Value(2));
    let MatchField::Value(rounds) = &with_timeline.details.timeline else {
        panic!("round projection required");
    };
    assert_eq!(rounds[0].events, [RoundEvent::Plant, RoundEvent::Headshot]);
    assert_eq!(rounds[0].won, MatchField::Value(true));
    assert_eq!(rounds[1].events, [RoundEvent::Defuse]);
    assert_eq!(rounds[1].won, MatchField::Null);
    let MatchField::Value(teams) = &with_timeline.details.teams else {
        panic!("team projection required");
    };
    let MatchField::Value(players) = &teams[0].players else {
        panic!("roster projection required");
    };
    let MatchField::Value(PlayerStats::Valorant(stats)) = &players[0].stats else {
        panic!("visible stat line required");
    };
    assert_eq!(stats.kda.kills, MatchField::Value(0.0));
    assert_eq!(players[1].stats, MatchField::Missing);
    assert_eq!(players[1].rank_tier, MatchField::Missing);
}

#[test]
fn report_receipts_are_foreign_and_revocable_even_after_data_was_rendered() {
    let (host, worker, peer) = pair();
    let (foreign, foreign_worker, foreign_peer) = pair();
    let scope = || state(false, vec![owned(A), owned(B)], Some(A), false);
    let snapshot = seed(&host, &worker, &peer, scope());
    let foreign_snapshot = seed(&foreign, &foreign_worker, &foreign_peer, scope());
    let history = history_at(&host, &worker, &peer, &snapshot);
    let foreign_history = history_at(&foreign, &foreign_worker, &foreign_peer, &foreign_snapshot);
    let reply = |_| report("fixture-round-a");
    let ours = finish_report(&host, &worker, &peer, &history, reply);
    let their = finish_report(
        &foreign,
        &foreign_worker,
        &foreign_peer,
        &foreign_history,
        reply,
    );
    assert!(host.recorded_report_slot(&ours, 0).is_some());
    assert!(foreign.recorded_report_slot(&their, 0).is_some());
    assert!(host.recorded_report_slot(&their, 0).is_none());
    assert!(foreign.recorded_report_slot(&ours, 0).is_none());

    let latest = seed(&host, &worker, &peer, scope());
    assert!(
        host.recorded_report_slot(&ours, 0).is_some(),
        "unchanged snapshot doesn't eject a report"
    );
    let switched = seed(
        &host,
        &worker,
        &peer,
        state(false, vec![owned(A), owned(B)], Some(B), false),
    );
    assert!(host.recorded_report_slot(&ours, 0).is_none());
    assert!(denied(host.account_activity(&latest.receipt, 0)));

    let new_history = history_at(&host, &worker, &peer, &switched);
    let second = finish_report(&host, &worker, &peer, &new_history, reply);
    assert!(host.recorded_report_slot(&second, 0).is_some());
    host.set_private(true);
    assert!(host.recorded_report_slot(&second, 0).is_none());
    host.set_private(false);
    assert!(
        host.recorded_report_slot(&second, 0).is_none(),
        "leaving privacy must not restore a lease"
    );

    let snap_again = seed(&host, &worker, &peer, scope());
    let history_again = history_at(&host, &worker, &peer, &snap_again);
    let third = finish_report(&host, &worker, &peer, &history_again, reply);
    assert!(host.recorded_report_slot(&third, 0).is_some());
    host.close_account_view();
    assert!(host.recorded_report_slot(&third, 0).is_none());
}

#[test]
fn older_bridge_pages_use_single_reads_and_cannot_reuse_a_revoked_batch_plan() {
    let (host, worker, peer) = pair();
    let snap = seed(
        &host,
        &worker,
        &peer,
        state(false, vec![owned(A)], Some(A), false),
    );
    let current = history_at(&host, &worker, &peer, &snap);
    let positions = [0, 2];
    let former = host
        .recorded_pages(&current, &positions)
        .unwrap()
        .next()
        .unwrap();
    assert_eq!(former.positions(), &positions);
    let request = host.account_activity(&snap.receipt, 0).unwrap();
    let done = peer.execute(&worker, request, |_| {
        json!({"matches":[{"id":"fixture-round-a"},{"id":"unknown/legacy"},{"id":"fixture-round-b"}],
              "connectionDays":[],"identities":[],"ranks":[]})
    });
    let Some(Ok(Observation::AccountActivity {
        history: legacy, ..
    })) = host.complete(done)
    else {
        panic!("legacy activity should stay readable");
    };
    assert!(denied(host.recorded_page(former)));
    assert_eq!(host.recorded_batch_limit(&legacy), None);
    assert!(matches!(
        host.recorded_match_batch(&legacy, &[0]),
        Err(BridgeError::InvalidRequest)
    ));
    assert!(matches!(
        host.recorded_pages(&legacy, &[0, 1]),
        Err(BridgeError::InvalidRequest)
    ));
    assert!(peer.requests.try_recv().is_err());
    let requested = [2, 0];
    let plan = host.recorded_pages(&legacy, &requested).unwrap();
    let mut previous = None;
    for (page, id) in plan.zip(["fixture-round-b", "fixture-round-a"]) {
        assert_eq!(page.positions().len(), 1);
        let ticket = host.recorded_page(page).unwrap();
        if let Some(old) = previous.take() {
            assert!(host.recorded_report_slot(&old, 0).is_none());
        }
        let done = peer.execute(&worker, ticket, |wire| {
            assert_eq!(wire["command"], "account_match");
            assert_eq!(wire["payload"], json!({"accountId":A,"matchId":id}));
            report(id)
        });
        let Some(Ok(Observation::RecordedMatches(receipt))) = host.complete(done) else {
            panic!("valid singular legacy report required");
        };
        assert!(matches!(
            host.recorded_report_slot(&receipt, 0),
            Some(MatchSlot::Found(_))
        ));
        previous = Some(receipt);
    }
    assert!(peer.requests.try_recv().is_err());
}

fn archive_history(
    host: &ProductGate,
    worker: &ProductWorker,
    peer: &Peer,
    snap: &Snapshot,
    batch: Option<usize>,
) -> HistoryReceipt {
    let done = peer.execute(
        worker,
        host.account_activity(&snap.receipt, 0).unwrap(),
        |_| {
            let mut activity = json!({
                "matches":[{"id":"archive-a"},{"id":"archive-b"},{"id":"archive-c"}],
                "connectionDays":[],"identities":[],"ranks":[]
            });
            if let Some(size) = batch {
                activity["matchBatchSize"] = json!(size);
            }
            activity
        },
    );
    let Some(Ok(Observation::AccountActivity { history, .. })) = host.complete(done) else {
        panic!("archive eligible history required");
    };
    history
}

#[test]
fn archive_aggregates_multiple_pages_in_selected_order_then_opens_the_matching_report() {
    let (host, worker, peer) = pair();
    let snap = seed(
        &host,
        &worker,
        &peer,
        state(false, vec![owned(A)], Some(A), false),
    );
    let history = archive_history(&host, &worker, &peer, &snap, Some(2));
    assert!(matches!(
        host.open_archive(&history, &[0; MAX_ARCHIVE_WINDOW + 1]),
        Err(BridgeError::InvalidRequest)
    ));
    assert!(matches!(
        host.open_archive(&history, &[0, 0]),
        Err(BridgeError::InvalidRequest)
    ));
    assert!(peer.requests.try_recv().is_err());
    let archive = host.open_archive(&history, &[2, 0, 1]).unwrap();
    assert_eq!(
        host.archive_status(&archive),
        Some(ArchiveStatus::Loading {
            completed: 0,
            total: 3
        })
    );
    let page = host.next_archive_page(&archive).unwrap().unwrap();
    assert!(matches!(
        host.next_archive_page(&archive),
        Err(BridgeError::Overloaded)
    ));
    assert!(matches!(
        host.recorded_match(&history, 1),
        Err(BridgeError::Overloaded)
    ));
    let done = peer.execute(&worker, page, |wire| {
        assert_eq!(
            wire["payload"],
            json!({"accountId":A,"matchIds":["archive-c","archive-a"]})
        );
        let mut a = report("archive-a");
        a["map"] = json!("Ascent");
        let mut c = report("archive-c");
        c["map"] = json!("Lotus");
        json!([a, c]) // storage sorted the two rows differently
    });
    assert!(matches!(
        host.complete(done),
        Some(Ok(Observation::ArchiveProgress))
    ));
    assert_eq!(
        host.archive_status(&archive),
        Some(ArchiveStatus::Loading {
            completed: 2,
            total: 3
        })
    );
    assert!(host.archive_summary(&archive, 0).is_none());
    assert!(matches!(
        host.open_archive_report(&archive, 0),
        Err(BridgeError::InvalidRequest)
    ));

    let page = host.next_archive_page(&archive).unwrap().unwrap();
    let done = peer.execute(&worker, page, |wire| {
        assert_eq!(
            wire["payload"],
            json!({"accountId":A,"matchIds":["archive-b"]})
        );
        json!([report("archive-b")])
    });
    assert!(matches!(
        host.complete(done),
        Some(Ok(Observation::ArchiveProgress))
    ));
    assert_eq!(
        host.archive_status(&archive),
        Some(ArchiveStatus::Ready { rows: 3 })
    );
    let maps = (0..3)
        .map(|p| host.archive_summary(&archive, p).unwrap().map)
        .collect::<Vec<_>>();
    assert_eq!(
        maps,
        ["Lotus", "Ascent", "Abyss"].map(|m| MatchField::Value(m.to_owned()))
    );
    assert!(host.next_archive_page(&archive).unwrap().is_none());
    assert!(host.archive_summary(&archive, 3).is_none());
    let detail = host.open_archive_report(&archive, 1).unwrap();
    let done = peer.execute(&worker, detail, |wire| {
        assert_eq!(
            wire["payload"],
            json!({"accountId":A,"matchId":"archive-a"})
        );
        report("archive-a")
    });
    let Some(Ok(Observation::RecordedMatches(receipt))) = host.complete(done) else {
        panic!("opening an archive row should fetch a detail, not another archive page");
    };
    assert!(matches!(
        host.recorded_report_slot(&receipt, 0),
        Some(MatchSlot::Found(_))
    ));
    assert_eq!(
        host.archive_status(&archive),
        Some(ArchiveStatus::Ready { rows: 3 })
    );
    host.set_private(true);
    assert!(host.archive_summary(&archive, 0).is_none());
    assert!(host.archive_status(&archive).is_none());
    assert!(host.recorded_report_slot(&receipt, 0).is_none());
}

#[test]
fn archive_legacy_missing_last_page_discards_preceding_results_and_never_retries() {
    let (host, worker, peer) = pair();
    let snap = seed(
        &host,
        &worker,
        &peer,
        state(false, vec![owned(A)], Some(A), false),
    );
    let history = archive_history(&host, &worker, &peer, &snap, None);
    let archive = host.open_archive(&history, &[0, 1]).unwrap();
    let page = host.next_archive_page(&archive).unwrap().unwrap();
    let done = peer.execute(&worker, page, |wire| {
        assert_eq!(
            wire["payload"],
            json!({"accountId":A,"matchId":"archive-a"})
        );
        report("archive-a")
    });
    assert!(matches!(
        host.complete(done),
        Some(Ok(Observation::ArchiveProgress))
    ));
    let page = host.next_archive_page(&archive).unwrap().unwrap();
    let done = peer.execute(&worker, page, |wire| {
        assert_eq!(
            wire["payload"],
            json!({"accountId":A,"matchId":"archive-b"})
        );
        Value::Null
    });
    assert!(matches!(
        host.complete(done),
        Some(Ok(Observation::ArchiveProgress))
    ));
    assert_eq!(
        host.archive_status(&archive),
        Some(ArchiveStatus::Incomplete)
    );
    assert!(host.archive_summary(&archive, 0).is_none());
    assert!(host.next_archive_page(&archive).unwrap().is_none());
    assert!(matches!(
        host.open_archive_report(&archive, 0),
        Err(BridgeError::InvalidRequest)
    ));
    assert!(
        host.recorded_match(&history, 2).is_ok(),
        "an incomplete archive doesn't revoke the whole account"
    );
    assert!(peer.requests.try_recv().is_err());
}

#[test]
fn closed_archive_rejects_late_page_and_cannot_reopen_from_an_old_receipt() {
    let (host, worker, peer) = pair();
    let snap = seed(
        &host,
        &worker,
        &peer,
        state(false, vec![owned(A)], Some(A), false),
    );
    let history = archive_history(&host, &worker, &peer, &snap, Some(2));
    let first = host.open_archive(&history, &[1, 0]).unwrap();
    let page = host.next_archive_page(&first).unwrap().unwrap();
    let mut second = None;
    let done = peer.execute(&worker, page, |wire| {
        assert_eq!(
            wire["payload"]["matchIds"],
            json!(["archive-b", "archive-a"])
        );
        host.close_archive(&first);
        second = Some(host.open_archive(&history, &[2]).unwrap());
        json!([report("archive-a"), report("archive-b")])
    });
    assert!(host.complete(done).is_none());
    assert!(host.archive_summary(&first, 0).is_none());
    assert!(denied(host.next_archive_page(&first)));
    let second = second.unwrap();
    let page = host.next_archive_page(&second).unwrap().unwrap();
    let done = peer.execute(&worker, page, |_| json!([report("archive-c")]));
    assert!(matches!(
        host.complete(done),
        Some(Ok(Observation::ArchiveProgress))
    ));
    assert_eq!(
        host.archive_status(&second),
        Some(ArchiveStatus::Ready { rows: 1 })
    );
    host.close_account_view();
    assert!(host.archive_summary(&second, 0).is_none());
    assert!(denied(host.open_archive_report(&second, 0)));
}

#[cfg(feature = "product-read-ui")]
#[path = "product_read_view_tests.rs"]
mod read_view;

#[test]
fn product_progress_is_typed_and_only_visible_under_a_current_public_snapshot_receipt() {
    let (host, worker, peer) = pair();
    let row = |locked, streamer, active, phase| {
        let accounts = if locked {
            vec![]
        } else {
            vec![owned(A), owned(B)]
        };
        let mut reply = state(locked, accounts, active, streamer);
        reply["gameLaunchPending"] = json!(phase == "waiting");
        reply["gameLaunchUpdate"] =
            json!({"game":"VALORANT","phase":phase,"accountId":"never-present-in-progress"});
        reply
    };

    let pending = seed(&host, &worker, &peer, row(false, false, Some(A), "waiting"));
    assert_eq!(
        host.game_launch_progress(&pending.receipt),
        Some(GameLaunchProgress {
            game: LaunchGame::Valorant,
            phase: LaunchPhase::Waiting
        })
    );
    let launched = seed(
        &host,
        &worker,
        &peer,
        row(false, false, Some(A), "launched"),
    );
    assert_eq!(
        host.game_launch_progress(&launched.receipt)
            .map(|p| p.phase),
        Some(LaunchPhase::Launched)
    );
    assert_eq!(
        host.game_launch_progress(&pending.receipt),
        host.game_launch_progress(&launched.receipt)
    );
    assert_eq!(
        ProductGate::default().game_launch_progress(&launched.receipt),
        None
    );

    let invalid = seed(
        &host,
        &worker,
        &peer,
        row(false, false, Some(A), "not-a-phase"),
    );
    assert_eq!(invalid.owned_account_count, 2);
    assert_eq!(host.game_launch_progress(&invalid.receipt), None);

    let switched = seed(
        &host,
        &worker,
        &peer,
        row(false, false, Some(B), "reconnect"),
    );
    assert_eq!(host.game_launch_progress(&launched.receipt), None);
    assert_eq!(
        host.game_launch_progress(&switched.receipt)
            .map(|p| p.phase),
        Some(LaunchPhase::Reconnect)
    );

    let streamer = seed(&host, &worker, &peer, row(false, true, Some(B), "waiting"));
    assert_eq!(host.game_launch_progress(&switched.receipt), None);
    assert_eq!(host.game_launch_progress(&streamer.receipt), None);
    let relocked = seed(&host, &worker, &peer, row(true, false, None, "waiting"));
    assert_eq!(host.game_launch_progress(&relocked.receipt), None);

    host.set_private(true);
    let private = seed(&host, &worker, &peer, row(false, false, Some(A), "waiting"));
    assert!(private.privacy_active);
    assert_eq!(host.game_launch_progress(&private.receipt), None);
    host.set_private(false);
    assert_eq!(host.game_launch_progress(&private.receipt), None);
    let restored = seed(&host, &worker, &peer, row(false, false, Some(A), "failed"));
    assert_eq!(
        host.game_launch_progress(&restored.receipt)
            .map(|p| p.phase),
        Some(LaunchPhase::Failed)
    );
    worker.shutdown();
    assert_eq!(host.game_launch_progress(&restored.receipt), None);
}

#[test]
fn readiness_badges_follow_only_owned_slots_under_the_current_scope() {
    let (host, worker, peer) = pair();
    let mut local = owned(A);
    local["canConnectQr"] = json!(false);
    local["canSaveRiotSession"] = json!(true);
    local["localOnly"] = json!(true);
    let outsider = json!({"id":"account-1d3c03b4-18b5-4e06-9cee-e13b6bdd5afe",
                         "owned":false,"canConnectQr":true});
    let mut reusable = owned(B);
    reusable["canConnectQr"] = json!(true);
    reusable["canSaveRiotSession"] = json!(true);
    let first = seed(
        &host,
        &worker,
        &peer,
        state(
            false,
            vec![local.clone(), outsider.clone(), reusable.clone()],
            None,
            false,
        ),
    );
    assert_eq!(
        host.account_readiness(&first.receipt, 0),
        Some(AccountReadiness::LocalOnly)
    );
    assert_eq!(
        host.account_readiness(&first.receipt, 1),
        Some(AccountReadiness::ReusableSession)
    );
    assert_eq!(host.account_readiness(&first.receipt, 2), None);
    assert_eq!(
        ProductGate::default().account_readiness(&first.receipt, 0),
        None
    );

    reusable["canConnectQr"] = json!(false);
    reusable["sessionStatus"] = json!("reauth_required");
    let changed = seed(
        &host,
        &worker,
        &peer,
        state(
            false,
            vec![local.clone(), outsider, reusable.clone()],
            None,
            false,
        ),
    );
    assert_eq!(
        host.account_readiness(&first.receipt, 1),
        Some(AccountReadiness::SignInRequired)
    );
    assert_eq!(
        host.account_readiness(&changed.receipt, 1),
        Some(AccountReadiness::SignInRequired)
    );

    let reordered = seed(
        &host,
        &worker,
        &peer,
        state(false, vec![reusable.clone(), local.clone()], None, false),
    );
    assert_eq!(host.account_readiness(&changed.receipt, 1), None);
    assert_eq!(
        host.account_readiness(&reordered.receipt, 0),
        Some(AccountReadiness::SignInRequired)
    );
    let streamer = seed(
        &host,
        &worker,
        &peer,
        state(false, vec![reusable, local.clone()], None, true),
    );
    assert_eq!(host.account_readiness(&reordered.receipt, 0), None);
    assert_eq!(host.account_readiness(&streamer.receipt, 0), None);
    let locked = seed(&host, &worker, &peer, state(true, vec![], None, false));
    assert_eq!(host.account_readiness(&locked.receipt, 0), None);

    host.set_private(true);
    let private = seed(
        &host,
        &worker,
        &peer,
        state(false, vec![local.clone()], None, false),
    );
    assert_eq!(host.account_readiness(&private.receipt, 0), None);
    host.set_private(false);
    assert_eq!(host.account_readiness(&private.receipt, 0), None);
    let fresh = seed(
        &host,
        &worker,
        &peer,
        state(false, vec![local], None, false),
    );
    assert_eq!(
        host.account_readiness(&fresh.receipt, 0),
        Some(AccountReadiness::LocalOnly)
    );
    worker.shutdown();
    assert_eq!(host.account_readiness(&fresh.receipt, 0), None);
}

fn confirmed_lock() -> Value {
    let mut reply = state(true, vec![], None, false);
    reply["gameDetected"] = json!(false);
    reply["gameLaunchUpdate"] = Value::Null;
    // A prior game request may still be pending; lock does not close a game.
    reply["gameLaunchPending"] = json!(true);
    reply["riotClient"] = json!({"detected":false,"label":"Not detected","game":""});
    reply["settings"]["riotApiConfigured"] = json!(false);
    reply
}

#[test]
fn vault_lock_admission_revokes_old_reads_and_preserves_only_locked_authority() {
    let (host, worker, peer) = pair();
    let (foreign, unused, foreign_peer) = pair();
    let current = seed(
        &host,
        &worker,
        &peer,
        state(false, vec![owned(A)], Some(A), false),
    );
    let unrelated = seed(
        &foreign,
        &unused,
        &foreign_peer,
        state(false, vec![owned(A)], Some(A), false),
    );
    assert!(host.lock_vault(&unrelated.receipt).is_err());
    let old_account = host.account_activity(&current.receipt, 0).unwrap();
    let ticket = host.lock_vault(&current.receipt).unwrap();
    assert!(host.lock_unconfirmed());
    assert!(host.snapshot().is_err());
    assert!(host.lock_vault(&current.receipt).is_err());
    assert!(host.account_readiness(&current.receipt, 0).is_none());
    assert!(host.complete(worker.run(old_account)).is_none());
    assert!(
        peer.requests.try_recv().is_err(),
        "revoked request never touched its pipe"
    );
    let reply = peer.execute(&worker, ticket, |wire| {
        assert_eq!(wire["command"], "lock");
        assert_eq!(wire["payload"], json!({}));
        confirmed_lock()
    });
    let Some(Ok(Observation::Snapshot(s))) = host.complete(reply) else {
        panic!("redacted configuration must confirm the lock");
    };
    assert_eq!(s.vault, Vault::Locked);
    assert_eq!(s.owned_account_count, 0);
    assert!(s.active_account.is_none());
    assert!(!host.lock_unconfirmed());
    assert!(host.account_activity(&current.receipt, 0).is_err());
    assert!(host.lock_vault(&s.receipt).is_err());
    assert!(host.locked_session().is_ok());
}

#[test]
fn unconfirmed_lock_never_reopens_snapshot_admission_on_the_same_transport() {
    let mut bad_locks = vec![state(false, vec![owned(A)], Some(A), false)];
    for (field, raw) in [
        ("gameDetected", json!(true)),
        ("gameLaunchUpdate", json!({"game":"VALORANT"})),
        ("accounts", json!([owned(A)])),
        ("riotClient", json!({"detected":true})),
        (
            "settings",
            json!({"streamerMode":false,"riotApiConfigured":true}),
        ),
    ] {
        let mut bad = confirmed_lock();
        bad[field] = raw;
        bad_locks.push(bad);
    }
    for bad in bad_locks {
        let (host, worker, peer) = pair();
        let s = seed(
            &host,
            &worker,
            &peer,
            state(false, vec![owned(A)], Some(A), false),
        );
        let ticket = host.lock_vault(&s.receipt).unwrap();
        let reply = peer.execute(&worker, ticket, |_| bad);
        assert!(matches!(
            host.complete(reply),
            Some(Err(BridgeError::InvalidResponse))
        ));
        host.invalidate();
        host.set_private(true);
        host.set_private(false);
        assert!(host.lock_unconfirmed());
        assert!(host.snapshot().is_err() && host.locked_session().is_err());
        assert!(host.lock_vault(&s.receipt).is_err());
        assert!(peer.requests.try_recv().is_err());
    }
}

#[cfg(feature = "product-read-ui")]
#[test]
fn locked_startup_transport_refuses_both_product_writers_before_wire() {
    let (gate, worker, peer) = pair();
    let mut initial = state(false, vec![owned(A)], Some(A), false);
    initial["settings"]["reduceMotion"] = json!(false);
    let snap = seed(&gate, &worker, &peer, initial);
    let setting = gate
        .set_reduce_motion(&snap.receipt, SetReduceMotion::new(true))
        .unwrap();
    assert!(matches!(
        gate.complete(worker.run_locked_only(setting)),
        Some(Err(BridgeError::Remote(RemoteError::PermissionDenied)))
    ));
    // A real locked-startup Reader cannot have this unlocked snapshot:
    // create a fresh synthetic scope to prove the transport itself refuses.
    let snap = seed(&gate, &worker, &peer, {
        let mut reply = state(false, vec![owned(A)], Some(A), false);
        reply["settings"]["reduceMotion"] = json!(false);
        reply
    });
    let lock = gate.lock_vault(&snap.receipt).unwrap();
    assert!(matches!(
        gate.complete(worker.run_locked_only(lock)),
        Some(Err(BridgeError::Remote(RemoteError::PermissionDenied)))
    ));
    assert!(gate.snapshot().is_err());
    assert!(peer.requests.try_recv().is_err());
}
