"""Verify #07 and synthetic account editing with the Windows headless CLI only."""
import argparse
import importlib.util
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("accounts_qa", HERE / "capture-account-pairs.py")
qa = importlib.util.module_from_spec(spec)
spec.loader.exec_module(qa)
require, keyed, walk, sha, read_json, write_json = (
    qa.require, qa.keyed, qa.walk, qa.sha, qa.read_json, qa.write_json
)
DIMS = (1080, 680)
SEEDS = (qa.FIRST, qa.SECOND, qa.THIRD)
TRIGGER = "card-a/account-card-actions/account-edit"
FAVORITES = ["account-favorite-" + suffix for suffix in ("global", "valorant", "league", "tft", "ask")]
GRID = ("card-a", "card-b", "card-c", "sidebar-current-account", "accounts-filter")
NICK = "Aurore demo"
INVALID_NICK = "a" * 65


def tap(t, key):
    return {"t": t, "key": key, "wait_s": 1.5}


def key(t, name, **mods):
    return {"t": t, "type": "key", "name": name, **mods}


def text(t, value):
    # Text events, not OS IME or clipboard.
    return {"t": t, "type": "ime", "commit": value}


def release(t):
    return {"t": t, "type": "pointer-leave"}


def scene(view):
    return view["accessibility"]


def keys(view):
    return {n.get("key") for n in walk(scene(view)) if n.get("key")}


def elem(view, name, suffix=None):
    hits = [n for n in view["elements"] if n.get("key") == name
            and (suffix is None or n.get("path", "").endswith(suffix))]
    require(len(hits) == 1, f"expected one {name} element, found {len(hits)}")
    return hits[0]


def names(node):
    return [n.get("name", "") for n in walk(node)]


def modal(view, modal_key, label, base):
    dialog = keyed(scene(view), modal_key)
    require(dialog.get("role") == "dialog" and dialog.get("name") == label
            and "modal" in dialog.get("states", []), f"{modal_key}: wrong or untrapped modal")
    for marker, rect in base.items():
        under = elem(view, marker)
        require(under["rect"] == rect and under.get("inert"),
                f"{modal_key}: {marker} not the verified, inert #04 backdrop")
    require(not keys(view) & {"account-a", "account-b", "account-c", "accounts-add",
                             "sidebar-current-account", "accounts-filter", "settings"},
            "modal exposes background controls to accessibility")
    return dialog


def control(node, key, label):
    n = keyed(node, key)
    require(n.get("name") == label, f"wrong French name for {key}: {n.get('name')!r}")
    return n


def focused_inside(view, dialog_key):
    path = elem(view, dialog_key)["path"] + "/"
    focused = [n for n in view["elements"] if n.get("focused")]
    require(len(focused) == 1 and focused[0].get("path", "").startswith(path)
            and not focused[0].get("inert"), f"focus escaped {dialog_key}")
    return focused[0].get("key")


def validate_edit(view, base, selected="global", nickname="", initial_focus=False):
    d = modal(view, "account-editor", "Modifier le compte", base)
    require(elem(view, "account-editor")["rect"] == [348.0, 49.0, 384.0, 582.0],
            "editor is not centered at the reference geometry")
    layer = elem(view, "account-editor-layer")
    require(layer["rect"] == [0.0, 0.0, *DIMS] and layer.get("fill") == "#00000080",
            "wrong scrim geometry or shade")
    control(d, "account-editor-identity", qa.FIRST)
    field = control(d, "account-nickname", "Surnom")
    require(field.get("role") in {"text-input", "multiline-text-input"} and field.get("value", "") == nickname,
            f"unexpected committed nickname: {field.get('value')!r}")
    if not nickname:
        require(field.get("placeholder") == qa.FIRST.split("#")[0],
                "actual empty field does not expose the synthetic Riot-name placeholder")
    listed = [n for n in walk(d) if n.get("key") in FAVORITES]
    require([n["key"] for n in listed] == FAVORITES,
            "favorite controls are missing, duplicated, or in the wrong order")
    checked = [n["key"] for n in listed if "checked" in n.get("states", [])]
    require(checked == ["account-favorite-" + selected], f"wrong favorite selection {checked!r}")
    require(("Jeu favori global \u00b7 VALORANT" in names(d)) == (selected == "global"),
            "global VALORANT context does not match the selected preference")
    control(d, "account-save", "Enregistrer")
    control(d, "account-edit-remove", "Supprimer le compte")
    control(d, "account-edit-close", "Fermer")
    require(keyed(d, "account-edit-portrait").get("role") == "button", "portrait is not interactive")
    if initial_focus:
        require(focused_inside(view, "account-editor") == "account-nickname",
                "opening from A did not focus the nickname")
    return d


def portraits(view, base, page, count):
    name = keyed(scene(view), "account-portrait-picker").get("name")
    require(name == "Choisir une ic\u00f4ne", "portrait picker lacks its French title")
    d = modal(view, "account-portrait-picker", name, base)
    entries = [n for n in walk(keyed(d, "account-portrait-results")) if n.get("role") == "button"]
    require(page in names(d) and len(entries) == count,
            f"wrong roster page: expected {page} and {count} entries, got {len(entries)}")
    require(len({n["key"] for n in entries}) == count, "portrait page contains duplicate entries")
    require("account-save" not in keys(view), "nested picker exposes the parent action")
    return d, [n["key"] for n in entries]


def validate_delete(view, base):
    d = modal(view, "account-editor", "Supprimer le compte ?", base)
    control(d, "account-editor-removal-identity", qa.FIRST)
    control(d, "account-editor-removal-explanation",
            "Le compte sera retir\u00e9 de Peaks. Ton compte Riot ne sera pas supprim\u00e9.")
    control(d, "account-delete-confirm", "Supprimer le compte")
    control(d, "account-delete-cancel", "Annuler")
    require(focused_inside(view, "account-editor") == "account-delete-cancel",
            "destructive confirmation did not focus the safe action")
    require("account-nickname" not in keys(view) and "account-save" not in keys(view),
            "edit form and delete confirmation are mixed")


def portrait_digest(view, image):
    # Inner crop avoids a focus outline, hover ring and corner mask.
    x, y, w, h = (round(n) for n in elem(view, "account-edit-portrait")["rect"])
    require(w == h == 96, "preview portrait is not the expected reference size")
    import hashlib
    with Image.open(image) as frame:
        return hashlib.sha256(frame.convert("RGB").crop((x+12, y+12, x+84, y+84)).tobytes()).hexdigest()


def cases():
    enter = [tap(.38, TRIGGER), release(.53)]
    favorite = enter + [tap(.78, "account-favorite-league"), release(.90)]
    chosen = favorite + [tap(1.05, "account-nickname"), text(1.20, NICK), tap(1.48, "account-save")]
    deleting = enter + [tap(.90, "account-edit-remove"), release(1.03)]
    picker = enter + [tap(.83, "account-edit-portrait"), release(.96)]
    page2 = picker + [tap(1.19, "account-portrait-next"), release(1.32)]
    league = picker + [tap(1.24, "account-portrait-league"), release(1.42)]
    query = league + [tap(1.60, "account-portrait-query"), text(1.78, "Ahri"), key(1.99, "Enter")]
    selected = query + [tap(2.42, "account-portrait-Ahri"), release(2.59)]
    portrait_saved = selected + [tap(2.91, "account-save"), tap(3.43, TRIGGER), release(3.59)]
    return [
        ("04-control", [], 1.32),
        ("07-edit", enter, 1.36),
        ("editor-trap", enter + [{"t": .72, "x": 96, "y": 550}, key(.96, "Tab"),
                                 key(1.10, "Tab"), key(1.26, "Tab", shift=True)], 1.55),
        ("editor-escape", enter + [key(.93, "Escape")], 1.28),
        ("favorite-draft", favorite, 1.19),
        ("favorite-saved", chosen + [tap(2.05, TRIGGER), release(2.18)], 2.45),
        ("reject-65", enter + [tap(.77, "account-nickname"), text(.95, INVALID_NICK), key(1.15, "Enter")], 1.47),
        ("portrait-valorant-page-1", picker, 1.23),
        ("portrait-valorant-page-2", page2, 1.66),
        ("portrait-league", league, 1.70),
        ("portrait-query", query, 2.38),
        ("portrait-selected", selected, 2.82),
        ("portrait-persisted", portrait_saved, 3.94),
        ("delete-confirmation", deleting, 1.27),
        ("delete-cancel", deleting + [tap(1.28, "account-delete-cancel"), release(1.36)], 1.68),
        ("delete-confirmed", deleting + [tap(1.29, "account-delete-confirm"), release(1.50)], 2.03),
    ]


def compare(out, captures, ref):
    record = out / "pair-manifest.json"
    write_json(record, [{
        "id": "07-edit", "electron": "07-edit.png", "rune": "07-edit.png",
        "width": DIMS[0], "height": DIMS[1], "locale": "fr", "scale": 1,
        "state": "FR synthetic unfiltered grid A/B/C, A active; editor A; empty nickname with Riot-name placeholder; inherited global VALORANT favorite",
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
    write_json(out / "pair-verification.json", {"reference": ref, "comparison": result[0]})
    return result[0]


def verify_case(name, view, image, state):
    require(tuple(view["viewport"]) == DIMS and view["scale"] == 1 and view["dark_system"]
            and view["reduced_motion"] and not view["animating"], f"{name}: unsettled capture")
    if name == "04-control":
        qa.validate_snapshot(view, DIMS, list(SEEDS), False)
        state["base"] = {marker: elem(view, marker)["rect"] for marker in GRID}
        return
    base = state["base"]
    if name == "07-edit":
        validate_edit(view, base, initial_focus=True)
        state["initial_portrait"] = portrait_digest(view, image)
    elif name == "editor-trap":
        validate_edit(view, base)
        focused_inside(view, "account-editor")
    elif name == "editor-escape":
        qa.validate_snapshot(view, DIMS, list(SEEDS), False)
        require(elem(view, "account-edit", TRIGGER).get("focused"), "Esc didn't restore A's edit trigger")
    elif name in {"favorite-draft", "favorite-saved"}:
        validate_edit(view, base, selected="league", nickname=NICK if name == "favorite-saved" else "")
    elif name == "reject-65":
        d = validate_edit(view, base, nickname=INVALID_NICK)
        require("disabled" in keyed(d, "account-save").get("states", [])
                and any(n.get("role") == "alert" for n in walk(d)),
                "native editor did not visibly reject 65 characters")
    elif name == "portrait-valorant-page-1":
        d, state["first_page"] = portraits(view, base, "1 / 3", 12)
        require(focused_inside(view, "account-portrait-picker") == "account-portrait-query",
                "portrait didn't focus its search")
        require("disabled" in keyed(d, "account-portrait-prev").get("states", []),
                "previous page active from first page")
    elif name == "portrait-valorant-page-2":
        _, rows = portraits(view, base, "2 / 3", 12)
        require(not set(rows) & set(state["first_page"]), "pagination repeated first page results")
    elif name == "portrait-league":
        portraits(view, base, "1 / 15", 12)
    elif name == "portrait-query":
        d, rows = portraits(view, base, "1 / 1", 1)
        require(rows == ["account-portrait-Ahri"]
                and keyed(d, "account-portrait-query").get("value") == "Ahri", "wrong query result")
        control(d, rows[0], "Ahri")
    elif name in {"portrait-selected", "portrait-persisted"}:
        validate_edit(view, base)
        actual = portrait_digest(view, image)
        require(actual != state["initial_portrait"], "Ahri selection left the original portrait intact")
        if name == "portrait-selected":
            state["selected_portrait"] = actual
            require(focused_inside(view, "account-editor") == "account-edit-portrait",
                    "selection did not restore portrait focus")
        else:
            require(actual == state["selected_portrait"], "accepted portrait changed after save and reopen")
    elif name == "delete-confirmation":
        validate_delete(view, base)
    elif name == "delete-cancel":
        validate_edit(view, base)
        require(focused_inside(view, "account-editor") == "account-edit-remove",
                "cancel did not restore the removal trigger")
    elif name == "delete-confirmed":
        require(not keys(view) & {"account-editor", "account-a", "sidebar-current-account"},
                "confirmed removed account is still shown or active")
        require([n["name"] for n in walk(scene(view)) if n.get("role") == "list-item"]
                == list(SEEDS[1:]), "removal changed the wrong account(s) or order")
        keyed(scene(view), "accounts-add")
    relevant = [w for w in view.get("warnings", []) if "account-editor" in str(w)
                or "account-portrait" in str(w)]
    if relevant:
        state.setdefault("editor_warnings", {})[name] = relevant


def run(exe, expected, out):
    source = read_json(qa.REFERENCES / "manifest.json")
    require((source["data"], source["network"], source["motion"]) == ("synthetic", "off", "reduced"),
            "unexpected reference provenance")
    refs = {entry["file"]: entry for entry in source["frames"]}
    for file in ("04-grid.png", "07-edit.png"):
        ref = refs[file]
        require((ref["locale"], ref["streamer"], ref["width"], ref["height"]) == ("fr", False, *DIMS)
                and sha(qa.REFERENCES / file) == ref["sha256"], f"changed/unmatched reference {file}")
    captures = out / "captures"
    captures.mkdir()
    state, verified, failures = {}, [], {}
    visual = None
    with tempfile.TemporaryDirectory(prefix="isolated-", dir=out) as s:
        temp = Path(s)
        staged = temp / "peaks-rune.exe"
        shutil.copyfile(exe, staged)
        require(sha(staged) == expected, "executable changed during staging")
        for name, events, at in cases():
            home = temp / name
            home.mkdir()
            try:
                view, image = qa.capture(staged, home, captures, name + ".png", events, DIMS, at)
                verify_case(name, view, image, state)
                verified.append({"case": name, "png_sha256": sha(image)})
                print(f"{name}: verified", flush=True)
                if name == "07-edit":
                    visual = compare(out, captures, refs["07-edit.png"])
            except (ValueError, KeyError, OSError, subprocess.TimeoutExpired) as exc:
                failures[name] = str(exc)
                print(f"{name}: {exc}", flush=True)
                if name in {"04-control", "07-edit"}:
                    break
    write_json(out / "verification.json", {
        "exe_sha256": expected, "references": [refs["04-grid.png"], refs["07-edit.png"]],
        "cases": verified, "failures": failures, "comparison": visual,
        "warnings": state.get("editor_warnings", {}),
        "delete_observation": "The gated confirmation and post-ACK removal are captured separately. "
                              "The worker can ACK within one frame; this recipe does not time the pending interval.",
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
        parser.exit(2, f"Unverified editor: {exc}\n")


if __name__ == "__main__":
    main()
