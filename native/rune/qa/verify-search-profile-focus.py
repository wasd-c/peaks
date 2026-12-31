"""Events and open-tree checks for the synthetic Search → Player profile journey.

This module never launches Rune, activates a Windows window or touches the clipboard.
Use the isolated debug QA runner only after separate authorization and SHA pinning.
"""
from pathlib import Path
import argparse
import json

PLAYER = "quietly#EUW"
RECENT = "search-recent-1"
QUERY = "riot-id"
RESULT = "search-open-player"
BACK = "player-profile-back"
REFRESH = "player-profile-refresh"
CASES = (
    "keyboard-recent", "keyboard-entry", "keyboard-return",
    "keyboard-refresh", "pointer-entry", "pointer-return",
)
COPY = {
    # Default preview order: French → Korean → English.
    "fr": (0, "Profil", "Retour"),
    "ko": (1, "프로필", "뒤로"),
    "en": (2, "Profile", "Back"),
}


def tap(at, key):
    return {"t": at, "key": key, "wait_s": 1.5}


def key(at, name):
    return {"t": at, "type": "key", "name": name}


def focus(at, target):
    return {"t": at, "focus_key": target, "wait_s": 1.5}


def events(case, locale):
    cycles, _, _ = COPY[locale]
    plan = [tap(.16 + i*.16, "locale") for i in range(cycles)]
    plan.append(tap(.55, "search"))
    if case.startswith("pointer-"):
        plan += [tap(.82, RECENT), tap(1.70, RESULT)]
        if case == "pointer-return":
            plan.append(tap(2.40, BACK))
        return {"events": plan, "at": 2.85 if case == "pointer-return" else 2.18}

    plan += [{"t": .68, "type":"pointer-leave"}, focus(.80, RECENT), key(.94, "Enter")]
    if case == "keyboard-recent":
        return {"events": plan, "at": 1.35}
    plan += [focus(1.76, RESULT), key(1.90, "Enter")]
    if case == "keyboard-return":
        # No artificial focus reset: Enter works only if Back got real focus.
        plan.append(key(2.48, "Enter"))
    elif case == "keyboard-refresh":
        plan += [focus(2.50, REFRESH), key(2.66, "Enter")]
    return {"events": plan, "at": 3.13 if case == "keyboard-refresh" else
            (2.95 if case == "keyboard-return" else 2.35)}


def require(ok, message):
    if not ok:
        raise ValueError(message)


def walk(node):
    yield node
    for child in node.get("children", ()):
        yield from walk(child)


def one(nodes, target):
    result = [n for n in nodes if n.get("key") == target]
    require(len(result) == 1, f"expected one {target}, got {len(result)}")
    return result[0]


def verify(frame, case, locale):
    _, profile, back = COPY[locale]
    require(frame["viewport"] == [1080, 680] and frame["scale"] == 1 and
            frame["reduced_motion"], "wrong test viewport")
    painted = frame["elements"]
    at = tuple(walk(frame["accessibility"]))
    exposed = {n.get("key") for n in at}
    target = QUERY if case == "keyboard-recent" else (RESULT if case.endswith("return") else BACK)
    active = [n for n in painted if n.get("focused") and not n.get("inert")]
    require(len(active) == 1 and active[0].get("key") == target, f"focus did not reach {target}")
    require(active[0].get("focusVisible") == case.startswith("keyboard-"), "wrong keyboard/pointer modality")
    require("focused" in one(at, target).get("states", ()), "accessible focus/glyph disagree")
    require("mock-pin-form" not in exposed, "unrelated lock opened")
    if target == BACK:
        require(one(at, BACK).get("name") == back and one(at, BACK).get("role") == "button",
                "unexpected back control")
        require(QUERY not in exposed and RESULT not in exposed, "old search controls not withdrawn")
        require(any(PLAYER == n.get("name") for n in at), "wrong synthetic player in profile")
    else:
        require(BACK not in exposed and one(at, QUERY).get("value") == PLAYER,
                "previous result/input not restored")
        if target == RESULT:
            require(one(at, RESULT).get("name") == f"{profile} • {PLAYER}", "wrong result identity")
    return target


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("case", choices=CASES)
    parser.add_argument("--locale", choices=COPY, default="fr")
    parser.add_argument("--tree", type=Path, help="already-generated synthetic tree; no launch")
    args = parser.parse_args()
    if args.tree is None:
        print(json.dumps(events(args.case, args.locale), indent=2))
    else:
        try:
            target = verify(json.loads(args.tree.read_text(encoding="utf-8-sig")), args.case, args.locale)
        except (ValueError, KeyError) as err:
            parser.exit(1, f"{args.case}: {err}\n")
        print(f"{args.case}: {target} verified")


if __name__ == "__main__":
    main()
