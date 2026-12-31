"""Verify owned account details #09 and its Abyss round trip in headless Windows."""
import argparse
import importlib.util
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image, ImageStat

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("accounts_qa", HERE / "capture-account-pairs.py")
qa = importlib.util.module_from_spec(spec)
spec.loader.exec_module(qa)
require, keyed, walk, sha, read_json, write_json = (
    qa.require, qa.keyed, qa.walk, qa.sha, qa.read_json, qa.write_json,
)

DIMS = (1280, 720)
GAME_ROWS = [
    ["v-1", "v-2", "lol-profile-0", "tft-profile-0"],
    ["v-3", "lol-profile-1", "tft-profile-1"],
    ["lol-profile-2", "tft-profile-2"],
]
DAY_LABELS = ["Aujourd\u2019hui", "Hier", "Mardi 15 d\u00e9cembre"]
DAY_SUMMARIES = [
    ("3 V \u00b7 0 D", "1/1 Top 4", "+5", "RR", "+22", "LP", "+33"),
    ("2 V \u00b7 0 D", "1/1 Top 4", "+24", "RR", "+22", "LP", "+33"),
    ("0 V \u00b7 1 D", "0/1 Top 4", "\u221218", "LP", "\u221221"),
]
# Ordered or signed values from AccountMatchHistory's account-A projection,
# not the rejected top-level Ascent score, a foreign account, or live data.
ROW_VALUES = {
    "v-1": ("Abyss", "Omen \u00b7 Comp\u00e9tition", "13", ":", "8", "24 / 13 / 6",
            "318", "ACS", "+21", "RR", "04:58", "34:12"),
    "v-2": ("Ascent", "Omen \u00b7 Comp\u00e9tition", "13", ":", "8", "24 / 13 / 6",
            "318", "ACS", "\u221216", "RR", "02:40", "35m"),
    "v-3": ("Lotus", "Omen \u00b7 Comp\u00e9tition", "13", ":", "8", "24 / 13 / 6",
            "318", "ACS", "+24", "RR", "05:40", "36m"),
    "lol-profile-0": ("Ahri", "12 / 4 / 9", "Victoire", "7,5", "CS / min", "26",
                      "Vision", "+22", "LP", "02:40", "30m"),
    "lol-profile-1": ("Ahri", "10 / 5 / 9", "Victoire", "7,0", "CS / min", "26",
                      "Vision", "+22", "LP", "02:40", "32m"),
    "lol-profile-2": ("Jinx", "8 / 6 / 9", "D\u00e9faite", "6,6", "CS / min", "26",
                      "Vision", "\u221218", "LP", "02:40", "34m"),
    "tft-profile-0": ("#1", "Class\u00e9e", "+33", "LP", "00:40", "33m", "9", "142",
                      "Niveau", "D\u00e9g\u00e2ts aux joueurs", "Sentinelle", "Bel'Veth",
                      "Jinx", "Bard", "Fiora", "Illaoi", "Aurora", "Akali"),
    "tft-profile-1": ("#3", "Class\u00e9e", "+33", "LP", "00:40", "32m", "8", "111",
                      "Niveau", "D\u00e9g\u00e2ts aux joueurs", "Briar"),
    "tft-profile-2": ("#6", "Class\u00e9e", "\u221221", "LP", "00:40", "30m", "7", "80",
                      "Niveau", "D\u00e9g\u00e2ts aux joueurs", "Briar"),
}
ROW_KEYS = {f"account-history-{r}" for r in ROW_VALUES}
HEADER_DIVERGENCE = (
    "Reference header offers Connecter le client Riot; Rune's active synthetic A "
    "keeps D\u00e9marrer. The recipe never launches a game, copies a code or contacts Riot."
)


def tap(t, k):
    return {"t": t, "key": k, "wait_s": 1.0}


def key(t, name):
    return {"t": t, "type": "key", "name": name}


def leave(t):
    return {"t": t, "type": "pointer-leave"}


def scroll(t, dy):
    return {"t": t, "type": "wheel", "x": 1090, "y": 620, "dy": dy}


def a11y(view):
    return view["accessibility"]


def a11y_keys(view):
    return {n.get("key") for n in walk(a11y(view)) if n.get("key")}


def painted(view, k, *, required=True):
    matches = [e for e in view["elements"] if e.get("key") == k]
    require(len(matches) == 1 or (not required and not matches),
            f"expected one paint key {k}, got {len(matches)}")
    return matches[0] if matches else None


def descendants(view, parent):
    prefix = parent["path"] + "/"
    return [e for e in view["elements"] if e.get("path", "").startswith(prefix)]


def labels(nodes):
    return {value for n in nodes for value in (n.get("label"), n.get("text"), n.get("name")) if value}


def tokens(rows):
    return {token for token in rows if token}


def expect_tokens(observed, expected, description):
    missing = tokens(expected) - tokens(observed)
    require(not missing, f"{description}: missing {sorted(missing)!r}; got {sorted(observed)!r}")


def settled(view):
    require(tuple(view["viewport"]) == DIMS and view["scale"] == 1 and view["reduced_motion"]
            and view["dark_system"] and not view["animating"], "incorrect theme/scale or unsettled frame")


def verify_header(view, image, require_history=True):
    require(keyed(a11y(view), "sidebar-current-account").get("name") == qa.FIRST, "A is not the active fixture")
    heading = painted(view, "account-detail-heading")
    ranks = painted(view, "account-detail-ranks")
    identity = labels([heading, *descendants(view, heading)])
    require(qa.FIRST in identity and any("EUW" in x and "284" in x for x in identity),
            f"wrong owned identity, region or level: {sorted(identity)!r}")
    rank_entries = descendants(view, ranks)
    rank_text = labels(rank_entries)
    require(all(any(token in value for value in rank_text) for token in ("62 LP", "74 RR", "31 LP")),
            f"missing/different rank values: {sorted(rank_text)!r}")
    for k, expected in {
        "open-league-profile": "League of Legends \u00b7 Diamant IV \u00b7 62 LP",
        "open-valorant-profile": "VALORANT \u00b7 Ascendant II \u00b7 74 RR",
        "open-tft-profile": "Teamfight Tactics \u00b7 \u00c9meraude II \u00b7 31 LP",
    }.items():
        slot = keyed(a11y(view), k)
        require(slot.get("name") == expected and slot.get("role") == "button",
                f"rank label does not match the owned badge: {slot.get('name')!r}")
        x, y, w, h = slot["bounds"]
        # The decorative 47px emblem starts after a 22px game mark + 6px gap.
        with Image.open(image) as frame:
            emblem = frame.convert("RGB").crop((round(x + 33), round(y + 5),
                                                round(x + 69), round(y + h - 5)))
            require(max(ImageStat.Stat(emblem).stddev) > 10, f"unpainted emblem: {k}")
    if require_history:
        selected = keyed(a11y(view), "account-detail-matches")
        require(any(s in selected.get("states", []) for s in ("checked", "selected")),
                "the match tab is not selected")
        require(any("9" == x or re.search(r"\b9\b", x)
                    for x in labels([selected, *walk(selected), *descendants(view, painted(view,"account-detail-matches"))])),
                "tab count is not exactly nine")
    for title in ("account-detail-matches", "account-detail-security"):
        keyed(a11y(view), title)
    cta = keyed(a11y(view), "account-profile-action")
    require(cta.get("name") == "D\u00e9marrer", "unexpected CTA for the active demo account")


def verify_rows(view, observed, wanted, *, reference_fold=False):
    listing = painted(view, "account-history")
    require(listing.get("label") == "Historique des parties" and listing.get("role") == "region",
            "nonlocalized list or unavailable activity")
    for day_index in wanted:
        expected = GAME_ROWS[day_index]
        section = painted(view, f"account-history-day-{day_index}")
        children = descendants(view, section)
        counter = [e for e in children if e.get("key") == "history-day-summary"]
        require(len(counter) == 1, f"day {day_index} has no summary")
        require(DAY_LABELS[day_index] in labels(children), "wrong local date group")
        expect_tokens(labels(descendants(view, counter[0])), DAY_SUMMARIES[day_index], "wrong day summary")
        recorded = [e for e in children if e.get("key") in ROW_KEYS]
        require([e["key"] for e in recorded] == [f"account-history-{id}" for id in expected],
                f"wrong chronological order/count on day {day_index}")
        for identifier, e in zip(expected, recorded, strict=True):
            wanted_role = "button" if identifier == "v-1" else "listitem"
            require(e.get("role") in {wanted_role, "list-item" if wanted_role == "listitem" else wanted_role}
                    and bool(e.get("focusable")) == (identifier == "v-1"),
                    f"{identifier}: nonported report must not have a keyboard action")
            require(e["rect"][3] == (134.0 if identifier.startswith("tft") else 64.0),
                    f"{identifier}: incorrect row class/height")
            expect_tokens(labels(descendants(view,e)), ROW_VALUES[identifier], identifier)
            observed[identifier] = e["rect"]
    if reference_fold:
        first = [observed[r] for r in GAME_ROWS[0]]
        require(all(abs(rect[0] - 273) <= 2 and abs(rect[2] - 960) <= 4 for rect in first),
                f"first page rows do not share the reference content band: {first}")
        require(all(abs(rect[1] - y) <= 4 for rect, y in zip(first, (360,428,496,564), strict=True)),
                f"first page rows not aligned to reference fold: {first}")
        tile = keyed(a11y(view), "account-history-v-1")
        require(tile.get("role") == "button" and "click" in tile.get("actions", []),
                "Abyss not keyboard- and accessibility-actionable")


def verify_row_art(view, image, top):
    # A successful activity reply can precede thumbnail decoding. Reject
    # captures that show the right text but still contain loading placeholders.
    with Image.open(image) as frame:
        frame = frame.convert("RGB")
        for identifier in GAME_ROWS[0][:3]:
            x, y, _, _ = map(round, top[identifier])
            media = frame.crop((x + 16, y + 12, x + 96, y + 49))
            require(max(ImageStat.Stat(media).stddev) > 14, f"{identifier}: missing painted match art")
        board = painted(view, "account-history-tft-profile-0")
        units = [e for e in descendants(view, board) if (e.get("key") or "").startswith("history-unit-")]
        require(len(units) == 8, "precondition: all eight TFT portraits in the first board")
        for tile in units:
            x, y, _, _ = map(round, tile["rect"])
            portrait = frame.crop((x + 5, y + 21, x + 38, y + 43))
            require(max(ImageStat.Stat(portrait).stddev) > 11, f"{tile['key']}: missing painted TFT portrait")


def check_protected(view, image):
    verify_header(view, image, require_history=False)
    require("account-history" not in a11y_keys(view) and not (a11y_keys(view) & ROW_KEYS),
            "security tab retains navigable history")
    pane = keyed(a11y(view), "account-detail-protection")
    clause = painted(view, "account-detail-protection")
    scope = [pane, *walk(pane), clause, *descendants(view, clause)]
    require("Session r\u00e9utilisable simul\u00e9e" in labels(scope), "security tab omitted the mock session disclosure")
    # Inspect the mock code control only; never press it or use an OS clipboard.
    button = keyed(a11y(view), "account-copy-totp")
    require(button.get("role") == "button" and bool(button.get("name")), "demo copy affordance missing")
    require(not any(n.get("value") or re.fullmatch(r"\d{4,8}", n.get("name", ""))
                    for n in walk(pane)), "a PIN or OTP value is exposed")


def verify_report(view):
    require("account-history" not in a11y_keys(view), "Abyss left the previous history exposed")
    require("val-back" in a11y_keys(view) and painted(view, "valorant-match-report-scroll"),
            "Abyss did not open the actual report surface")
    names = labels([*walk(a11y(view)), *view["elements"]])
    require("Abyss" in names and any(re.search(r"\b13\s*[:\-\u00b7\u2013\u2014]\s*8\b", v) for v in names),
            "the opened report is not fixture Abyss 13–8")


def compare(out, captures, ref):
    record = out / "pair-manifest.json"
    write_json(record, [{
        "id": "09-details", "electron": "09-details.png", "rune": "09-details.png",
        "width": DIMS[0], "height": DIMS[1], "locale": "fr", "scale": 1,
        "state": "Owned active A, FR, unmasked; account matches tab with nine owned fixture matches and initial scroll position.",
    }])
    compare_run = subprocess.run(
        [sys.executable, "-B", str(HERE / "compare_pairs.py"), "--manifest", str(record),
         "--electron", str(qa.REFERENCES), "--rune", str(captures),
         "--out", str(out / "comparison")],
        check=False, creationflags=subprocess.CREATE_NO_WINDOW,
    )
    require(compare_run.returncode in (0, 1), f"pixel comparator exited {compare_run.returncode}")
    result = read_json(out / "comparison/report.json")["results"]
    require(len(result) == 1 and result[0]["status"] in {"different", "exact"}, "comparison not generated")
    write_json(out / "pair-verification.json", {"reference": ref, "comparison": result[0],
                                               "known_header_difference": HEADER_DIVERGENCE})
    return result[0]


def run(exe, expected, out):
    source = read_json(qa.REFERENCES / "manifest.json")
    require((source["data"], source["network"], source["motion"]) == ("synthetic", "off", "reduced"),
            "unexpected reference provenance")
    ref = next(x for x in source["frames"] if x["file"] == "09-details.png")
    require((ref["locale"], ref["streamer"], ref["width"], ref["height"]) == ("fr", False, *DIMS)
            and sha(qa.REFERENCES / ref["file"]) == ref["sha256"], "unexpected reference dimensions/SHA")
    open_a = [tap(.40, "account-a"), leave(.55)]
    report = open_a + [{"t": 1.18, "focus_key": "account-history-v-1"}, key(1.40, "Enter"), leave(1.55)]
    security = open_a + [tap(1.22, "account-detail-security"), leave(1.38)]
    tests = [
        ("09-details", open_a, 5.85),
        ("details-scroll", open_a + [scroll(1.13, -530), leave(1.60)], 2.00),
        ("details-report", report, 2.15),
        ("details-return", report + [tap(2.10, "val-back"), leave(2.27)], 2.80),
        ("details-security", security, 1.81),
        ("details-security-return", security + [tap(1.62, "account-detail-matches"), leave(1.80)], 2.24),
        ("details-other", [tap(.40, "account-b"), leave(.57)], 1.65),
        ("details-streamer", open_a + [tap(1.20, "settings"), tap(1.55, "preview-streamer"),
                                     tap(1.83, "accounts"), leave(2.00)], 2.40),
        ("details-locked", open_a + [tap(1.25, "preview-lock"), leave(1.40)], 1.92),
    ]
    captures = out / "captures"
    captures.mkdir()
    observations = {}
    verified, failures = [], {}
    visual = None
    with tempfile.TemporaryDirectory(prefix="isolated-", dir=out) as path:
        root = Path(path)
        staged = root / "peaks-rune.exe"
        shutil.copyfile(exe, staged)
        require(sha(staged) == expected, "executable changed during staging")
        for label, sequence, at in tests:
            home = root / label
            home.mkdir()
            try:
                view, image = qa.capture(staged, home, captures, label + ".png", sequence, DIMS, at)
                settled(view)
                if label in {"09-details", "details-return", "details-security-return"}:
                    verify_header(view, image)
                    top = {}
                    verify_rows(view, top, [0], reference_fold=(label == "09-details"))
                    if label == "09-details":
                        verify_row_art(view, image, top)
                        observations["top"] = top
                    if label == "details-return":
                        require("focused" in keyed(a11y(view), "account-history-v-1").get("states", []),
                                "report return did not restore focus to Abyss")
                elif label == "details-scroll":
                    bottom = {}
                    verify_rows(view, bottom, [1,2])
                    observations["scroll"] = bottom
                    last = bottom["tft-profile-2"]
                    require(76 <= last[1] <= DIMS[1] - 100, f"last owned match did not enter viewport: {last}")
                elif label == "details-report":
                    verify_report(view)
                elif label == "details-security":
                    check_protected(view, image)
                elif label == "details-other":
                    expect_tokens(labels(walk(a11y(view))), {qa.SECOND}, "B fixture was not opened")
                    require(not a11y_keys(view) & ROW_KEYS
                            and not any(e.get("key") in ROW_KEYS for e in view["elements"]),
                            "owned A match appeared under a different account")
                elif label in {"details-streamer", "details-locked"}:
                    require(not a11y_keys(view) & (ROW_KEYS | {"account-history", "account-detail-protection"})
                            and not any(e.get("key") in ROW_KEYS for e in view["elements"]),
                            "history leaked across the privacy gate")
                    require(qa.FIRST not in str(a11y(view)), "full owner identity exposed")
                    if label == "details-streamer":
                        require(any(x.startswith("Joueur ") for x in labels(walk(a11y(view)))),
                                "streamer path did not present anonymized fixture aliases")
                    else:
                        require("preview-pin" in a11y_keys(view) and "preview-lock" not in a11y_keys(view),
                                "the protected preview PIN screen did not replace the detail")
                verified.append({"case": label, "rune_sha256": sha(image), "warnings": view.get("warnings", [])})
                print(f"{label}: verified", flush=True)
            except (ValueError, KeyError, OSError, subprocess.TimeoutExpired) as exc:
                failures[label] = str(exc)
                print(f"{label}: {exc}", flush=True)
    # Both the initial frame and scrolled data are prerequisites for claiming a
    # pair. Secondary callback failures do not hide comparable visual evidence.
    if all(any(v["case"] == key for v in verified) for key in ("09-details", "details-scroll")):
        visual = compare(out, captures, ref)
    write_json(out / "verification.json", {
        "exe_sha256": expected, "reference": ref, "comparison": visual,
        "cases": verified, "failures": failures, "rows": observations,
        "known_header_difference": HEADER_DIVERGENCE,
        "ported_match_reports": ["v-1"],
    })
    require(not failures, f"{len(failures)} failed/headless cases; see {out.name}/verification.json")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", required=True, type=Path)
    parser.add_argument("--sha256", required=True)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    exe, out = args.exe.resolve(), args.out.resolve()
    try:
        require(sys.platform == "win32", "the recipe expects native Windows")
        require(exe.is_relative_to(qa.TARGET) and exe.suffix.lower() == ".exe", "not a worktree executable")
        require(out != qa.TARGET and out.is_relative_to(qa.TARGET), "choose a fresh worktree target directory")
        expected = args.sha256.lower()
        require(re.fullmatch(r"[a-f0-9]{64}", expected) and sha(exe) == expected, "unexpected executable SHA-256")
        out.mkdir(parents=True, exist_ok=False)
        run(exe, expected, out)
    except (ValueError, KeyError, OSError, subprocess.TimeoutExpired) as exc:
        parser.exit(2, f"Unverified account detail: {exc}\n")


if __name__ == "__main__":
    main()
