#!/usr/bin/env python3
"""Verify observe-active.ps1 evidence. No apps, network, UI or live profile access."""
import argparse
from bisect import bisect_left
from collections import Counter, defaultdict
from hashlib import sha256
import json
import math
from pathlib import Path
import re
import sys

RUNE = Path(__file__).resolve().parents[1]
DEFAULT_STAGE = RUNE / "target" / "win-preview-a931"
LABELS = {1: "navigation", 2: "live", 3: "searchSend", 4: "searchReply", 5: "rapidSwitch", 6: "scroll"}


def require(ok, message):
    if not ok:
        raise ValueError(message)


def number(n):
    return type(n) in (float, int) and math.isfinite(n)


def stats(samples):
    values = sorted(x for x in samples if number(x))
    if not values:
        return {"n": 0, "p50": None, "p95": None, "max": None}
    def quantile(pct):
        return round(values[math.ceil(pct * len(values) / 100) - 1], 4)
    return dict(n=len(values), p50=quantile(50), p95=quantile(95), max=quantile(100))


def load(path):
    raw = path.read_bytes()
    return json.loads(raw.decode("utf-16" if raw[:2] in (b"\xff\xfe", b"\xfe\xff") else "utf-8-sig"))


def trace_rows(lines, keys):
    """Expand Rune's changed-element records, not private labels or text."""
    header = json.loads(next(lines))
    require(header.get("clock") == "wall" and header.get("timestamp") == "cpu-submit",
            "expected native wall-clock submission trace, not headless or video")
    desc, visible, offsets, rows = {}, set(), {}, []
    for line in lines:
        if not line.strip():
            continue
        row = json.loads(line)
        if "n" not in row:
            continue
        t = row["t"]
        require(number(t) and t >= 0 and (not rows or t >= rows[-1][0]), "invalid trace clock")
        for idx in row.get("g", []):
            desc.pop(idx, None)
            offsets.pop(idx, None)
            visible.discard(idx)
        for meta in row.get("m", []):
            desc[meta["id"]] = meta["nm"].split("/")
        for entry in row.get("e", []):
            idx, _, _, w, h, opacity, *_ = entry
            if len(entry) >= 12:  # effective visible intersection when clipped
                w, h = entry[10:12]
            if min(w, h, opacity) > 0:
                visible.add(idx)
            else:
                visible.discard(idx)
        changes = defaultdict(list)
        for idx, _, y in row.get("sc", []):
            dy = y - offsets.get(idx, 0)
            offsets[idx] = y
            # sc = cumulative offset carried by a descendant, not the viewport rectangle.
            for key in keys.intersection(desc.get(idx, [])):
                if abs(dy) >= 0.01:
                    changes[key].append(dy)
        current = {desc[x][-1] for x in visible if x in desc}.intersection(keys)
        rows.append((t, current, row.get("ev", []), changes))
    require(rows, "trace has no submitted frames")
    return header, rows


def replay(events, rows):
    """Match each event in its own script interval; don't reuse an earlier press."""
    times = [r[0] for r in rows]
    require(events and events[-1].get("close_request"), "missing scripted close")
    schedule = [1000 * e["t"] for e in events]
    require(all(number(t) and t >= 0 for t in schedule) and schedule == sorted(schedule),
            "invalid fixture timeline")
    hits, expected, failures = Counter(), Counter(), []
    wheels = defaultdict(Counter)
    samples = defaultdict(list)
    for i, ev in enumerate(events[:-1]):
        start, stop = schedule[i:i+2]
        key, kind = ev.get("key"), ev.get("type", "click")
        if not key:
            # Text edits, not directly logged by Rune. Check the subsequent semantic result.
            continue
        left = bisect_left(times, start - 0.002)
        segment = rows[left:bisect_left(times, stop - 0.002)]
        if kind == "move" or key == "riot-id":
            # Evidence of a rendered target, not proof of pointer movement or text entry.
            expected["visibleTargets"] += 1
            if any(key in r[1] for r in rows[max(0, left-1):left+len(segment)]):
                hits["visibleTargets"] += 1
            else:
                failures.append([i, "missing visible target"])
        elif kind == "wheel":
            group = wheels[key]
            group["requested"] += 1
            target = f"wheel {ev['dy']:.1f}"
            wheel = next((t for t, _, emitted, _ in segment if target in emitted), None)
            if wheel is not None:
                group["logged"] += 1
            # Require actual movement under this viewport, in the requested direction.
            # A wheel can be valid but already at an end stop. Don't invent a timing.
            moved = next((t for t, _, _, delta in segment if wheel is not None and t >= wheel
                          and any(dy * ev["dy"] < 0 for dy in delta.get(key, ()))), None)
            if moved is not None:
                group["moved"] += 1
                group["down" if ev["dy"] < 0 else "up"] += 1
                samples["scheduledWheelToMovedSubmitMs"].append(max(0, moved-start))
            if wheel is None:
                failures.append([i, "wheel not logged"])
        else:
            expected["presses"] += 1
            press = next((t for t, _, emitted, _ in segment
                          if any(x.startswith("press ") and x[6:].split("/")[-1] == key
                                 for x in emitted)), None)
            if press is None:
                failures.append([i, "missing press"])
            else:
                hits["presses"] += 1
                samples["scheduledButtonToPressSubmitMs"].append(max(0, press-start))
    for group in wheels.values():
        if not group["up"] or not group["down"]:
            failures.append([None, "no bidirectional displacement in a viewport"])
    return (dict(expected=expected, observed=hits, wheels=wheels, failures=failures), samples)


def frame_metrics(report, series):
    require(not report["overflow"] and report["drawn"] > 0, "empty or truncated frame report")
    require(not report["unmatchedMarks"] and not report["duplicateFeedback"]
            and not report["unpairedFeedback"], "unmatched events or display callbacks")
    frames, counts = {}, Counter()
    for data in report["frames"]:
        row = dict(zip(report["drawnColumns"], data, strict=True))
        key = row["window"], row["seq"]
        require(key not in frames, "duplicate frame identifier")
        frames[key] = row
        at, returned, screen = row["submitMs"], row["presentReturnMs"], row["screenMs"]
        require(number(at) and (screen is None or (row["feedback"] and screen >= at))
                and (returned is None or returned >= at), "invalid presentation timing")
        if screen is not None:
            series["submitToScreenMs"].append(screen-at)
        for name in ("updateMs", "encodeMs", "hostInputToSubmitMs", "latestThreadDispatchToSubmitMs"):
            series[name].append(row[name])
        if number(row["updateMs"]) and number(row["encodeMs"]):
            series["updatePlusEncodeMs"].append(row["updateMs"] + row["encodeMs"])
    require(len(frames) == report["drawn"], "missing drawn frames")
    for kind, at, window, seq in report["marks"]:
        row = frames[window, seq]
        label = LABELS.get(kind, "other")
        counts[label] += 1
        require(row["submitMs"] >= at, "negative handler duration")
        # A burst coalesced into a frame cannot prove all intermediate views were rendered.
        if row["markCount"] > 1:
            continue
        for field in ("submitMs", "presentReturnMs", "screenMs"):
            target = row[field]
            series[f"{label}.{field}"].append(None if target is None else target-at)
    return counts


def resources(rows, series):
    require(len(rows) >= 2, "too few process samples")
    cpu_ms = elapsed = 0
    for i, row in enumerate(rows):
        for name in ("privateWorkingSet", "workingSet", "privateCommit", "gpuDedicated",
                     "gpuShared", "gpuCommitted"):
            amount = row[name+"Bytes"]
            series[name+"MiB"].append(None if amount is None else amount/1048576)
        for name in ("cpuPctSystem", "gpuBusiestEnginePct"):
            series[name].append(row[name])
        if i and number(row["cpuDeltaMs"]):
            delta = row["offsetMs"] - rows[i-1]["offsetMs"]
            require(delta > 0 and row["cpuDeltaMs"] >= 0, "invalid CPU interval")
            elapsed += delta
            cpu_ms += row["cpuDeltaMs"]
    return dict(cpuTimeMs=round(cpu_ms, 3) if elapsed else None, sampledMs=round(elapsed, 2),
                cpuPctOneLogicalCore=round(100*cpu_ms/elapsed, 4) if elapsed else None)


STEPS = """search-route search-submit search-result current-route valorant-choice
valorant-recent league-choice league-scroll-down league-scroll-up tft-choice
tft-result league-profile profile-scroll-down profile-scroll-up""".split() * 3


def transactions(tx):
    """State acknowledgements, not successful clicks. Scroll needs separate draw evidence."""
    errors = []
    actual = tx["steps"]
    if tx["error"] is not None:
        errors.append([None, "driver timeout or error"])
    if [label for label, _ in actual] != STEPS:
        errors.append([None, "unexpected transaction sequence"])
    errors.extend([i, "state check failed"] for i, (_, ok) in enumerate(actual) if ok is not True)
    offsets = {False: [], True: []}
    for profile, y in tx["scrollOffsets"]:
        require(type(profile) is bool and number(y), "invalid scroll offset")
        offsets[profile].append(y)
    scroll = {}
    for profile, samples in offsets.items():
        name = "leagueProfile" if profile else "liveRoster"
        moved = any(y > 0.01 for y in samples)
        scroll[name] = dict(samples=len(samples), positiveObserved=moved,
                            peakY=max(samples, default=None),
                            returnedTowardZero=any(b < a - 0.01 for a, b in zip(samples, samples[1:])))
        if not moved:
            errors.append([None, f"{name}: no positive on-frame offset (content may fit)"])
    if tx["scrollChanged"] != any(y > 0 for y in offsets[True]):
        errors.append([None, "driver profile scroll flag mismatch"])
    return dict(expectedSteps=len(STEPS), acknowledged=sum(ok is True for _, ok in actual),
                scroll=scroll, failures=errors)


def inspect(report, root):
    name = report["runName"]
    require(re.fullmatch(r"perf-active-run-[a-fA-F0-9]{32}", name), "unexpected fixture directory")
    folder = root / name
    require(folder.resolve().parent == root.resolve(), "outside staging root")
    require(report["desktop"] == "non-input" and report["gracefulClose"]
            and report["frameReportAvailable"], "incomplete run or timeout")
    renderer = report["requestedRenderer"]
    require(renderer in ("CpuOnly", "Dx12"), "unknown renderer")
    workload = report.get("workload", "InputScript")
    f = report["frameReport"]
    if workload == "Transactions":
        checks = transactions(report["transactions"])
        series = defaultdict(list)
        counts = frame_metrics(f, series)
        if counts != Counter(navigation=9,live=9,searchSend=3,searchReply=3,rapidSwitch=3,scroll=12):
            checks["failures"].append([None, "transaction handler counts differ"])
        # The input script is not executed in this mode. Its hash would be misleading.
        fixture_hash = sha256(json.dumps(STEPS).encode()).hexdigest()
        header = {"hz":sorted(set(row[6] for row in f["frames"] if number(row[6])))}
    else:
        require(workload == "InputScript" and report["traceAvailable"], "no input trace")
        fixture = folder / "active-fixture.json"
        trace = folder / "native-trace.jsonl"
        require(all(p.resolve().parent == folder.resolve() for p in (fixture, trace)),
                "fixture or trace link outside run directory")
        events = load(fixture)
        require(events == load(RUNE / "fixtures" / "active-rune-bench.json"), "fixture changed since run")
        fixture_hash = sha256(fixture.read_bytes()).hexdigest()
        keys = {e["key"] for e in events if "key" in e}
        with trace.open(encoding="utf-8-sig") as file:
            header, rows = trace_rows(file, keys)
        checks, series = replay(events, rows)
        counts = frame_metrics(f, series)
        for key in ("searchSend","searchReply"):
            if counts[key] != sum(e.get("key") in {"search-local", "search-recent-1"} for e in events):
                checks["failures"].append([None, key+" count mismatch"])
        if counts["live"] != sum(e.get("key") in {"live-val","live-lol","live-tft","live-idle"} for e in events):
            checks["failures"].append([None, "live count mismatch"])
    if (renderer == "Dx12") != report["dx12Loaded"]:
        checks["failures"].append([None, "renderer mismatch at module sample"])
    active = None
    if len(report["samples"]) >= 2:
        require(report["scenario"] == "observed", "wrong sample scenario")
        active = resources(report["samples"], series)
    else:
        checks["failures"].append([None, "process sampling incomplete"])
    signature = dict(binary=report.get("binarySha256"), renderer=renderer,
                     workload=workload, fixture=fixture_hash,
                     validationLoaded=report["validationLoaded"],
                     display={k:header.get(k) for k in ("width","height","scale","hz")})
    counts_frame = {k:f[k] for k in ("drawn","skipped","unchanged","screenTimestamps","noFeedback",
                                     "untimedFeedback","marksSharingFrame","executionPaths")}
    summary = dict(**signature, checks=checks, handlers=counts, frames=counts_frame, cpu=active)
    return summary, signature, series


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reports", nargs="+", type=Path)
    parser.add_argument("--root", type=Path, default=DEFAULT_STAGE)
    args = parser.parse_args()
    valid, groups, details, seen = True, {}, [], set()
    for index, file in enumerate(args.reports):
        try:
            report = load(file)
            require(report["runName"] not in seen, "duplicate run")
            seen.add(report["runName"])
            result, signature, metrics = inspect(report, args.root)
            details.append(result)
            if result["checks"]["failures"]:
                result["diagnosticsOnly"] = {k:stats(v) for k,v in sorted(metrics.items())}
                valid = False
                continue
            group = groups.setdefault(json.dumps(signature, sort_keys=True),
                                      dict(**signature, runs=0, metrics=defaultdict(list)))
            group["runs"] += 1
            for key, values in metrics.items():
                group["metrics"][key].extend(values)
        except (OSError, KeyError, TypeError, IndexError, ValueError, StopIteration) as err:
            valid = False
            details.append({"index":index, "error":str(err)})
    for group in groups.values():
        group["metrics"] = {k:stats(v) for k,v in sorted(group["metrics"].items())}
    print(json.dumps({
        "scope":"Non-input desktop. Scheduled actions use the replay clock; handler times end at the next Drawn, not proof of completion. screenMs requires real feedback. No in-game FPS inference.",
        "ok":valid, "runs":details, "verifiedGroups":list(groups.values())
    }, indent=2, allow_nan=False))
    return 0 if valid else 2


if __name__ == "__main__":
    sys.exit(main())
