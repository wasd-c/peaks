"""Compare the team report geometry, not hidden or differing presentation data."""
import argparse
import json
from pathlib import Path
from runpy import run_path

helpers = run_path(str(Path(__file__).with_name("compare-shared-account-grid.py")))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("run", type=Path)
    run = parser.parse_args().run.resolve(strict=True)
    if run == helpers["TARGET"] or not run.is_relative_to(helpers["TARGET"]) or not run.is_dir():
        parser.error("expected a report proof directory in native/rune/target")
    left, right = (json.loads(helpers["load"](run, host + "-report.tree.json"))
                   for host in ("preview", "product"))
    roots = ("completed-match-scoreboard", "product-valorant-scoreboard")
    observed = []
    for t in range(2):
        items = [(f"abyss-team-{t}", f"product-report-team-{t+1}"),
                 (f"abyss-cards-{t}", f"product-report-roster-{t+1}-0")]
        items += [(f"player-history-team-{t}-{n}", f"product-report-player-{5*t+n+1}") for n in range(5)]
        for a,b in items:
            p = helpers["relative"](left, roots[0], a)
            q = helpers["relative"](right, roots[1], b)
            delta = round(max(abs(x-y) for x,y in zip(p,q,strict=True)),3)
            observed.append({"key":b,"preview":p,"product":q,"max_delta_pt":delta})
    maximum = max(item["max_delta_pt"] for item in observed)
    report = {"geometry_only":True,"elements":len(observed),"max_delta_pt":maximum,
              "tolerance_pt":0.1,"matched":maximum<=0.1,"boxes":observed}
    print(json.dumps(report,indent=2))
    return int(not report["matched"])


if __name__ == "__main__":
    raise SystemExit(main())
