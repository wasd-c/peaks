"""Audit the synthetic PEAKS_READER_A11Y trees emitted by Rust Reader tests.
No child process, snapshot, UI input, profile, network, or clipboard access.
"""
from pathlib import Path
import json
import re
import sys
import unicodedata

MARKER = "PEAKS_READER_A11Y "
SCENES = {
    "history-empty", "history-incomplete", "locked-signed-out-ko", "roster-fr",
    "history-begin", "history-page-one", "history-page-two", "report-pending",
    "report-ready", "return-report-origin", "history-previous",
    "return-account-origin", "privacy-after-late", "malformed-startup-stays-offline",
    "report-valid-but-missing", "report-missing-return",
    "mixed-archive", "mixed-report-tft", "mixed-report-league", "mixed-report-unknown",
    "expanded-report-rounds",
}
# Other fixtures also dump trees; these are covered by their own Rust tests,
# not this independent history/report verifier. Never count them as evidence.
SUPPLEMENTAL_SCENES = {
    "vault-lock-confirmed", "owned-snapshot-cards", "private-snapshot-cards",
    "bound-host-locked-status", "bound-host-unexpected-unlocked", "product-motion-enabled",
    "detailed-other-game", "vault-lock-unconfirmed", "product-search-fixture-result",
    "fixture-pin-rejected-and-cleared", "secure-fixture-pin-before-submit",
    "product-watchlist-saved", "product-watchlist-detail", "product-shared-watchlist-all",
    "product-shared-watchlist-selected",
}
ROUTES = {"product-accounts", "product-history", "product-report"}
CANARIES = ("not exposed", "badge-private")
def archive_label(map_name, duration=True, locale="fr"):
    result = "Victoire" if locale == "fr" else "Win"
    return (f"VALORANT • {result} • Competitive • {map_name} • 13-8 • +21 RR"
            + (" • 0 s" if duration else ""))


PAGE_ONE = tuple(archive_label(map_name, map_name != "Ascent") for map_name in
                 ("Abyss", "Ascent", "Bind", "Breeze", "Haven", "Icebox", "Lotus", "Pearl"))
PAGE_TWO = (archive_label("Split"),)
MIXED_LABELS = ("Teamfight Tactics • Top 4 • 4 • 0 LP • 0 s",
                "League of Legends • Defeat • 7-14 • -21 LP", "Recorded match")
MIXED_REPORT_SCENES = dict(zip(("mixed-report-tft", "mixed-report-league", "mixed-report-unknown"),
                               MIXED_LABELS, strict=True))


def require(ok, message):
    if not ok:
        raise ValueError(message)


def walk(node):
    yield node
    for child in node.get("children", ()):
        yield from walk(child)


def normalized(value):
    return " ".join(unicodedata.normalize("NFC", value or "").split())


def verify_scene(tag, raw):
    require(raw.get("name") == "Isolated reader test" and raw.get("role") == "window",
            "expected the isolated synthetic test scene")
    nodes = tuple(walk(raw))
    keyed = {n["key"]: n for n in nodes if n.get("key")}
    require(len(keyed) == sum(bool(n.get("key")) for n in nodes), "duplicate keys")
    all_labels = {normalized(n.get("name")) for n in nodes}
    row_names = [n for n in nodes if re.fullmatch(r"product-report-[0-9]+", n.get("key") or "")]
    for value in (n.get(field) for n in nodes for field in ("name", "value", "description")):
        if isinstance(value, str):
            require(not any(c in value for c in CANARIES), "private fixture canary exposed")

    def named(key, label, role):
        node = keyed.get(key, {})
        require(normalized(node.get("name")) == label and node.get("role") == role,
                f"wrong label/role: {key}")
        if role == "button":
            require({"click", "focus"} <= set(node.get("actions", ())) and
                    "disabled" not in node.get("states", ()), f"unreachable button: {key}")
        if role == "status":
            require("live-polite" in node.get("states", ()), f"silent live status: {key}")

    def focus(target):
        actual = [n.get("key") for n in nodes if "focused" in n.get("states", ())]
        require(actual == [target], f"expected unique accessibility focus on {target}")

    def route(root=None):
        require((set() if root is None else {root}) == ROUTES & keyed.keys(),
                "unexpected accessible route; old route exposed")

    def absent(*keys):
        require(not (set(keys) & keyed.keys()), "stale/incorrect control exposed")

    def labels(*wanted):
        require(set(wanted) <= all_labels, "missing expected fixture label")

    def history(locale="fr"):
        french = locale == "fr"
        route("product-history")
        named("product-history", "Historique des parties" if french else "Match history", "region")
        named("product-back", "Retour" if french else "Back", "button")
        absent("product-account-0", "product-report-detail", "product-report-missing")

    if tag in {"history-empty", "history-incomplete"}:
        history("en")
        empty = tag == "history-empty"
        named("product-history-empty" if empty else "product-history-error",
              "No recorded matches" if empty else "History unavailable", "status")
        absent("product-history-error" if empty else "product-history-empty",
               "product-history-next", "product-history-back", "product-loading")
        require(not row_names, "phantom report rows in empty/error state")
        focus("product-back")
    elif tag == "locked-signed-out-ko":
        route()
        named("product-locked", "보관함 잠김", "status")
        named("product-locked-status", "로그아웃됨", "status")
        named("product-locked-check", "클라이언트 상태 확인", "button")
        absent("product-account-0", "product-back", "product-report-0", "product-loading")
        focus("product-heading")
    elif tag in {"roster-fr", "return-account-origin"}:
        route("product-accounts")
        named("product-accounts", "Comptes", "region")
        named("product-account-0", "Compte 1 • actif", "button")
        named("product-refresh", "Actualiser", "button")
        absent("product-back", "product-report-0", "product-loading")
        focus("product-heading" if tag == "roster-fr" else "product-account-0")
    elif tag == "history-begin":
        history()
        named("product-loading", "Chargement…", "status")
        require(not row_names, "rows exposed before first acknowledgement")
        absent("product-history-next", "product-history-back")
        focus("product-back")
    elif tag in {"history-page-one", "history-page-two", "return-report-origin", "history-previous"}:
        history()
        first = tag in {"history-page-one", "history-previous"}
        expected = PAGE_ONE if first else PAGE_TWO
        require([n["key"] for n in row_names] ==
                [f"product-report-{i}" for i in range(len(expected))], "wrong row count/order")
        for i, label in enumerate(expected):
            named(f"product-report-{i}", label, "button")
        labels("1/2" if first else "2/2")
        named("product-history-next" if first else "product-history-back",
              "Page suivante" if first else "Page précédente", "button")
        absent("product-history-back" if first else "product-history-next",
               "product-history-empty", "product-history-error", "product-loading")
        focus("product-report-0" if tag == "return-report-origin" else "product-back")
    elif tag == "mixed-archive":
        history("en")
        require([node["key"] for node in row_names] == [f"product-report-{i}" for i in range(3)],
                "wrong mixed-game row order")
        for i, label in enumerate(MIXED_LABELS):
            named(f"product-report-{i}", label, "button")
        absent("product-history-next", "product-history-back", "product-loading")
        focus("product-back")
    elif tag in MIXED_REPORT_SCENES:
        route("product-report")
        named("product-report", "Match report", "region")
        named("product-report-summary", MIXED_REPORT_SCENES[tag], "label")
        named("product-back", "Back", "button")
        require(not row_names, "history row exposed in report")
        absent("product-account-0", "product-loading", "product-report-missing")
        focus("product-back")
    elif tag in {"report-pending", "report-ready", "expanded-report-rounds"}:
        route("product-report")
        named("product-report", "Rapport de partie", "region")
        named("product-back", "Retour", "button")
        absent("product-account-0", "product-history-back", "product-history-next", "product-report-0")
        focus("product-back")
        if tag == "report-pending":
            named("product-loading", "Chargement…", "status")
            absent("product-report-detail", "product-report-summary", "product-report-missing")
        else:
            require(keyed.get("product-report-detail", {}).get("role") == "group", "report not exposed")
            named("product-report-summary", PAGE_TWO[0], "label")
            labels(PAGE_TWO[0], "Équipe 1 • 2", "Équipe 2 • 0", "Équipe 3", "Équipe 4",
                   "K/D/A 24/13/6", "Manches: 2")
            require(not ({"Équipe 3 • 0", "Équipe 4 • 0"} & all_labels),
                    "absent/null player counts were displayed as 0")
            absent("product-loading", "product-report-missing")
            if tag == "expanded-report-rounds":
                named("product-timeline-toggle", "Masquer les manches", "button")
                named("product-report-round-1", "Manche 1 · Victoire · Pose du spike", "label")
                named("product-report-round-2", "Manche 2 · Défaite · Élimination", "label")
            else:
                named("product-timeline-toggle", "Afficher les manches", "button")
                absent("product-report-round-1", "product-report-round-2")
    elif tag == "privacy-after-late":
        route()
        named("product-private", "Mode privé", "status")
        focus("product-heading")
        require(not row_names and not any("click" in n.get("actions", ()) for n in nodes),
                "old panel interactive after revocation")
        require(not (set(PAGE_ONE + PAGE_TWO + MIXED_LABELS) & all_labels), "stale report text visible")
    elif tag == "malformed-startup-stays-offline":
        route()
        named("product-unavailable", "Service unavailable", "status")
        named("product-refresh", "Connect to service", "button")
        focus("product-heading")
        absent("product-loading", "product-back", "product-account-0", "product-report-0")
    elif tag == "report-valid-but-missing":
        route("product-report")
        named("product-report", "Match report", "region")
        named("product-report-missing", "Report unavailable", "status")
        named("product-back", "Back", "button")
        focus("product-back")
        absent("product-loading", "product-report-detail", "product-account-0")
    elif tag == "report-missing-return":
        history("en")
        named("product-report-0", archive_label("Abyss", locale="en"), "button")
        require([n["key"] for n in row_names] == ["product-report-0"], "extra history rows")
        focus("product-report-0")
        absent("product-loading", "product-history-next", "product-history-back")


def verify_log(source):
    seen = set()
    ok = 0
    for line in source:
        if line.startswith("test result:"):
            require(re.match(r"^test result: ok\. [1-9][0-9]* passed; 0 failed;", line),
                    "Rust test run failed or empty")
            ok += 1
        if MARKER not in line:
            continue
        tag, payload = line.split(MARKER, 1)[1].split(" ", 1)
        if tag in SUPPLEMENTAL_SCENES:
            continue
        require(tag in SCENES and tag not in seen, "unexpected or repeated scene")
        try:
            verify_scene(tag, json.loads(payload))
        except (ValueError, KeyError) as e:
            raise ValueError(f"{tag}: {e}") from None
        seen.add(tag)
    require(ok == 1, "missing or repeated Rust test verdict")
    require(SCENES <= seen, "missing scenes: " + ", ".join(sorted(SCENES - seen)))
    return seen


def main():
    if len(sys.argv) != 2:
        raise SystemExit("usage: verify-product-reader-tree.py <synthetic Rust test stdout.txt>")
    try:
        log = Path(sys.argv[1]).resolve(strict=True)
        require(log.is_file() and log.stat().st_size <= 2_000_000, "expected a small test log")
        with log.open(encoding="utf-8-sig") as src:
            seen = verify_log(src)
    except (ValueError, OSError, KeyError) as e:
        raise SystemExit(f"reader evidence failed: {e}") from None
    print(f"{len(seen)} headless Reader accessibility trees verified (not focus-ring paint)")


if __name__ == "__main__":
    main()
