"""Rebuild the offline caster index from archived sets and three matching MetaTFT exports."""

import hashlib
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
LANGS = ("en", "fr", "ko")


def load(path):
    return json.loads(path.read_text(encoding="utf-8"))


def spell(unit, localized=None):
    stats = unit.get("stats") or {}
    ability = unit.get("ability") or {}
    labels = []
    for lang in LANGS:
        if localized:
            local = localized.get(lang, {})
            name = (local.get("ability") or {}).get("name")
            traits = local.get("traits")
        else:
            name = (ability.get("names") or {}).get(lang)
            traits = (unit.get("traits") or {}).get(lang)
        labels.append([name or "", "  /  ".join(traits or [])])
    values = {}
    if localized:
        for i, row in enumerate(ability.get("footer") or []):
            if not row.get("show") or not row.get("values"):
                continue
            names = []
            for lang in LANGS:
                rows = (localized.get(lang, {}).get("ability") or {}).get("footer") or []
                desc = next((r["desc"] for r in rows if r.get("row") == row.get("row")), "")
                names.append(re.split(r"[:<]", desc)[0].strip()[:38])
            if not all(names):
                continue
            amounts = dict(row["values"])
            if all(isinstance(amounts.get(j), (float, int)) for j in range(1, 4)):
                values[i] = [names, [round(amounts[j], 2) for j in range(1, 4)]]
    else:
        for key, entry in (ability.get("calculations") or {}).items():
            numbers = entry.get("values") or []
            if not entry.get("resolved") or len(numbers) < 3:
                continue
            for part, names in [
                ("MagicDamage", ["Magic damage", "Dégâts magiques", "마법 피해"]),
                ("PhysicalDamage", ["Physical damage", "Dégâts physiques", "물리 피해"]),
                ("Shield", ["Shield", "Bouclier", "보호막"]),
            ]:
                if part in key and part not in values:
                    values[part] = [names, numbers[:3]]
    return {
        "text": labels,
        "mana": [stats.get("initialMana"), stats.get("mana")],
        "range": stats.get("range"),
        "effects": list(values.values())[:3],
    }


def main(directory):
    data = {}
    for number in range(1, 19):
        archive = load(ROOT / f"src/renderer/data/tft/sets/{number}.json")
        variants = archive["variants"]
        default = variants[archive["defaultVariant"]]
        for variant in [
            variants[default["alias"]] if "alias" in default else default,
            *variants.values(),
        ]:
            for key, unit in variant.get("units", {}).items():
                data.setdefault(f"{number}/{key}", spell(unit))
    sources = {}
    translations = {}
    for lang, locale in zip(LANGS, ("en_us", "fr_fr", "ko_kr"), strict=True):
        name = f"TFTSet19_latest_{locale}.json"
        path = directory / name
        doc = load(path)
        meta = doc["_metadata"]
        if meta["set"] != "TFTSet19" or (sources and sources["en"]["coreHash"] != meta["coreHash"]):
            raise ValueError("Mismatched TFT set or patch")
        sources[lang] = {
            "url": "https://data.metatft.com/lookups/" + name,
            "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
            **{k: meta[k] for k in ("patch", "generated", "coreHash")},
        }
        translations[lang] = {unit["apiName"]: unit for unit in doc["units"]}
    for key, unit in translations["en"].items():
        data["19/" + key] = spell(
            unit, {lang: table.get(key, {}) for lang, table in translations.items()}
        )
    out = ROOT / "native/rune/assets/tft-casts.json"
    out.write_text(
        json.dumps(
            {"sources": sources, "units": data},
            ensure_ascii=False,
            sort_keys=True,
            separators=(",", ":"),
        )
        + "\n",
        encoding="utf-8",
    )


if __name__ == "__main__":
    main(Path(sys.argv[1]))
