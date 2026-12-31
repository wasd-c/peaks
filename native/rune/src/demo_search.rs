//! The preview search uses the production-shaped wire and codec with an
//! in-process, deterministic peer. It never opens a network or spawns a child.

use crate::preview_follow::{self, Ticket};
use crate::preview_accounts::{AccountJob, AccountResult, Operation, Population, scoped_account_fixture, fixture_case};
use peaks_rune::{
    bridge_client::{BridgeClient, BridgeError},
    bridge_commands::BridgeCommand,
    bridge_json::JsonBridgeCodec,
    identity_projection::WireIdentity,
    read_frame, write_frame,
};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    io::{BufReader, PipeReader, PipeWriter, pipe},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering},
        mpsc::{self, SyncSender, TrySendError},
    },
    thread,
    time::{Duration,Instant},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SearchHit {
    id: WireIdentity,
    pub name: String,
    pub region: String,
    pub current: String,
    pub peak: String,
    pub history: Arc<[crate::player_history::Match]>,
}

fn display(value: &Value, key: &str, required: bool) -> Result<String, BridgeError> {
    let text = match value.get(key) {
        Some(Value::String(text)) => text.as_str(),
        Some(Value::Null) | None if !required => "",
        _ => return Err(BridgeError::InvalidResponse),
    };
    if (required && text.trim().is_empty())
        || text.chars().count() > 128
        || text.chars().any(char::is_control)
    {
        return Err(BridgeError::InvalidResponse);
    }
    Ok(text.into())
}

fn search_hits(value: Value) -> Result<Vec<SearchHit>, BridgeError> {
    project_hits(value, false)
}

fn project_hits(value: Value, include_history: bool) -> Result<Vec<SearchHit>, BridgeError> {
    let list = value.as_array().ok_or(BridgeError::InvalidResponse)?;
    if list.len() > 50 {
        return Err(BridgeError::InvalidResponse);
    }
    let mut identities = HashSet::new();
    let mut visible = Vec::with_capacity(list.len());
    for hit in list {
        if !hit.is_object() {
            return Err(BridgeError::InvalidResponse);
        }
        let id = hit["id"].as_str().and_then(WireIdentity::parse).ok_or(BridgeError::InvalidResponse)?;
        let name = display(hit, "riotId", true)?;
        let history = if include_history { crate::player_history::project(hit, &name) } else { Arc::default() };
        let safe = SearchHit {
            id,
            name,
            history,
            region: display(hit, "region", false)?,
            current: display(hit, "currentRank", false)?,
            peak: display(hit, "peakRank", false)?,
        };
        if identities.insert(safe.id.clone()) {
            visible.push(safe);
        }
    }
    Ok(visible)
}

fn valid_query(query: &str) -> bool {
    !query.is_empty()
        && query.chars().count() <= 128
        && !query.chars().any(char::is_control)
}

const TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Clone,Copy,Default)]
pub(crate) struct FixtureBoot {
    pub preferences: crate::preview_app_preferences::Preferences,
    pub auto_lock: crate::preview_privacy_settings::Interval,
    pub population: Population,
    pub recap: crate::post_match_preview::FixtureTimeline,
}

struct SearchBridge(BridgeClient<JsonBridgeCodec>, Arc<AtomicU8>, Arc<AtomicU64>);

impl SearchBridge {
    #[cfg(test)]
    fn new(locked: bool) -> Result<Self, BridgeError> {
        Self::with_gate(Arc::new(AtomicBool::new(locked)),preview_follow::Fixture::default())
    }

    #[cfg(test)]
    fn with_gate(locked: Arc<AtomicBool>, followed:preview_follow::Fixture) -> Result<Self, BridgeError> {
        Self::with_epoch(locked,followed,Arc::new(AtomicU64::new(0)), FixtureBoot::default())
    }
    fn with_epoch(locked:Arc<AtomicBool>,followed:preview_follow::Fixture,epoch:Arc<AtomicU64>,
        boot:FixtureBoot)->Result<Self,BridgeError> {
        let captured=Arc::new(AtomicU64::new(0));
        let peer_captured=Arc::clone(&captured);
        let (worker_input, requests) = pipe().map_err(|_| BridgeError::Unavailable)?;
        let (responses, worker_output) = pipe().map_err(|_| BridgeError::Unavailable)?;
        let scene = Arc::new(AtomicU8::new(0));
        let peer_scene = scene.clone();
        thread::Builder::new()
            .name("peaks-fixture-wire".into())
            .spawn(move || serve(worker_input, worker_output, locked, peer_scene, followed, epoch, peer_captured,boot))
            .map_err(|_| BridgeError::Unavailable)?;
        // Dropping/shutting down the client drops the request pipe: the
        // synthetic worker observes EOF and closes the response pipe.
        BridgeClient::start(BufReader::new(responses), requests, || {}, JsonBridgeCodec)
            .map(|wire| Self(wire, scene,captured))
    }

    fn search(&self, query: &str) -> Result<Vec<SearchHit>, BridgeError> {
        self.search_reply(query).and_then(search_hits)
    }

    fn profile(&self, query: &str) -> Result<Vec<SearchHit>, BridgeError> {
        self.search_reply(query).and_then(|wire| project_hits(wire, true))
    }

    fn search_reply(&self, query: &str) -> Result<Value, BridgeError> {
        if !valid_query(query) {
            return Err(BridgeError::InvalidRequest);
        }
        self.0.request(BridgeCommand::Search, &json!({"query": query}), TIMEOUT)
    }
}

// Preview-only secondary search surface: reuses existing synthetic roster
// identities. Missing rank and region stay missing, just as on the wire.
fn find_in_demo_roster(query:&str)->Vec<Value> {
    use crate::live_preview::Scene;
    for (scene_no,scene) in [Scene::Valorant,Scene::League,Scene::Tft].into_iter().enumerate() {
        let Some(fixture)=scene.fixture() else {continue;};
        let Some(teams)=fixture["teams"].as_array() else {continue;};
        for (team_no,team) in teams.iter().enumerate() {
            let Some(players)=team["players"].as_array() else {continue;};
            for (index,player) in players.iter().enumerate() {
                let Some(name)=player.get("riotId").unwrap_or(&player["name"]).as_str() else {continue;};
                if name.to_lowercase()==query {
                    return vec![json!({"id":format!("demo-live-{scene_no}-{team_no}-{index}"),
                        "riotId":name,"region":player["region"],
                        "currentRank":player["rank"],"peakRank":player["peakRank"]})];
                }
            }
        }
    }
    Vec::new()
}

fn send_reply(output:&Mutex<PipeWriter>, reply:&Value)->bool {
    serde_json::to_string(reply).ok().is_some_and(|line| {
        output.lock().ok().is_some_and(|mut writer| write_frame(&mut *writer,&line).is_ok())
    })
}
fn serve(input: PipeReader, output: PipeWriter, gate: Arc<AtomicBool>, scene: Arc<AtomicU8>, followed:preview_follow::Fixture,
    epoch:Arc<AtomicU64>, captured:Arc<AtomicU64>, boot:FixtureBoot) {
    let FixtureBoot{preferences,auto_lock,population,recap}=boot;
    use crate::preview_account_enrollment::{Dispatch,Fixture};
    let enrollment=Arc::new(Mutex::new(Fixture::default()));
    let output=Arc::new(Mutex::new(output));
    let mut input = BufReader::new(input);
    let Ok(fixtures) = serde_json::from_str::<Value>(include_str!("../fixtures/bridge-contract.json")) else {
        return;
    };
    let Some(unicode) = fixture_case(&fixtures, "unicode-search", 1) else { return };
    let unicode = &unicode["result"];
    let mut settings=crate::preview_privacy_settings::Fixture::default();
    let mut preferences=preferences;
    let _=settings.update(false,&auto_lock.payload());
    let mut active_account=population.seeded().then_some(0);
    let mut edited=crate::preview_account_edit_peer::Changes::default();
    let account_fixture = |fixtures:&Value,command:&str,payload:&Value,locked:bool,id:u64|
        scoped_account_fixture(fixtures,command,payload,locked,id,population);
    let history = serde_json::from_str::<Value>(include_str!("../fixtures/player-history.json")).unwrap_or(Value::Null);
    while let Ok(Some(line)) = read_frame(&mut input) {
        let Ok(request) = serde_json::from_str::<Value>(&line) else { continue };
        let Some(id) = request["id"].as_u64() else { continue };
        let Some(command) = request["command"].as_str() else { continue };
        let locked = gate.load(Ordering::Acquire);
        let payload = &request["payload"];
        let enrollment_origin=captured.load(Ordering::Acquire);
        let target=payload["accountId"].as_str().and_then(crate::preview_account_edit::AccountKey::from_wire);
        if matches!(BridgeCommand::from_wire(command),Some(BridgeCommand::SetAccountIcon|BridgeCommand::RemoveAccount)) {
            let denied=||json!({"id":id,"errorType":"PermissionError","error":"Unlock Peaks to continue"});
            let mut answer=denied();
            if !locked && enrollment_origin==epoch.load(Ordering::Acquire) {
                let mut base=account_fixture(&fixtures,BridgeCommand::State.as_wire(),&json!({}),false,id)["result"].take();
                base["activeAccountId"]=json!(active_account.and_then(crate::preview_account_launch::wire_account));
                if let Ok(model)=enrollment.lock(){model.append_state(&mut base,false);}
                let mut next=edited.clone();
                answer=match next.apply(command,payload,&mut base,false,crate::account_nickname::normalize_nickname) {
                    Ok(()) if !gate.load(Ordering::Acquire) && enrollment_origin==epoch.load(Ordering::Acquire)=>{
                        edited=next;
                        if let Some(key)=target && edited.removed(key) && active_account==Some(key.index()){active_account=None;}
                        json!({"id":id,"result":base})
                    }
                    Ok(())=>denied(),
                    Err(_)=>json!({"id":id,"errorType":"ValueError","error":"Invalid isolated edit"}),
                };
            }
            if !send_reply(&output,&answer){break;} continue;
        }
        if target.is_some_and(|key|edited.removed(key)) {
            if !send_reply(&output,&json!({"id":id,"errorType":"ValueError","error":"Account not in preview catalog"})){break;}
            continue;
        }
        let dispatch=enrollment.lock().map(|mut model| {
            model.dispatch(id,command,payload,locked || enrollment_origin!=epoch.load(Ordering::Acquire))
        });
        match dispatch {
            Ok(Dispatch::Unhandled)=>{},
            Ok(Dispatch::Reply(reply))=>{
                if !send_reply(&output,&reply){break;}
                continue;
            },
            Ok(Dispatch::Deferred(work))=>{
                let later_enrollment=Arc::clone(&enrollment);
                let later_output=Arc::clone(&output);
                let later_gate=Arc::clone(&gate);
                let later_epoch=Arc::clone(&epoch);
                let mut base=account_fixture(&fixtures,BridgeCommand::State.as_wire(),&json!({}),false,id);
                settings.append_state(&mut base);
                preferences.append(&mut base);
                base["result"]["activeAccountId"]=json!(active_account.and_then(crate::preview_account_launch::wire_account));
                edited.stamp(&mut base["result"]);
                let base=base["result"].take();
                if thread::Builder::new().name("peaks-fixture-enroll".into()).spawn(move || {
                    thread::sleep(Duration::from_millis(work.delay_ms()));
                    if let Ok(mut model)=later_enrollment.lock() {
                        let reject=later_gate.load(Ordering::Acquire)||enrollment_origin!=later_epoch.load(Ordering::Acquire);
                        if reject {model.invalidate_pending();}
                        if let Some(mut reply)=model.settle(work,reject) {
                            model.merge_ack_state(&mut reply,base,reject);
                            drop(model);
                            send_reply(&later_output,&reply);
                        }
                    }
                }).is_err() {
                    if let Ok(mut model)=enrollment.lock() {
                        model.invalidate_pending();
                        if let Some(reply)=model.settle(work,true) {send_reply(&output,&reply);}
                    }
                }
                continue;
            }
            Err(_)=>break,
        }
        let effective_account=if enrollment.lock().ok().is_some_and(|fixture|fixture.new_account_active()) {Some(3)} else {active_account};
        let canonical_only = matches!(BridgeCommand::from_wire(command),
            Some(BridgeCommand::LaunchFavoriteGame | BridgeCommand::ConnectRiotClient |
                BridgeCommand::CopyTotp | BridgeCommand::SignOutRiot | BridgeCommand::Activity));
        let mut reply = if !population.seeded() && canonical_only {
            json!({"id":id,"errorType":"ValueError","error":"No seeded accounts in this isolated scenario"})
        } else if matches!(BridgeCommand::from_wire(command),Some(BridgeCommand::ToggleWatchlist | BridgeCommand::ToggleFollow)) {
            followed.toggle(&fixtures,&gate,payload,id,population)
        } else if command == BridgeCommand::Activity.as_wire()
            && crate::preview_account_edit::AccountKey::from_index(0).is_some_and(|key| edited.removed(key)) {
            json!({"id":id,"errorType":"ValueError","error":"Account not in preview catalog"})
        } else if command == BridgeCommand::Activity.as_wire() {
            use crate::post_match_preview::{FixtureTimeline,Sample,apply_fixture,apply_fixture_with_timeline};
            if locked { account_fixture(&fixtures, BridgeCommand::AccountActivity.as_wire(), payload, locked, id) }
            else {
                let mut reply=account_fixture(&fixtures, BridgeCommand::State.as_wire(), &json!({}), locked, id);
                let step=match scene.load(Ordering::Acquire) {
                    128=>Some(Sample::Live),129=>Some(Sample::AwaitingRecord),130=>Some(Sample::Recorded),_=>None
                };
                if !step.is_some_and(|step|match recap {
                    FixtureTimeline::Present=>apply_fixture(&mut reply["result"],step),
                    FixtureTimeline::Unavailable=>apply_fixture_with_timeline(&mut reply["result"],step,recap),
                }) {
                    reply=json!({"id":id,"errorType":"ValueError","error":"Unsupported demo match stage"});
                }
                reply
            }
        } else if command==BridgeCommand::CopyTotp.as_wire() {
            let mut state=account_fixture(&fixtures,BridgeCommand::State.as_wire(),&json!({}),locked,id);
            settings.append_state(&mut state);
            let seconds=state["result"]["settings"]["clipboardClearSeconds"].as_u64().unwrap_or(15);
            crate::preview_totp_delivery::fixture_reply(id,payload,locked,seconds,state["result"].take())
        } else if command == BridgeCommand::SignOutRiot.as_wire() {
            if locked { account_fixture(&fixtures, BridgeCommand::AccountActivity.as_wire(), payload, locked, id) }
            else if payload["accountId"].as_str().and_then(crate::preview_account_launch::parse_account)==active_account
                && active_account.is_some() && payload["closeGame"]==false {
                    active_account=None;
                    json!({"id":id,"result":{"locked":false,"activeAccountId":null,"operationNotice":"Signed out of Riot Client"}})
            } else {json!({"id":id,"errorType":"ValueError","error":"Unsupported demo sign-out"})}
        } else if let Some(reply)=crate::preview_account_launch::fixture_reply(id,command,payload,locked,effective_account,edited.favorite(target).launch_mode(Some(preferences.mode),false)) {
            if let Some(account)=reply["result"]["openedAccountId"].as_str().and_then(crate::preview_account_launch::parse_account) {
                active_account=Some(account);
                if let Ok(mut fixture)=enrollment.lock(){fixture.mark_canonical_active();}
            }
            reply
        } else if command == BridgeCommand::Settings.as_wire() {
            if locked { crate::preview_privacy_settings::Error::Locked.wire_error(id) }
            else if let Ok(next)=preferences.updated(payload) {
                match settings.update(locked, payload) {
                    Ok(()) => {preferences=next;account_fixture(&fixtures, BridgeCommand::State.as_wire(), payload, locked, id)},
                    Err(error) => error.wire_error(id),
                }
            } else {
                json!({"id":id,"errorType":"ValueError","error":"Choose a valid desktop preference"})
            }
        } else if locked && command == BridgeCommand::LockedRiotStatus.as_wire() {
            crate::preview_accounts::locked_status_fixture(&fixtures, id, effective_account.is_some())
        } else if command != BridgeCommand::Search.as_wire() {
            let mut reply=account_fixture(&fixtures, command, payload, locked, id);
            if !locked && population.seeded() && command == BridgeCommand::State.as_wire() {
                let active=crate::live_preview::Scene::from_u8(scene.load(Ordering::Acquire));
                if let Some(match_state)=active.fixture() {
                    if let Some(state)=reply.get_mut("result") {
                        state["gameDetected"]=json!(true);
                        state["riotClient"]["detected"]=json!(true);
                        state["currentMatch"]=match_state;
                    }
                }
            }
            if command==BridgeCommand::State.as_wire() { followed.append_state(&mut reply,locked); }
            reply
        } else if locked {
            fixture_case(&fixtures, "unlock-required", id).unwrap_or_else(|| {
                json!({"id": id, "errorType":"PermissionError","error":"Unlock Peaks to continue"})
            })
        } else if let Some(query) = payload["query"].as_str().map(str::trim).filter(|q| valid_query(q)) {
            let query = query.to_lowercase();
            let matches: Vec<_> = crate::PLAYERS.iter().enumerate()
                .filter(|(_, player)| player.name.to_lowercase() == query)
                .map(|(index, p)| json!({"id": preview_follow::WIRE_IDS[index], "riotId": p.name, "region": p.region, "currentRank": p.current, "peakRank": p.peak}))
                .collect();
            let mut result = if query == "雪éclair#kr" { unicode.clone() }
                else if matches.is_empty() { json!(find_in_demo_roster(&query)) }
                else { json!(matches) };
            if let Some(hits) = result.as_array_mut() {
                for hit in hits { crate::player_history::add_to_fixture(&history, hit); }
            }
            json!({"id": id, "result": result})
        } else {
            json!({"id": id, "errorType": "ValueError", "error": "Invalid fixture query"})
        };
        settings.append_state(&mut reply);
        preferences.append(&mut reply);
        if !locked && matches!(BridgeCommand::from_wire(command),Some(BridgeCommand::State | BridgeCommand::Settings))
            && let Some(data) = reply.get_mut("result").and_then(Value::as_object_mut) {
            data.insert("activeAccountId".into(),json!(active_account.and_then(crate::preview_account_launch::wire_account)));
        }
        if matches!(BridgeCommand::from_wire(command),Some(BridgeCommand::State|BridgeCommand::Settings))
            && let Some(state)=reply.get_mut("result") && let Ok(fixture)=enrollment.lock() {
            fixture.append_state(state,locked);
        }
        if let Some(state)=reply.get_mut("result") {edited.stamp(state);}
        if !send_reply(&output,&reply){break;}
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Query {
    pub id: u64,
    pub text: String,
}

pub(crate) enum Job {
    Search(Query),
    Profile(crate::player_preview::Request),
    Account(AccountJob),
    Edit(crate::account_view::EditJob),
    Follow(Ticket),
    Enroll(crate::preview_account_enrollment::Ticket),
    EnrollCancel(crate::preview_account_enrollment::Ticket),
    SessionTask(crate::preview_enrollment_flow::SessionTask),
    SessionTaskCancel,
    CopyTotp(crate::preview_totp_flow::Ticket),
}

pub(crate) enum Completion {
    Search(Query, Result<Vec<SearchHit>, BridgeError>),
    Profile(crate::player_preview::Request,Result<Vec<SearchHit>,BridgeError>),
    Account(AccountJob, Result<AccountResult, BridgeError>),
    Edit(crate::account_view::EditJob,Result<Value,BridgeError>),
    Follow(Ticket,Result<Vec<usize>,BridgeError>),
    Enroll(crate::preview_account_enrollment::Ticket,Result<Value,BridgeError>),
    EnrollCancel(crate::preview_account_enrollment::Ticket,Result<Value,BridgeError>),
    SessionTask(crate::preview_enrollment_flow::SessionTask,Result<(),BridgeError>),
    CopyTotp(crate::preview_totp_flow::Ticket,Result<u64,BridgeError>),
}

pub(crate) struct DemoWorker(SyncSender<Job>);

impl DemoWorker {
    pub fn start(
        gate: Arc<AtomicBool>, followed: preview_follow::Fixture,
        epoch:Arc<AtomicU64>, totp:crate::preview_totp_flow::Host,
        boot:FixtureBoot,
        on_result: impl Fn(Completion) + Send + Sync + 'static,
    ) -> Result<Self, BridgeError> {
        let (tx, rx) = mpsc::sync_channel::<Job>(4);
        thread::Builder::new()
            .name("peaks-fixture-dispatch".into())
            .spawn(move || {
                let bridge = SearchBridge::with_epoch(gate.clone(),followed,epoch.clone(),boot);
                let on_result=Arc::new(on_result);
                let clock=Instant::now();
                loop {
                    let until=totp.lock().ok().and_then(|mut delivery| {
                        delivery.poll(clock.elapsed());
                        delivery.pending().map(|ticket|ticket.deadline().saturating_sub(clock.elapsed()))
                    });
                    let job=if let Some(delay)=until {
                        match rx.recv_timeout(delay) {
                            Ok(job)=>job,
                            Err(mpsc::RecvTimeoutError::Disconnected)=>break,
                            Err(mpsc::RecvTimeoutError::Timeout)=>continue,
                        }
                    } else {let Ok(job)=rx.recv() else {break;};job};
                    let bridge = bridge.as_ref().map_err(|err| *err);
                    let completed = match job {
                        Job::Edit(job)=>{
                            let answer=bridge.and_then(|client|{
                                if job.epoch!=epoch.load(Ordering::Acquire)||gate.load(Ordering::Acquire){return Err(BridgeError::Unavailable);}
                                let (command,payload)=job.ticket.request();
                                client.2.store(job.epoch,Ordering::Release);
                                client.0.request(command,&payload,TIMEOUT)
                            });
                            Completion::Edit(job,answer)
                        }
                        Job::Enroll(ticket) => {
                            let queued=bridge.and_then(|client| {
                                let (command,payload)=ticket.request();
                                client.2.store(ticket.epoch,Ordering::Release);
                                client.0.enqueue(command,&payload,TIMEOUT)
                            });
                            match queued {
                                Err(error)=>Completion::Enroll(ticket,Err(error)),
                                Ok(call)=>{
                                    let callback=Arc::clone(&on_result);
                                    if thread::Builder::new().name("peaks-enroll-reply".into()).spawn(move ||
                                        callback(Completion::Enroll(ticket,call.wait()))
                                    ).is_ok(){continue;}
                                    Completion::Enroll(ticket,Err(BridgeError::TimedOut))
                                }
                            }
                        }
                        Job::EnrollCancel(ticket)=>{
                            let (command,payload)=crate::preview_account_enrollment::cancel_request();
                            let result=bridge.and_then(|client|client.0.request(command,&payload,TIMEOUT));
                            Completion::EnrollCancel(ticket,result)
                        }
                        Job::SessionTask(task)=>{
                            let queued=bridge.and_then(|client| {
                                let (command,payload)=task.request();
                                client.2.store(task.epoch,Ordering::Release);
                                client.0.enqueue(command,&payload,TIMEOUT)
                            });
                            match queued {
                                Err(error)=>Completion::SessionTask(task,Err(error)),
                                Ok(call)=>{
                                    let callback=Arc::clone(&on_result);
                                    if thread::Builder::new().name("peaks-session-reply".into()).spawn(move ||
                                        callback(Completion::SessionTask(task,call.wait().and_then(|value|task.project(&value))))
                                    ).is_ok(){continue;}
                                    Completion::SessionTask(task,Err(BridgeError::TimedOut))
                                }
                            }
                        }
                        Job::SessionTaskCancel=>{
                            let (command,payload)=crate::preview_account_enrollment::cancel_request();
                            // The pending slot is freed only by the original terminal reply.
                            let _=bridge.and_then(|client|client.0.request(command,&payload,TIMEOUT));
                            continue;
                        }
                        Job::CopyTotp(ticket)=>{
                            let (command,payload)=ticket.request.request();
                            let result=bridge.and_then(|client|client.0.request(command,&payload,TIMEOUT))
                                .and_then(|value|crate::preview_totp_delivery::Receipt::project(value, |state|
                                    Operation::Snapshot.project(state).and_then(|result|match result {
                                        AccountResult::Snapshot(_)=>Ok(()),
                                        _=>Err(BridgeError::InvalidResponse),
                                    })
                                )).and_then(|receipt| {
                                    let mut delivery=totp.lock().map_err(|_|BridgeError::Unavailable)?;
                                    let now=clock.elapsed();
                                    let stale=gate.load(Ordering::Acquire)||ticket.epoch!=epoch.load(Ordering::Acquire);
                                    let copied=delivery.copy(ticket.request,&receipt,now,stale)?;
                                    Ok(copied.deadline().saturating_sub(now).as_secs())
                                });
                            Completion::CopyTotp(ticket,result)
                        }
                        Job::Search(query) => {
                            let result = bridge.and_then(|client| client.search(&query.text));
                            Completion::Search(query, result)
                        }
                        Job::Follow(ticket) => {
                            let answer=bridge.and_then(|client| {
                                let (command,payload)=preview_follow::wire(ticket.intent)?;
                                client.1.store(0,Ordering::Release);
                                let value=client.0.request(command,&payload,TIMEOUT)?;
                                preview_follow::project(&value)
                            });
                            Completion::Follow(ticket,answer)
                        }
                        Job::Profile(job) => {
                            let outcome = bridge.and_then(|client| client.profile(&job.query.text));
                            Completion::Profile(job,outcome)
                        }
                        Job::Account(job) => {
                            let (command, payload) = job.operation.request();
                            let result = bridge
                                .and_then(|client| {
                                    let scene=match job.operation { Operation::LiveSnapshot(s)=>s as u8,
                                        Operation::DemoActivity(stage)=>match stage {
                                            crate::post_match_preview::Sample::Live=>128,
                                            crate::post_match_preview::Sample::AwaitingRecord=>129,
                                            crate::post_match_preview::Sample::Recorded=>130,
                                        },_=>0 };
                                    client.1.store(scene, Ordering::Release);
                                    client.0.request(command, &payload, TIMEOUT)
                                })
                                .and_then(|value| job.operation.project(value));
                            Completion::Account(job, result)
                        }
                    };
                    on_result(completed);
                }
            })
            .map_err(|_| BridgeError::Unavailable)?;
        Ok(Self(tx))
    }

    pub fn submit(&self, job: Job) -> Result<(), BridgeError> {
        self.0.try_send(job).map_err(|err| match err {
            TrySendError::Full(_) => BridgeError::Overloaded,
            TrySendError::Disconnected(_) => BridgeError::Unavailable,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use peaks_rune::bridge_client::RemoteError;

    #[test]
    fn search_round_trips_the_existing_unicode_fixture_over_a_real_pipe() {
        let bridge = SearchBridge::new(false).unwrap();
        let hits = bridge.search(" 雪Éclair#KR ").unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].name, "雪Éclair#KR");
        assert_eq!(hits[0].region, "KR");
        assert_eq!(hits[0].current, "Ascendant 1 · 48 RR");
    }

    #[test]
    fn synthetic_names_are_case_insensitive_and_unknown_names_are_empty() {
        let bridge = SearchBridge::new(false).unwrap();
        assert_eq!(bridge.search("QUIETLY#EUW").unwrap()[0].name, "quietly#EUW");
        assert_eq!(bridge.search("absent#DEMO").unwrap().len(), 0);
    }

    #[test]
    fn locked_and_invalid_queries_have_distinct_safe_failures() {
        let bridge = SearchBridge::new(true).unwrap();
        assert_eq!(bridge.search("雪Éclair#KR"), Err(BridgeError::Remote(RemoteError::PermissionDenied)));
        assert_eq!(bridge.search("bad\nquery"), Err(BridgeError::InvalidRequest));
        assert_eq!(bridge.search(&"x".repeat(129)), Err(BridgeError::InvalidRequest));
    }

    #[test]
    fn results_do_not_expose_unapproved_wire_fields() {
        let raw = json!([
            {"id":"opaque-test-1", "riotId":"Player#FAKE", "apiKey":"do not render"},
            {"id":"opaque-test-1", "riotId":"Alias#FAKE"},
        ]);
        let result = search_hits(raw).unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].name, "Player#FAKE");
        assert!(!format!("{result:?}").contains("opaque-test-1"));
        assert_eq!(result[0].region, "");
        assert!(!format!("{result:?}").contains("apiKey"));
        assert_eq!(search_hits(json!([{"riotId":"NoId#FAKE"}])), Err(BridgeError::InvalidResponse));
        assert_eq!(search_hits(json!([{"riotId":"a\nb"}])), Err(BridgeError::InvalidResponse));
    }
}

#[cfg(test)]
mod account_tests {
    use super::*;
    use crate::preview_accounts::Operation;
    use peaks_rune::bridge_client::RemoteError;

    #[test]
    fn changing_the_shared_gate_checks_mode_again_in_the_fixture_peer() {
        let gate = Arc::new(AtomicBool::new(false));
        let bridge = SearchBridge::with_gate(Arc::clone(&gate),preview_follow::Fixture::default()).unwrap().0;
        let dispatch = |op: Operation| {
            let (command, payload) = op.request();
            bridge.request(command, &payload, TIMEOUT)
        };
        let denied = Err(BridgeError::Remote(RemoteError::PermissionDenied));
        assert_eq!(dispatch(Operation::LockedStatus), denied);
        assert!(dispatch(Operation::Activity("account-a")).is_ok());
        gate.store(true, Ordering::Release);
        assert_eq!(dispatch(Operation::Activity("account-a")), denied);
        let fixture = dispatch(Operation::LockedStatus).unwrap();
        assert!(fixture["account"].get("riotId").is_none());
        assert_eq!(
            Operation::PreviewLaunch.project(dispatch(Operation::PreviewLaunch).unwrap()),
            Ok(AccountResult::LaunchUnavailable)
        );
        gate.store(false, Ordering::Release);
        assert_eq!(dispatch(Operation::PreviewLaunch), denied);
    }
}
