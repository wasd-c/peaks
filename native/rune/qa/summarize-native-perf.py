"""Read the three frozen Rune lab cohorts and emit pairwise CSV. No launch or sampling."""
import argparse
from collections import defaultdict
import csv
import hashlib
import importlib.util
import json
from pathlib import Path
import statistics
import sys


HERE = Path(__file__).resolve().parent
STAGE = HERE.parent / "target" / "win-preview-a931"
spec = importlib.util.spec_from_file_location("active_verify", HERE / "summarize-active.py")
active_verify = importlib.util.module_from_spec(spec)
spec.loader.exec_module(active_verify)
require = active_verify.require
number = active_verify.number

REPORT_SHA = {
    "perf-startup-debug-ab/report.json": "35fd5c7b3f9408db4400c97fa70487a4cfa70b63a1a4d18dc7b43fbc6e338fe6",
    "perf-release-observed/before-dx12.json": "d10cfd9fb78e2775422c6b52558a2e811bb862d91afb39a0c78d8b30ca7d7abf",
    "perf-release-observed/after-dx12.json": "aaba85fe8b692fefe6888a3bc6c4bd7b33e65ca8cfb3297aebf1cbc4e5c9103f",
    "perf-release-observed/after-cpu.json": "178ef402341b0fc10f144fc8a9ac5cb559c37ab71c3be3d3f2d352a5e2577301",
    "perf-release-observed-A-B/after-dx12.json": "f93e3694a98691ffecf25bf478a9e42d05bc81b025b27b3de303506602cf9ffc",
    "perf-release-observed-A-B/after-cpu.json": "a07285b54a793878bff47c4c22cb74ec7f5f14668216d41cb44960a8d83d8bbf",
    "perf-active-transaction-release/CpuOnly.json": "9863590eb7e3f93f1f71b624dc734bd1a4e02020f89b144306e1ca8daebdd43c",
    "perf-active-transaction-release/Dx12.json": "9333d1fea05bbfa03602bd4272c1c64fd310f40dfac20352c6f602879db184e6",
    "perf-active-transaction-repeats/1-Dx12.json": "88d60ecaeaf2490d9f64f8a11a3a0e46b65b1ffcafd9391c707c713839b2ce31",
    "perf-active-transaction-repeats/2-CpuOnly.json": "47578a9efbc4465c1eb7f4b064713f2ea1e2e96f77fff367282529e643587ab3",
    "perf-active-transaction-repeats/3-CpuOnly.json": "5ec2c47c9f3a61d825a74eb4798710098332369a2e103ae4d62126f711e7e3ab",
    "perf-active-transaction-repeats/4-Dx12.json": "2fc2d78cb71d376a1cdb0ac77f8ae492b5d0b73cbff5baf27eb4e0533d33640a",
}

DEBUG_BEFORE = "910069836f79ed198caa1ea47982afe3a7d62743d767cfe7bf04c76ba8996928"
DEBUG_AFTER = "53acec07a6877ede089e00d279e405dde28a58d929c8f5b51faaa97bdda3b1b5"
IDLE_BEFORE = "542df66733c7a2ca3500d7afc86e047552d973591dfc30655e9b98a8d49e27fe"
IDLE_AFTER = "8d5f029e106e0e8483744228cb27c60c14b7ed37b81504a6ee3114d2016534a8"
ACTIVE = "119de84a7215f8795562f2c5804f411996555f099eeccaa440b58f563830560a"

IDLE_FILES = {
    "before-dx": ("perf-release-observed/before-dx12.json", IDLE_BEFORE, "Default"),
    "repeat-dx": ("perf-release-observed/after-dx12.json", IDLE_BEFORE, "Default"),
    # This file's original staging label says After. Its verified binary hash is Before.
    "before-cpu": ("perf-release-observed/after-cpu.json", IDLE_BEFORE, "CpuOnly"),
    "after-dx": ("perf-release-observed-A-B/after-dx12.json", IDLE_AFTER, "Default"),
    "after-cpu": ("perf-release-observed-A-B/after-cpu.json", IDLE_AFTER, "CpuOnly"),
}
ACTIVE_FILES = [
    ("perf-active-transaction-release/CpuOnly.json", "CpuOnly"),
    ("perf-active-transaction-release/Dx12.json", "Dx12"),
    ("perf-active-transaction-repeats/1-Dx12.json", "Dx12"),
    ("perf-active-transaction-repeats/2-CpuOnly.json", "CpuOnly"),
    ("perf-active-transaction-repeats/3-CpuOnly.json", "CpuOnly"),
    ("perf-active-transaction-repeats/4-Dx12.json", "Dx12"),
]
RESOURCES = {
    "privateWorkingSetMiB": ("private_working_set", "MiB"),
    "privateCommitMiB": ("private_commit", "MiB"),
    "gpuDedicatedMiB": ("gpu_dedicated", "MiB"),
    "gpuSharedMiB": ("gpu_shared", "MiB"),
    "gpuCommittedMiB": ("gpu_committed", "MiB"),
    "cpuPctSystem": ("cpu_system", "pct_of_total_capacity"),
    "gpuBusiestEnginePct": ("gpu_busiest_engine", "pct_of_one_engine"),
}
ACTIVE_EXTRAS = {
    "updatePlusEncodeMs": ("update_plus_encode", "ms"),
    "navigation.submitMs": ("navigation_to_next_draw_submit", "ms"),
    "live.submitMs": ("live_choice_to_next_draw_submit", "ms"),
    "scroll.submitMs": ("scroll_transaction_to_next_draw_submit", "ms"),
    "searchReply.submitMs": ("fake_search_reply_to_next_draw_submit", "ms"),
    "submitToScreenMs": ("submit_to_reported_dxgi_presentation", "ms"),
}
CSV_HEADER = (
    "benchmark comparison relation metric unit left_label right_label left_sha256 right_sha256 "
    "left_runs right_runs left_n right_n left_p50 right_p50 left_p95 right_p95 "
    "p50_right_minus_left p50_change_pct limitations"
).split()


def read(stage, rel):
    path = (stage / rel).resolve()
    require(path.is_relative_to(stage), f"outside lab: {rel}")
    require(path.stat().st_size <= 100_000, f"not a frozen report: {rel}")
    raw = path.read_bytes()
    require(hashlib.sha256(raw).hexdigest() == REPORT_SHA[rel], f"artifact changed: {rel}")
    return json.loads(raw.decode("utf-16" if raw[:2] in (b"\xff\xfe", b"\xfe\xff") else "utf-8-sig"))


def resource_report(report, expected_sha, renderer):
    require(report["binarySha256"].lower() == expected_sha
            and report["requestedRenderer"] == renderer,
            "wrong binary/renderer; compare by hash, not name")
    require(report["schema"] == 2 and report["scenario"] == "observed"
            and report["desktop"] == "non-input" and report["validationLoaded"] is False
            and report["dx12Loaded"] is (renderer != "CpuOnly"),
            "wrong observer, desktop, validation or DX12 load")
    require(report["logicalProcessorCount"] == 32, "wrong CPU normalization cohort")
    rows = report["samples"]
    require(len(rows) == 5 and all(row["processCount"] == 2 for row in rows),
            "unexpected sample count or process tree")
    offsets = [row["offsetMs"] for row in rows]
    require(all(number(t) and t >= 0 for t in offsets)
            and all(b > a for a, b in zip(offsets, offsets[1:])), "invalid sample clock")
    require(all(row["privateWorkingSetBytes"] is not None
                and row["privateCommitBytes"] is not None for row in rows),
            "missing process memory counter")
    require(rows[0]["cpuPctSystem"] is None, "CPU baseline is not an interval")
    return rows


def summary(values, *, tails):
    v = [x for x in values if number(x)]
    if tails:
        return active_verify.stats(v)
    return dict(n=len(v), p50=statistics.median(v) if v else None, p95=None)


def append_pair(rows, benchmark, comparison, relation, metrics, left, right, *,
                tails, limits, extra_limits=None):
    a_label, a_sha, a_runs, a_series = left
    b_label, b_sha, b_runs, b_series = right
    for key, (metric, unit) in metrics.items():
        a = summary(a_series.get(key, ()), tails=tails)
        b = summary(b_series.get(key, ()), tails=tails)
        x, y = a["p50"], b["p50"]
        delta = y - x if x is not None and y is not None else None
        # A change in very small sampled CPU percentages is not a robust ratio.
        relative = 100 * delta / x if delta is not None and x > 0 and (
            metric in ("private_working_set", "private_commit", "spawn_to_semantic_tree_and_exit")
        ) else None
        opts = "" if extra_limits is None else extra_limits.get(key, "")
        rows.append((
            benchmark, comparison, relation, metric, unit, a_label, b_label, a_sha, b_sha,
            a_runs, b_runs, a["n"], b["n"], x, y, a["p95"], b["p95"],
            None if delta is None else round(delta, 4),
            None if relative is None else round(relative, 2), limits + opts,
        ))


def startup_rows(stage, rows):
    r = read(stage, "perf-startup-debug-ab/report.json")
    require(r["scope"] == "debug, CPU-only headless process start to semantic result and exit; not production launch"
            and r["binarySha256"] == {"before": DEBUG_BEFORE, "after": DEBUG_AFTER}
            and r["settledAccounts1080At900MsPixelEqual"] is True,
            "unexpected startup cohort or settled image mismatch")
    for mode in ("before", "after"):
        times = r["wallMs"][mode]
        require(len(times) == 5 and all(number(t) and t > 0 for t in times)
                and statistics.median(times) == r["medianWallMs"][mode]
                and [min(times), max(times)] == r["rangeMs"][mode],
                "unexpected number or bounds of startup runs")
    require(r["initBlockedWarnings"] == {"before": 5, "after": 0},
            "different startup warning evidence")
    append_pair(
        rows, "startup_debug_headless", "app_change", "different_build_same_cpu_mode",
        {"wall": ("spawn_to_semantic_tree_and_exit", "ms"),
         "warnings": ("blocked_init_warning", "fraction_of_runs")},
        ("Before", DEBUG_BEFORE, 5, {"wall": r["wallMs"]["before"], "warnings": [1] * 5}),
        ("After", DEBUG_AFTER, 5, {"wall": r["wallMs"]["after"], "warnings": [0] * 5}),
        tails=False,
        limits="Alternating fresh-profile debug processes after untimed priming; 1080x680 scale 1; semantic tree and process exit, not production cold cache or first pixels.",
        extra_limits={"warnings": " Warning per run; n=5 each. Settled 900ms PNGs equal; not early paint parity."},
    )


def idle_rows(stage, rows):
    groups = {}
    for key, (path, sha, renderer) in IDLE_FILES.items():
        report = read(stage, path)
        samples = resource_report(report, sha, renderer)
        data = defaultdict(list)
        active_verify.resources(samples, data)
        label = ("Before" if sha == IDLE_BEFORE else "After") + (
            "-Default(DX12)" if renderer == "Default" else "-CpuOnly")
        groups[key] = (label, sha, 1, data)
    note = ("Release synthetic Accounts; non-input desktop, module-attested, one short settled run "
            "per cell; five samples are not independent runs. Missing GPU is not zero; GPU and WS/commit are not additive.")
    for name, a, b, relation in (
        ("app_change_dx12", "before-dx", "after-dx", "different_build_same_default_renderer"),
        ("app_change_cpu", "before-cpu", "after-cpu", "different_build_same_cpu_mode"),
        ("renderer_after", "after-dx", "after-cpu", "same_after_binary_renderer_only"),
    ):
        append_pair(rows, "release_idle_observed", name, relation, RESOURCES, groups[a], groups[b],
                    tails=False, limits=note)
    rep = groups["repeat-dx"]
    append_pair(rows, "release_idle_observed", "same_baseline_repeat", "same_binary_same_renderer",
                {"privateWorkingSetMiB": RESOURCES["privateWorkingSetMiB"]},
                groups["before-dx"], ("Before-DX12-repeat", rep[1], rep[2], rep[3]),
                tails=False, limits=note + " Originally named After; identical SHA is a repeat, not a candidate.")


def active_rows(stage, rows):
    groups = {r: defaultdict(list) for r in ("CpuOnly", "Dx12")}
    seen, signatures = set(), []
    counts = defaultdict(int)
    for path, renderer in ACTIVE_FILES:
        r = read(stage, path)
        require(r["workload"] == "Transactions" and r["traceAvailable"] is False,
                "not the same exact transaction workload")
        resource_report(r, ACTIVE, renderer)
        require(r["runName"] not in seen, "duplicate active run")
        seen.add(r["runName"])
        yes, signature, series = active_verify.inspect(r, stage)
        require(yes["checks"]["acknowledged"] == 42 and not yes["checks"]["failures"]
                and all(v["positiveObserved"] and v["returnedTowardZero"]
                        for v in yes["checks"]["scroll"].values()),
                "semantic transaction/directional scroll guard failed")
        require(signature["display"]["hz"] == [165.0]
                and all(signature["display"][k] is None for k in ("width", "height", "scale")),
                "unexpected display cohort")
        signatures.append({k: v for k, v in signature.items() if k != "renderer"})
        counts[renderer] += 1
        for metric, series_values in series.items():
            groups[renderer][metric].extend(series_values)
    require(counts == {"CpuOnly": 3, "Dx12": 3}
            and all(s == signatures[0] for s in signatures),
            "not a same-binary same-fixture renderer group")
    append_pair(
        rows, "release_active_transactions", "renderer", "same_binary_renderer_only",
        {**RESOURCES, **ACTIVE_EXTRAS},
        ("Dx12-explicit", ACTIVE, 3, groups["Dx12"]),
        ("CpuOnly", ACTIVE, 3, groups["CpuOnly"]),
        tails=True,
        limits=("Non-input desktop; transaction fixture, 252/252 checks passing; 165Hz reported, "
                "physical size/scale unknown. Samples pooled by renderer; no installed Electron or game."),
        extra_limits={
            key: (" Handler to next submission, not input-to-photon, proof of these actions' first pixels, "
                  "or end-to-end search response.") for key in ACTIVE_EXTRAS if ".submitMs" in key
        } | {"submitToScreenMs": " DXGI feedback only; unavailable on CPU, so no presentation delta."},
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--stage", type=Path, default=STAGE, help="copy of this exact frozen lab directory")
    args = parser.parse_args()
    stage = args.stage.resolve()
    rows = []
    try:
        startup_rows(stage, rows)
        idle_rows(stage, rows)
        active_rows(stage, rows)
    except (OSError, ValueError, TypeError, KeyError) as err:
        parser.exit(2, f"native perf evidence rejected: {err}\n")
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(CSV_HEADER)
    writer.writerows(rows)


if __name__ == "__main__":
    main()
