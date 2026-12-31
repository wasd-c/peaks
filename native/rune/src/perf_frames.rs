//! Opt-in timing for the isolated synthetic preview. No timer, input injection,
//! content capture or per-frame I/O. Only normal native shutdown commits a report.
use crate::Shell;
use rune::{App, FrameEncoded, FrameOutcome, FramePresented, time::Instant};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::io::{BufWriter, Write};
use std::path::PathBuf;

const LIMIT: usize = 8192;

#[derive(Default)]
struct Trace {
    frames: Vec<(FrameEncoded, Option<Instant>)>,
    feedback: Vec<FramePresented>,
    actions: Vec<(u32, Instant)>,
    overflow: bool,
}

thread_local! {
    static TRACE: RefCell<Option<Trace>> = const { RefCell::new(None) };
}

/// Only call from the fixture's UI handlers. These are handler timestamps,
/// not OS input times; success is checked separately by the semantic driver.
pub(crate) fn mark(id: u32) {
    TRACE.with_borrow_mut(|slot| {
        if let Some(trace) = slot {
            if trace.actions.len() < LIMIT {
                trace.actions.push((id, Instant::now()));
            } else {
                trace.overflow = true;
            }
        }
    });
}

pub(crate) fn attach(app: App<Shell>, out: PathBuf) -> App<Shell> {
    let origin = Instant::now();
    TRACE.set(Some(Trace::default()));
    app.on_frame_encoded(|frame| {
        TRACE.with_borrow_mut(|slot| {
            if let Some(t) = slot {
                if t.frames.len() < LIMIT {
                    t.frames.push((frame.clone(), rune::last_input()));
                } else {
                    t.overflow = true;
                }
            }
        })
    })
    .on_frame_presented(|frame| {
        TRACE.with_borrow_mut(|slot| {
            if let Some(t) = slot {
                if t.feedback.len() < LIMIT {
                    t.feedback.push(frame.clone());
                } else {
                    t.overflow = true;
                }
            }
        })
    })
    .on_display_close(move || {
        let Some(trace) = TRACE.take() else {
            eprintln!("Perf trace lost before display close");
            return;
        };
        let report = trace.report(origin);
        let write = || -> std::io::Result<()> {
            let mut file = BufWriter::new(std::fs::File::create_new(out)?);
            serde_json::to_writer(&mut file, &report)?;
            file.flush()
        };
        if let Err(err) = write() {
            eprintln!("Perf report not committed: {}", err.kind());
        }
    })
}

fn ms(start: Instant, end: Instant) -> Option<f64> {
    end.checked_duration_since(start)
        .map(|d| d.as_secs_f64() * 1000.0)
}

fn stats(samples: impl IntoIterator<Item = f64>) -> Value {
    let mut v: Vec<_> = samples
        .into_iter()
        .filter(|n| n.is_finite() && *n >= 0.0)
        .collect();
    v.sort_unstable_by(f64::total_cmp);
    let at = |pct: usize| {
        v.get((pct * v.len()).div_ceil(100).saturating_sub(1))
            .copied()
    };
    json!({"n":v.len(), "p50":at(50), "p95":at(95), "max":v.last()})
}

#[derive(Default)]
struct Timings {
    submit: Vec<f64>,
    returned: Vec<f64>,
    presented: Vec<f64>,
}

impl Timings {
    fn push(
        &mut self,
        from: Instant,
        at: Instant,
        returned: Option<Instant>,
        presented: Option<Instant>,
    ) {
        self.submit.extend(ms(from, at));
        self.returned.extend(returned.and_then(|to| ms(from, to)));
        self.presented.extend(presented.and_then(|to| ms(from, to)));
    }

    fn summary(&self) -> Value {
        json!({
            "toSubmitMs":stats(self.submit.iter().copied()),
            "toPresentReturnMs":stats(self.returned.iter().copied()),
            "toScreenMs":stats(self.presented.iter().copied()),
        })
    }
}

fn label(id: u32) -> &'static str {
    match id {
        1 => "navigation",
        2 => "live",
        3 => "searchSend",
        4 => "searchReply",
        5 => "rapidSwitch",
        _ => "other",
    }
}

impl Trace {
    fn report(self, origin: Instant) -> Value {
        // Join only by (window, sequence). Missing feedback, or a callback
        // without a timestamp, never substitutes a CPU or predicted timestamp.
        let mut feedback = HashMap::new();
        let mut duplicates = 0;
        for f in &self.feedback {
            if feedback
                .insert((f.window(), f.seq()), f.presented_at())
                .is_some()
            {
                duplicates += 1;
            }
        }
        let mut windows = HashMap::new();
        let mut paths = BTreeMap::<_, usize>::new();
        let mut input = Timings::default();
        let mut dispatch = Timings::default();
        let mut last_seen = None;
        let mut actions = self.actions.iter().copied().peekable();
        let mut groups = BTreeMap::<u32, Timings>::new();
        let mut marks = vec![];
        let mut rows = vec![];
        let (mut skipped, mut unchanged, mut unknown, mut drawn) = (0, 0, 0, 0);
        let (mut screens, mut untimed) = (0, 0);
        let mut work = vec![];
        let mut submit_to_screen = vec![];
        let mut coalesced = 0;
        let mut unmatched = 0;
        for (frame, last) in &self.frames {
            *paths.entry(frame.exec_path().as_str()).or_default() += 1;
            match frame.outcome() {
                FrameOutcome::Drawn => drawn += 1,
                FrameOutcome::Skipped => {
                    skipped += 1;
                    continue;
                }
                FrameOutcome::Unchanged => {
                    unchanged += 1;
                    continue;
                }
                _ => {
                    unknown += 1;
                    continue;
                }
            }
            let at = frame.at();
            let ret = frame.present_returned();
            let completion = feedback.remove(&(frame.window(), frame.seq()));
            let screen = completion.flatten().filter(|t| *t >= at);
            if screen.is_some() {
                screens += 1;
                submit_to_screen.extend(screen.and_then(|t| ms(at, t)));
            } else if completion.is_some() {
                untimed += 1;
            }
            let next_window = windows.len();
            let window = *windows.entry(frame.window()).or_insert(next_window);
            // Rune's own per-window dispatch correlation pairs each input once.
            let stamp = frame.input_to_frame().and_then(|d| at.checked_sub(d));
            if let Some(from) = stamp {
                input.push(from, at, ret, screen);
            }
            // last_input is UI-thread wide. Never reuse the same event across
            // animation frames; this fallback is intentionally a separate series.
            let latest =
                last.filter(|t| *t >= origin && *t <= at && last_seen.is_none_or(|old| *t > old));
            if let Some(from) = latest {
                dispatch.push(from, at, ret, screen);
                last_seen = Some(from);
            }
            let mut count = 0;
            if matches!(frame.window(), None | Some("main")) {
                while actions.peek().is_some_and(|(_, time)| *time <= at) {
                    let (id, from) = actions.next().unwrap();
                    groups.entry(id).or_default().push(from, at, ret, screen);
                    marks.push(json!([id, ms(origin, from), window, frame.seq()]));
                    count += 1;
                }
            }
            if count > 1 {
                coalesced += count;
            }
            if let (Some(a), Some(b)) = (frame.update_ms(), frame.encode_ms()) {
                work.push(a + b);
            }
            rows.push(json!([
                window,
                frame.seq(),
                ms(origin, at),
                ret.and_then(|t| ms(origin, t)),
                screen.and_then(|t| ms(origin, t)),
                completion.is_some(),
                frame.refresh_hz(),
                frame.update_ms(),
                frame.encode_ms(),
                stamp.and_then(|t| ms(t, at)),
                latest.and_then(|t| ms(t, at)),
                count
            ]));
        }
        for (id, from) in actions {
            marks.push(json!([id, ms(origin, from), null, null]));
            unmatched += 1;
        }
        let by_action: Vec<_> = groups
            .into_iter()
            .map(|(id, series)| {
                json!({
                    "id":id,"label":label(id),"nextDrawn":series.summary()
                })
            })
            .collect();
        json!({
            "schema":1,"scope":"synthetic native only; handler to next Drawn, not proof of action success",
            "clock":"monotonic; offsets from probe attachment; nearest-rank percentiles",
            "overflow":self.overflow, "drawn":drawn, "skipped":skipped, "unchanged":unchanged, "other":unknown,
            "executionPaths":paths, "windows":windows.len(), "screenTimestamps":screens,
            "untimedFeedback":untimed, "noFeedback":drawn-screens-untimed,
            "unpairedFeedback":feedback.len(), "duplicateFeedback":duplicates,
            "updatePlusEncodeMs":stats(work), "submitToScreenMs":stats(submit_to_screen),
            "hostInput":input.summary(), "latestThreadDispatch":dispatch.summary(),
            "actions":by_action,"unmatchedMarks":unmatched,"marksSharingFrame":coalesced,
            "markColumns":["id","handlerMs","window","seq"],"marks":marks,
            "drawnColumns":["window","seq","submitMs","presentReturnMs","screenMs","feedback","refreshHz",
                            "updateMs","encodeMs","hostInputToSubmitMs","latestThreadDispatchToSubmitMs","markCount"],
            "frames":rows,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn absence_of_scanout_never_uses_cpu_return() {
        let now = Instant::now();
        let mut timings = Timings::default();
        timings.push(
            now,
            now + Duration::from_millis(2),
            Some(now + Duration::from_millis(3)),
            None,
        );
        let summary = timings.summary();
        assert_eq!(summary["toSubmitMs"]["p50"], 2.0);
        assert_eq!(summary["toPresentReturnMs"]["p95"], 3.0);
        assert_eq!(summary["toScreenMs"]["n"], 0);
        assert!(summary["toScreenMs"]["p95"].is_null());
    }

    #[test]
    fn unobserved_action_survives_as_unmatched() {
        let now = Instant::now();
        let mut trace = Trace::default();
        trace.actions.push((1, now));
        let report = trace.report(now);
        assert_eq!(report["unmatchedMarks"], 1);
        assert!(report["marks"][0][3].is_null());
    }

    #[test]
    fn nearest_rank_ignores_invalid_durations() {
        let series = (1..=20).map(f64::from).chain([-1.0, f64::NAN]);
        assert_eq!(stats(series)["p95"], 19.0);
    }
}
