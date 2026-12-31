"""Check row geometry in the native LoL/TFT snapshot and preview tables."""
import argparse
import json
from pathlib import Path
from runpy import run_path

helpers = run_path(str(Path(__file__).with_name("compare-shared-account-grid.py")))


def validate(run, game, count, height):
    before, after = (
        json.loads(helpers["load"](run, f"{host}-live-{game}.tree.json"))
        for host in ("preview", "product")
    )
    rows = []
    for n in range(count):
        preview = helpers["relative"](before, "live-native-roster", f"live-row-{n}")
        product = helpers["relative"](after, "product-live-board", f"product-live-player-{n+1}")
        if preview[3] != height or product[3] != height:
            raise ValueError(f"{game} row {n}: wrong heights {preview[3]} and {product[3]}")
        delta = round(abs(preview[1]-product[1]), 3)
        rows.append({"row":n+1, "preview_y":preview[1], "product_y":product[1], "delta_pt":delta})
    maximum = max(row["delta_pt"] for row in rows)
    return {"game":game,"rows":count,"height_pt":height,"geometry_vertical_only":True,
            "max_delta_pt":maximum,"tolerance_pt":0.1,"matched":maximum<=0.1,"positions":rows}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("run", type=Path)
    run = parser.parse_args().run.resolve(strict=True)
    if run == helpers["TARGET"] or not run.is_relative_to(helpers["TARGET"]) or not run.is_dir():
        parser.error("expected a test directory within native/rune/target")
    report = [validate(run, "league", 10, 36), validate(run, "tft", 8, 42)]
    print(json.dumps(report,indent=2))
    return int(not all(result["matched"] for result in report))


if __name__ == "__main__":
    raise SystemExit(main())
