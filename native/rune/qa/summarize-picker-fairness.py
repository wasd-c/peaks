"""Reduce a synthetic portrait-picker trace without launching anything.

Inputs contain only ephemeral numeric request IDs and ordered fixture page
ordinals. Durations are microseconds in one process monotonic clock. For
signed-off timing, art must be witnessed on the same Drawn frame, not just
available in UI state at some point before or after it.
"""
import argparse
import hashlib
import json
from pathlib import Path


FIXTURE_SHA256 = "46cc43da2c076ccf8abad38498b4241b3efe42044cb7e2e932e0f157736a9419"


def canonical_sha(value):
    body = json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=True)
    return hashlib.sha256(body.encode("ascii")).hexdigest()


def require(condition, label):
    if not condition:
        raise ValueError(label)


def fields(obj, *names):
    require(type(obj) is dict and obj.keys() == set(names), "unexpected trace fields")


def uint(v):
    require(type(v) is int and v >= 0, "expected an unsigned integer")
    return v


def ordered_ordinals(values, *, limit=12):
    require(type(values) is list and len(values) <= limit, "invalid asset list")
    result = tuple(uint(v) for v in values)
    require(len(set(result)) == len(result), "duplicated fixture asset")
    return result


def union_duration(intervals):
    end = 0
    total = 0
    for start, stop in sorted(intervals):
        if stop > end:
            total += stop - max(start, end)
            end = stop
    return total


def summarize(trace, fixture):
    require(canonical_sha(fixture) == FIXTURE_SHA256, "unexpected QA fixture version")
    fields(fixture, "schema", "catalogSha256", "pages", "staleBudgetUs")
    require(fixture["schema"] == 1, "unexpected fixture schema")
    require(type(fixture["pages"]) is list and fixture["pages"], "missing fixture pages")
    pages = [ordered_ordinals(v) for v in fixture["pages"]]
    require(all(pages), "fixture pages must have visible assets")
    require(len(set(pages)) == len(pages), "fixture pages must be distinct")
    budget = uint(fixture["staleBudgetUs"])

    fields(trace, "schema", "mode", "fixtureSha256", "target", "requests", "frames")
    require(trace["schema"] == 1 and trace["fixtureSha256"] == FIXTURE_SHA256,
            "trace fixture is not pinned")
    mode = trace["mode"]
    require(mode in ("virtual", "headlessCpu", "nonInputCpu", "nonInputDxgi"),
            "unknown/unisolated trace mode")
    require(type(trace["requests"]) is list and 0 < len(trace["requests"]) <= 4096,
            "invalid request count")
    ids = {}
    last_offer = -1
    for row in trace["requests"]:
        fields(row, "id", "page", "offeredUs", "startedUs", "doneUs", "publishedUs", "terminal")
        rid, page, offer = uint(row["id"]), uint(row["page"]), uint(row["offeredUs"])
        require(rid not in ids and page < len(pages) and offer >= last_offer,
                "duplicate request or wrong page/order")
        last_offer = offer
        start, done, published = (row["startedUs"], row["doneUs"], row["publishedUs"])
        terminal = row["terminal"]
        require(terminal in ("published", "dropped", "superseded", "canceled"),
                "invalid or unterminated request")
        require((start is None) == (done is None), "unterminated worker")
        if start is not None:
            require(offer <= uint(start) <= uint(done), "invalid worker chronology")
        if terminal == "published":
            require(start is not None and done <= uint(published), "unattested publication")
        else:
            require(published is None, "published stale result")
        ids[rid] = row
    target = uint(trace["target"])
    require(target == trace["requests"][-1]["id"] and ids[target]["terminal"] == "published",
            "the final target did not publish")
    active = ids[target]
    offer, start, done, published = (active[k] for k in (
        "offeredUs", "startedUs", "doneUs", "publishedUs"))
    expected = pages[active["page"]]

    require(type(trace["frames"]) is list and len(trace["frames"]) <= 8192, "invalid frame count")
    first = None
    placeholders = wrong_draws = stale_draws = 0
    last_frame = -1
    last_at = -1
    main_seq = set()
    for frame in trace["frames"]:
        fields(frame, "window", "seq", "outcome", "atUs", "artRequest", "ordinals", "screenUs")
        require(frame["window"] == "main", "unexpected window")
        seq, at = uint(frame["seq"]), uint(frame["atUs"])
        require(seq not in main_seq and last_frame < seq and last_at <= at, "invalid frame order")
        main_seq.add(seq)
        last_frame, last_at = seq, at
        status = frame["outcome"]
        require(status in ("Drawn", "Unchanged", "Skipped"), "invalid frame outcome")
        visible = ordered_ordinals(frame["ordinals"])
        stamp = frame["screenUs"]
        if stamp is not None:
            require(mode == "nonInputDxgi" and status == "Drawn" and at <= uint(stamp),
                    "unavailable display timestamp must stay null")
        rid = frame["artRequest"]
        if rid is None:
            require(not visible, "unqualified pixels")
        else:
            require(uint(rid) in ids and ids[rid]["offeredUs"] <= at, "invalid art witness")
        if status != "Drawn" or at < offer:
            continue
        if not visible:
            placeholders += 1
        elif rid != target:
            stale_draws += 1
        elif visible != expected:
            wrong_draws += 1
        else:
            require(at >= published, "frame precedes the publication it claims")
            if first is None:
                first = frame
    require(first is not None, "no Drawn frame proves the exact final ordered art")
    # Only time intervals during admission wait are counted here. Old work
    # continuing in parallel after target start is not queue delay evidence.
    old_intervals = [
        (max(row["startedUs"], offer), min(row["doneUs"], start))
        for rid, row in ids.items()
        if rid != target and row["startedUs"] is not None
        and max(row["startedUs"], offer) < min(row["doneUs"], start)
    ]
    coincident = union_duration(old_intervals)
    return {
        "mode": mode,
        "clockIsVirtual": mode == "virtual",
        "acceptedFrame": [first["window"], first["seq"]],
        "latestWaitUs": start - offer,
        "olderDecodeOverlapDuringWaitUs": coincident,
        "queueWaitBudgetUs": budget,
        "withinQueueWaitBudget": start - offer <= budget,
        "withinStaleOverlapBudget": coincident <= budget,
        "decodeUs": done - start,
        "readyToInstallUs": published - done,
        "installToVerifiedDrawUs": first["atUs"] - published,
        "requestToVerifiedDrawUs": first["atUs"] - offer,
        "requestToReportedDisplayUs": None if first["screenUs"] is None else first["screenUs"] - offer,
        "placeholderDraws": placeholders,
        "wrongOrderedDraws": wrong_draws,
        "staleDraws": stale_draws,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("trace", type=Path)
    parser.add_argument("--fixture", type=Path,
                        default=Path(__file__).with_name("picker-fairness-fixture.json"))
    args = parser.parse_args()
    raw = args.fixture.read_bytes()
    try:
        fixture = json.loads(raw)
        catalog = Path(__file__).resolve().parents[1] / "src" / "preview_portrait_catalog_data.rs"
        catalog_bytes = catalog.read_text(encoding="utf-8").encode("utf-8")
        require(canonical_sha(fixture) == FIXTURE_SHA256, "unexpected QA fixture version")
        require(hashlib.sha256(catalog_bytes).hexdigest() == fixture["catalogSha256"],
                "bundled roster changed; regenerate and review the pinned test input")
        result = summarize(json.loads(args.trace.read_bytes()), fixture)
    except ValueError as exc:
        parser.exit(2, f"invalid picker trace: {exc}\n")
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
