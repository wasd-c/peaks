"""Read own-scope synthetic DX12 restore reports; never launch a process."""
import argparse
from collections import defaultdict
import json
from pathlib import Path
import re
import statistics

METRICS = ["privateWorkingSetBytes", "privateCommitBytes", "gpuDedicatedBytes",
           "gpuSharedBytes", "gpuCommittedBytes"]


def require(cond, why):
    if not cond:
        raise ValueError(why)


def checked(path, expected):
    require(path.is_file() and path.stat().st_size <= 1_000_000, "missing or excessive trace")
    d = json.loads(path.read_bytes())
    policy = d["policy"]
    require(d["schema"] == 1 and d["kind"] == "native-own-window-diagnostic"
            and d["binarySha256"] == expected and d["renderer"] == "DX12"
            and d["cleanExit"] is True and policy in ("keep", "release"),
            "wrong exact release, backend, scope or exit")
    require(d["attestedNativeHide"] == {"keep":"same HWND hidden",
                                        "release":"old HWND retired"}[policy],
            "hide policy not witnessed")
    require(d["nativeGeometryBefore"] == d["nativeGeometryAfter"]
            and len(d["nativeGeometryBefore"]) == 3, "size or DPI mismatch")
    d["scenes"] = {s["afterSec"]: s for s in d["hiddenSamples"]}
    require(len(d["hiddenSamples"]) == 2 and set(d["scenes"]) == {10,60},
            "need 10s and 60s endpoints")
    for s in d["scenes"].values():
        require(s["processCount"] in (1, 2) and s["processCount"] == d["baseline"]["processCount"] and 0 <= s["endMs"]-s["beginMs"] <= 2500
                and abs((s["beginMs"]+s["endMs"])/2 - 1000*s["afterSec"]) <= 2500,
                "timed sample or process scope mismatch")
        for counter in METRICS:
            v = s[counter]
            require((counter.startswith("gpu") and v is None)
                    or (type(v) is int and v >= 0), "invalid private or GPU counter")
    require(d["sameFrameDxgiUs"] is None, "renderer timestamp not collected by this probe")
    return d


def stat(seq, *, unit=1):
    values = [x/unit for x in seq if x is not None]
    return {"n": len(values),"median": round(statistics.median(values),3) if values else None}


def aggregate(rows):
    groups=defaultdict(list)
    for d in rows:
        groups[d["policy"]].append(d)
    require(set(groups) == {"keep","release"}
            and len(groups["keep"]) == len(groups["release"]), "need balanced policy traces")
    require(len({d["runName"] for d in rows}) == len(rows), "duplicated cycle")
    require(all(d["nativeGeometryBefore"] == rows[0]["nativeGeometryBefore"] for d in rows),
            "cross-run viewport or DPI mismatch")
    require(all(abs(d["frame"]["before"]["scrollPt"]-rows[0]["frame"]["before"]["scrollPt"]) <= .75
                for d in rows), "cross-run scroll mismatch")
    def group(items):
        return {
            "runs":len(items),
            "firstDrawAlreadyShownAndCorrect":sum(r["firstFrameAlreadyCorrect"] is True for r in items),
            "firstRuneShownDrawCorrect":sum(
                next((f["correct"] and f["gpuAdapter"] for f in r["frame"]["restoreFrames"]
                      if f["runeVisible"]), False) for r in items
            ),
            "actualScrollPt":[r["frame"]["before"]["scrollPt"] for r in items],
            "showToFirstCorrectSubmitMs":stat([d["showToFirstCorrectSubmitUs"] for d in items],unit=1000),
            "dxgiDisplayMs":None,
            "hiddenMiB":{
                seconds:{field:stat([d["scenes"][seconds][field] for d in items],unit=1024**2)
                         for field in METRICS} for seconds in (10,60)
            },
        }
    return {
        "scope":"synthetic non-input desktop, same DX12 release and same viewport; submission, not display",
        "binarySha256":rows[0]["binarySha256"],"geometryAndDpi":rows[0]["nativeGeometryBefore"],
        "keep":group(groups["keep"]),"release":group(groups["release"])
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--expected-sha256",required=True)
    parser.add_argument("reports", type=Path,nargs="+")
    a=parser.parse_args()
    try:
        require(re.fullmatch(r"[a-f0-9A-F]{64}",a.expected_sha256),"invalid expected SHA")
        print(json.dumps(aggregate([checked(p,a.expected_sha256.lower()) for p in a.reports]),
                         indent=2, allow_nan=False))
    except (OSError,ValueError,TypeError,KeyError) as err:
        parser.exit(2, f"Restore evidence rejected: {err}\n")


if __name__=="__main__":
    main()
