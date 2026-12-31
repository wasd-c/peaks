"""Exact Riot routing values, never inferred from tags, country or IP."""

from collections.abc import Mapping

LEAGUE_PLATFORM_ALIASES = {
    "br": "BR",
    "br1": "BR",
    "eun": "EUNE",
    "eun1": "EUNE",
    "eune": "EUNE",
    "euw": "EUW",
    "euw1": "EUW",
    "jp": "JP",
    "jp1": "JP",
    "kr": "KR",
    "la1": "LAN",
    "lan": "LAN",
    "la2": "LAS",
    "las": "LAS",
    "me": "ME",
    "me1": "ME",
    "na": "NA",
    "na1": "NA",
    "oc1": "OCE",
    "oce": "OCE",
    "pbe": "PBE",
    "pbe1": "PBE",
    "ph": "PH",
    "ph2": "PH",
    "ru": "RU",
    "sg": "SG",
    "sg2": "SG",
    "th": "TH",
    "th2": "TH",
    "tr": "TR",
    "tr1": "TR",
    "tw": "TW",
    "tw2": "TW",
    "vn": "VN",
    "vn2": "VN",
}
VALORANT_REGIONS = frozenset({"AP", "BR", "EU", "KR", "LATAM", "NA", "PBE"})


def normalize_league_region(value: object) -> str | None:
    if not isinstance(value, str) or not value or len(value) > 16:
        return None
    return LEAGUE_PLATFORM_ALIASES.get(value.casefold())


def league_region_from_userinfo(payload: Mapping[str, object]) -> str | None:
    league = payload.get("lol")
    top_level = normalize_league_region(payload.get("cpid"))
    product = normalize_league_region(league.get("cpid")) if isinstance(league, Mapping) else None
    if top_level and product and top_level != product:
        return None
    return product or top_level


def normalize_valorant_region(value: object) -> str | None:
    if not isinstance(value, str) or len(value) > 16:
        return None
    region = value.upper()
    return region if region in VALORANT_REGIONS else None


_LEAGUE_TO_VALORANT_REGION = {
    "BR": "BR",
    "EUNE": "EU",
    "EUW": "EU",
    "JP": "AP",
    "KR": "KR",
    "LAN": "LATAM",
    "LAS": "LATAM",
    "ME": "EU",
    "NA": "NA",
    "OCE": "AP",
    "PBE": "PBE",
    "PH": "AP",
    "RU": "EU",
    "SG": "AP",
    "TH": "AP",
    "TR": "EU",
    "TW": "AP",
    "VN": "AP",
}
_VALORANT_PD_SHARDS = {
    "AP": "ap",
    "BR": "na",
    "EU": "eu",
    "KR": "kr",
    "LATAM": "na",
    "NA": "na",
    "PBE": "pbe",
}


def valorant_region_from_league_region(value: object) -> str | None:
    """Translate a League platform routing value to its VALORANT affinity."""

    league = normalize_league_region(value)
    if league is not None:
        return _LEAGUE_TO_VALORANT_REGION.get(league)
    return normalize_valorant_region(value)


def valorant_pd_shard(value: object) -> str | None:
    """Return the PD shard used by VALORANT's regional service hostnames."""

    region = normalize_valorant_region(value)
    if region is None:
        region = valorant_region_from_league_region(value)
        region = normalize_valorant_region(region)
    return _VALORANT_PD_SHARDS.get(region) if region is not None else None
