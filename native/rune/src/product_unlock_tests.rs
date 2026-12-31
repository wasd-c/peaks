//! Native in-memory Rune + test-only capability + fake Bridge pipes.
//! No product launcher, system clipboard, existing profile, or actual PIN.
use super::*;
use rune::{Key, KeyEvent};
use std::sync::atomic::Ordering;
use std::time::Duration;

const INPUT: &str = "product-unlock-pin";
const PENDING: &str = "product-unlock-pending";
const REJECTED: &str = "product-unlock-rejected";
const UNCERTAIN: &str = "product-unlock-unconfirmed";
const FIXTURE: &str = "7143";
const OTHER_FIXTURE: &str = "8806";

fn session(timeout: Duration) -> (Runtime<ReadSurface>, ProductWorker, Peer) {
    let (gate, worker, peer) = pair_with_host(ProductGate::fixture_unlock(timeout));
    let mut rt = new_runtime(gate, Locale::Fr);
    start(&mut rt, &worker, &peer, true);
    assert!(focussed(&rt.accessibility_json(), INPUT));
    (rt, worker, peer)
}
fn key(rt: &mut Runtime<ReadSurface>, key: Key) {
    rt.key(KeyEvent::from(key));
    rt.step_headless(0.017);
}
fn type_fixture(rt: &mut Runtime<ReadSurface>, fixture: &str) {
    for digit in fixture.chars() {
        key(rt, Key::Text(digit.to_string()));
    }
}
fn attempt(rt: &mut Runtime<ReadSurface>, fixture: &str) {
    type_fixture(rt, fixture);
    key(rt, Key::Enter);
    assert!(rt.find(PENDING).is_some());
    assert!(rt.find(INPUT).is_none());
}
fn assert_pin(wire: &Value, fixture: &str) {
    assert!(wire["command"] == "pin", "wrong operation");
    assert!(
        wire["payload"]
            .as_object()
            .is_some_and(|p| p.len() == 1 && p.get("pin").and_then(Value::as_str) == Some(fixture)),
        "not the expected synthetic payload"
    );
}
fn success_state() -> Value {
    state(false, vec![owned(A)], Some(A), false)
}

#[test]
fn product_unlock_only_exists_for_synthetic_capability_and_unlock_not_create() {
    let (gate, worker, peer) = pair();
    let mut rt = new_runtime(gate, Locale::Fr);
    start(&mut rt, &worker, &peer, true);
    assert!(rt.find(INPUT).is_none());
    assert!(rt.find("product-unlock-submit").is_none());
    assert!(rt.state.take_job().is_none());
    let (gate, worker, peer) = pair_with_host(ProductGate::fixture_unlock(Duration::from_secs(2)));
    let mut rt = new_runtime(gate, Locale::Fr);
    press(&mut rt, "product-refresh");
    receive(&mut rt, &worker, &peer, |_| {
        let mut reply = state(true, vec![], None, false);
        reply["hasPasscode"] = json!(false);
        reply["pinMode"] = json!("create");
        reply
    });
    assert!(rt.find(INPUT).is_none());
    assert!(rt.find("product-unlock-submit").is_none());
    assert!(peer.requests.try_recv().is_err());
}

#[test]
fn masked_native_input_writes_only_on_submit_and_then_can_lock_again() {
    let (mut rt, worker, peer) = session(Duration::from_secs(3));
    rt.paste("9999");
    rt.step_headless(0.017);
    key(&mut rt, Key::Enter);
    assert!(rt.find("product-unlock-invalid").is_some());
    assert!(
        peer.requests.try_recv().is_err(),
        "no clipboard or PIN dispatch"
    );
    type_fixture(&mut rt, FIXTURE);
    let secure = dump(&rt, "secure-fixture-pin-before-submit");
    assert_eq!(keyed(&secure, INPUT).unwrap()["role"], "password-input");
    assert!(!secure.to_string().contains(FIXTURE));
    assert!(
        peer.requests.try_recv().is_err(),
        "typing four digits is not consent to submit"
    );
    key(&mut rt, Key::Enter);
    assert!(rt.find(PENDING).is_some());
    receive(&mut rt, &worker, &peer, |wire| {
        assert_pin(&wire, FIXTURE);
        success_state()
    });
    assert!(rt.find("product-account-0").is_some());
    assert!(rt.find(INPUT).is_none());
    press(&mut rt, "product-lock-vault");
    receive(&mut rt, &worker, &peer, |wire| {
        assert_eq!(wire["command"], "lock");
        confirmed_lock()
    });
    assert!(focussed(&rt.accessibility_json(), INPUT));
    key(&mut rt, Key::Enter);
    assert!(
        rt.find("product-unlock-invalid").is_some(),
        "old PIN was erased"
    );
    assert!(peer.requests.try_recv().is_err());
}

#[test]
fn credential_rejection_allows_retype_only_after_fresh_redacted_locked_state() {
    let (mut rt, worker, peer) = session(Duration::from_secs(3));
    attempt(&mut rt, OTHER_FIXTURE);
    let job = rt.state.take_job().unwrap();
    let result = thread::scope(|ctx| {
        let run = ctx.spawn(|| job.run(&worker));
        let wire = peer.take();
        assert_pin(&wire, OTHER_FIXTURE);
        peer.send(json!({"id":wire["id"],"error":"nonpublic canary","errorType":"ValueError"}));
        let check = peer.take();
        assert!(check["command"] == "state" && check["payload"] == json!({}));
        peer.send(json!({"id":check["id"],"result":state(true,vec![],None,false)}));
        run.join().unwrap()
    });
    finish(&mut rt, result, true);
    let rejected = dump(&rt, "fixture-pin-rejected-and-cleared");
    assert!(rt.find(REJECTED).is_some());
    assert!(focussed(&rejected, INPUT));
    assert!(!rejected.to_string().contains("nonpublic canary"));
    assert!(!rejected.to_string().contains(OTHER_FIXTURE));
    assert!(peer.requests.try_recv().is_err(), "no automatic reattempt");
    attempt(&mut rt, FIXTURE);
    receive(&mut rt, &worker, &peer, |wire| {
        assert_pin(&wire, FIXTURE);
        success_state()
    });
    assert!(rt.find("product-account-0").is_some());
}

#[test]
fn error_after_actual_unlock_terminates_without_presenting_the_roster_or_retry() {
    let (mut rt, worker, peer) = session(Duration::from_secs(3));
    attempt(&mut rt, FIXTURE);
    let job = rt.state.take_job().unwrap();
    let result = thread::scope(|ctx| {
        let run = ctx.spawn(|| job.run(&worker));
        let wire = peer.take();
        assert_pin(&wire, FIXTURE);
        peer.send(json!({"id":wire["id"],"error":"late ValueError","errorType":"ValueError"}));
        let check = peer.take();
        assert_eq!(check["command"], "state");
        peer.send(json!({"id":check["id"],"result":success_state()}));
        run.join().unwrap()
    });
    finish(&mut rt, result, true);
    assert!(peer.aborted.load(Ordering::SeqCst));
    assert!(rt.find(UNCERTAIN).is_some());
    assert!(rt.find(INPUT).is_none());
    assert!(rt.find("product-refresh").is_none());
    assert!(rt.find("product-account-0").is_none());
    assert!(peer.requests.try_recv().is_err());
}

#[test]
fn timed_out_unlock_closes_pipes_and_cannot_accept_late_response() {
    let (mut rt, worker, peer) = session(Duration::from_millis(250));
    attempt(&mut rt, FIXTURE);
    let job = rt.state.take_job().unwrap();
    let (timed_out, id) = thread::scope(|ctx| {
        let run = ctx.spawn(|| job.run(&worker));
        let wire = peer.take();
        assert_pin(&wire, FIXTURE);
        (run.join().unwrap(), wire["id"].clone())
    });
    finish(&mut rt, timed_out, true);
    assert!(rt.find(UNCERTAIN).is_some());
    assert!(peer.aborted.load(Ordering::SeqCst));
    let mut late = serde_json::to_vec(&json!({"id":id,"result":success_state()})).unwrap();
    late.push(b'\n');
    let _ = peer.replies.send(late);
    rt.step_headless(0.017);
    assert!(rt.find("product-account-0").is_none());
    assert!(rt.find("product-refresh").is_none());
    assert!(rt.state.take_job().is_none());
}

#[test]
fn cancel_or_window_blur_rejects_already_received_success_and_closes_transport() {
    for blur in [false, true] {
        let (mut rt, worker, peer) = session(Duration::from_secs(3));
        attempt(&mut rt, FIXTURE);
        let late = response(&mut rt, &worker, &peer, |wire| {
            assert_pin(&wire, FIXTURE);
            success_state()
        });
        assert!(
            !peer.aborted.load(Ordering::SeqCst),
            "ACK is still provisional here"
        );
        if blur {
            rt.update(|s, tx| assert!(s.clear_unlock_for_blur(tx)));
            rt.step_headless(0.017);
        } else {
            press(&mut rt, "product-unlock-cancel");
        }
        finish(&mut rt, late, false);
        assert!(
            peer.aborted.load(Ordering::SeqCst),
            "dropped success must close provisional transport"
        );
        assert!(rt.find("product-account-0").is_none());
        assert!(rt.find(UNCERTAIN).is_some());
        assert!(rt.find(INPUT).is_none());
    }
}
