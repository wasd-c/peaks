#!/usr/bin/env python3
"""Check a reviewed Rune entry declaration and Cargo artifact evidence, without building."""

from __future__ import annotations

import argparse
import json
import stat
import tomllib
from pathlib import Path, PurePosixPath, PureWindowsPath
from typing import Any

from scripts.measure_windows_release_storage import _check_ancestors, _local_absolute, _plain_stat

PREVIEW_BINS = {
    "peaks-rune",
    "peaks-rune-packaged-smoke",
    "peaks-rune-packaged-reader-smoke",
    "peaks-rune-packaged-demo-archive-smoke",
    "peaks-rune-dev",
    "peaks-rune-dev-reader",
}
PREVIEW_SOURCES = {
    "src/main.rs",
    "src/packaged_smoke_main.rs",
    "src/packaged_reader_smoke_main.rs",
    "src/packaged_demo_archive_smoke_main.rs",
    "src/dev_vault_main.rs",
    "src/dev_reader_main.rs",
}
DEVELOPER_FEATURES = {
    "default",
    "preview-ui",
    "product-read-ui",
    "shared-rune-ui",
    "windows-shell-preview",
    "qa-native",
    "qa-packaged-bridge",
    "qa-product-reader",
    "qa-product-reader-headless",
}
PRODUCT_ENTRY = "product-entry"
PRODUCT_BRIDGE = "product-bridge"
INSTALLED_HOST = "product-installed-host"
RUNE_PACKAGES = {"rune", "rune-notify"}
RUNE_MANIFEST = Path(__file__).resolve().parents[1] / "native/rune/Cargo.toml"
# Explicit review boundary for the Windows x64 installed-host variant. This
# does not change `startup_authority` or authorize a launcher/profile. Changes
# to the product dependency closure require a deliberate revision of this
# contract (including the transitive Rune libraries actually compiled).
HOST_LOCAL_FEATURES = {
    PRODUCT_ENTRY,
    PRODUCT_BRIDGE,
    INSTALLED_HOST,
    "product-read-ui",
    "packaged-sidecar",
    "bridge-json",
}
HOST_RUNE_REQUESTS = {"accessibility", "cpu-boot", "embedded-fonts", "json", "png"}
RUNE_REVISION = "b3dc36baabd082508dd8e613dea2a881b060dfa7"
RUNE_REPOSITORY = "https://github.com/anomalyco/rune"
RUNE_PACKAGE_PREFIX = f"git+{RUNE_REPOSITORY}?rev={RUNE_REVISION}#"
HOST_RUNE_LIBRARIES = {
    "rune": HOST_RUNE_REQUESTS | {"embedded-mono", "embedded-sans"},
    "procwatch": set(),
    "rune_a11y": {"android", "default", "linux", "macos", "windows"},
    "rune_core": {"json"},
    "rune_deflate": set(),
    "rune_edit": {"json"},
    "rune_gpu": set(),
    "rune_image": {"json", "png"},
    "rune_justify": set(),
    "rune_motion": {"default"},
    "rune_paint": set(),
    "rune_present": set(),
    "rune_render": set(),
    "rune_spell": set(),
    "rune_staging": set(),
    "rune_svg": set(),
    "rune_taffy": {"default"},
    "rune_text": {"embedded-fonts", "embedded-mono", "embedded-sans", "png", "text-full"},
    "rune_transfer": {"png"},
    "rune_unicode": set(),
    "rune_window": {"windows"},
}


def _read(path: Path, limit: int) -> str:
    path = _local_absolute(path)
    _check_ancestors(path)
    info = _plain_stat(path)
    if info.st_size > limit or not stat.S_ISREG(info.st_mode):
        raise ValueError(f"not a regular or supported-size evidence file: {path.name}")
    with path.open(encoding="utf-8-sig") as file:
        return file.read()


def _str_list(value: object, label: str) -> set[str]:
    if not isinstance(value, list) or not all(isinstance(item, str) for item in value):
        raise ValueError(f"expected a Cargo string list for {label}")
    return set(value)


def _flags(
    manifest: dict[str, Any], initial: set[str]
) -> tuple[set[str], set[str], set[tuple[str, str]]]:
    """Local feature and dependency requests, not Cargo's resolved graph."""
    graph = manifest["features"]
    reached: set[str] = set()
    enabled_dependencies: set[str] = set()
    deps: set[tuple[str, str]] = set()
    pending = list(initial)
    while pending:
        name = pending.pop()
        if name in reached:
            continue
        reached.add(name)
        for value in _str_list(graph.get(name, []), name):
            if value.startswith("dep:"):
                enabled_dependencies.add(value.removeprefix("dep:"))
            elif "/" in value:
                alias, flag = value.split("/", 1)
                deps.add((alias.rstrip("?"), flag))
            else:
                pending.append(value)
    return reached, enabled_dependencies, deps


def _rune_aliases(manifest: dict[str, Any]) -> set[str]:
    tables = [manifest, *manifest.get("target", {}).values()]
    names = set(RUNE_PACKAGES)
    for table in tables:
        for alias, item in table.get("dependencies", {}).items():
            package = item.get("package", alias) if isinstance(item, dict) else alias
            if package in RUNE_PACKAGES:
                if not isinstance(item, dict) or item.get("optional") is not True:
                    raise ValueError(
                        f"inactive product manifest has mandatory Rune dependency: {alias}"
                    )
                names.add(alias)
    return names


def _guard_features(manifest: dict[str, Any], roots: set[str]) -> tuple[set[str], set[str]]:
    reached, enabled_dependencies, deps = _flags(manifest, roots)
    if reached & DEVELOPER_FEATURES or any(name.startswith("qa-") for name in reached):
        raise ValueError("preview, default or QA feature reached from the inactive product target")
    aliases = _rune_aliases(manifest)
    if (reached | enabled_dependencies) & aliases or any(alias in aliases for alias, _ in deps):
        raise ValueError("inactive product feature closure requests a Rune UI dependency")
    return reached, enabled_dependencies


def _guard_installed_host(manifest: dict[str, Any]) -> tuple[set[str], set[str]]:
    reached, enabled_dependencies, deps = _flags(manifest, {INSTALLED_HOST})
    if reached & (DEVELOPER_FEATURES - {"product-read-ui"}) or any(
        name.startswith("qa-") for name in reached
    ):
        raise ValueError("preview, default or QA feature reached from the installed host")
    if reached != HOST_LOCAL_FEATURES or enabled_dependencies != {"serde_json", "rune"}:
        raise ValueError("installed host local feature closure differs from reviewed closure")
    if deps != {("rune", flag) for flag in HOST_RUNE_REQUESTS}:
        raise ValueError("installed host Rune requests differ from reviewed minimal features")
    rune = manifest.get("dependencies", {}).get("rune", {})
    if (
        not isinstance(rune, dict)
        or rune.get("package", "rune") != "rune"
        or rune.get("git") != RUNE_REPOSITORY
        or rune.get("rev") != RUNE_REVISION
        or rune.get("optional") is not True
        or rune.get("default-features") is not False
        or rune.get("features", [])
    ):
        raise ValueError(
            "installed host Rune dependency differs from the reviewed pinned declaration"
        )
    if _rune_aliases(manifest) != RUNE_PACKAGES:
        raise ValueError("unreviewed Rune dependency alias in installed host")
    return reached, enabled_dependencies


def _review_source(manifest: dict[str, Any], target: str, entry: str) -> None:
    declared = [item for item in manifest.get("bin", []) if item.get("name") == target]
    if len(declared) != 1:
        raise ValueError("separate product target absent; no product entrypoint attested")
    source = PurePosixPath(entry)
    if (
        target.casefold() in PREVIEW_BINS
        or source.as_posix().casefold() in PREVIEW_SOURCES
        or source.is_absolute()
        or ".." in source.parts
        or "\\" in entry
        or ":" in entry
        or not source.parts
        or source.parts[0] != "src"
        or source.suffix != ".rs"
    ):
        raise ValueError("approved product target must have a distinct, crate-local source entry")
    if declared[0].get("path") != entry:
        raise ValueError("Cargo target does not declare the reviewed source entry")
    required = _str_list(declared[0].get("required-features"), "target required-features")
    if not {PRODUCT_ENTRY, PRODUCT_BRIDGE}.issubset(required):
        raise ValueError(
            "inactive product target must explicitly require product-entry and product-bridge"
        )
    reached, _ = _guard_features(manifest, {PRODUCT_ENTRY})
    if not required.issubset(reached) or not {PRODUCT_ENTRY, PRODUCT_BRIDGE}.issubset(
        manifest["features"]
    ):
        raise ValueError("product-entry must activate all required product features")


def _records(cargo_json: str) -> list[dict[str, Any]]:
    artifacts = []
    finished = False
    for line in cargo_json.splitlines():
        line = line.strip()
        if not line.startswith("{"):
            continue
        event = json.loads(line)
        if event.get("reason") not in {"build-finished", "compiler-artifact"}:
            continue
        if finished:
            raise ValueError("ambiguous Cargo evidence: multiple or concatenated builds")
        if event["reason"] == "build-finished":
            if event.get("success") is not True:
                raise ValueError("Cargo build did not finish successfully")
            finished = True
        else:
            artifacts.append(event)
    if not finished:
        raise ValueError("missing Cargo build-finished record")
    return artifacts


def _check_build(
    manifest: dict[str, Any],
    cargo_json: str,
    target: str,
    entry: str,
    *,
    installed_host: bool = False,
) -> dict[str, Any]:
    _review_source(manifest, target, entry)
    artifacts = _records(cargo_json)
    binaries = [item for item in artifacts if item.get("target", {}).get("kind") == ["bin"]]
    if len(binaries) != 1 or binaries[0]["target"].get("name") != target:
        raise ValueError("Cargo evidence must show only the approved product binary target")
    artifact = binaries[0]
    cargo_manifest = PureWindowsPath(artifact.get("manifest_path", ""))
    cargo_source = PureWindowsPath(artifact["target"].get("src_path", ""))
    if not cargo_manifest.is_absolute() or cargo_manifest.name.casefold() != "cargo.toml":
        raise ValueError("missing Windows Cargo manifest path in artifact evidence")
    if cargo_source != cargo_manifest.parent / PureWindowsPath(entry):
        raise ValueError("compiled Cargo source entry does not match the reviewed product source")
    executable = PureWindowsPath(artifact.get("executable") or "")
    if not executable.is_absolute() or executable.name.casefold() != f"{target}.exe".casefold():
        raise ValueError("missing expected product executable in Cargo evidence")
    profile = artifact.get("profile", {})
    if (
        profile.get("test") is not False
        or profile.get("debug_assertions") is not False
        or profile.get("opt_level") not in {"1", "2", "3", "s", "z"}
    ):
        raise ValueError(
            "product evidence must show an optimized, non-test, non-debug-assertions build"
        )
    features = _str_list(artifact.get("features"), "product artifact features")
    if installed_host:
        required, activated = _guard_installed_host(manifest)
        if features & (DEVELOPER_FEATURES - {"product-read-ui"}) or any(
            name.startswith("qa-") for name in features
        ):
            raise ValueError("preview, default or QA feature in installed host compiler evidence")
    else:
        required, activated = _guard_features(manifest, {PRODUCT_ENTRY})
        _guard_features(manifest, features)
    if required != features:
        raise ValueError("compiler feature set differs from the declared product closure")
    libraries = [
        item
        for item in artifacts
        if item.get("target", {}).get("name", "").replace("_", "-") in RUNE_PACKAGES
    ]
    if installed_host:
        return _installed_report(
            artifacts, artifact, cargo_manifest, required, activated, target, entry
        )
    if libraries:
        raise ValueError("Rune UI units appeared in compiler evidence for the inactive product")
    return {
        "cargo_entry_evidence_matches": True,
        "target": target,
        "source": entry,
        "built_executable_name": executable.name,
        "expected_installed_executable": "Peaks.exe",
        "cargo_features": sorted(features),
        "declared_optional_dependencies_activated": sorted(activated),
        "rune_ui_units_in_compiler_log": 0,
        "scope": "inactive_product_entry_only",
        "product_startup_attested": False,
        "profile_evidence": "optimized, non-test, no debug assertions",
        "artifact_bytes_attested": False,
        "installer_payload_attested": False,
    }


def _installed_report(
    artifacts: list[dict[str, Any]],
    artifact: dict[str, Any],
    cargo_manifest: PureWindowsPath,
    required: set[str],
    activated: set[str],
    target: str,
    entry: str,
) -> dict[str, Any]:
    # Cargo can resolve extra feature requests via the library unit, even
    # when the binary target name is correct. Require the companion unit and
    # the complete expected Rune closure, not just the executable name.
    root_package = artifact.get("package_id")
    if not isinstance(root_package, str) or not root_package.startswith("path+file:"):
        raise ValueError("installed host Cargo record lacks a local package identity")
    local_units = [
        row
        for row in artifacts
        if row.get("package_id") == root_package and row.get("target", {}).get("kind") == ["lib"]
    ]
    if len(local_units) != 1:
        raise ValueError("installed host must include exactly one local library unit")
    local = local_units[0]
    if (
        PureWindowsPath(local.get("manifest_path", "")) != cargo_manifest
        or PureWindowsPath(local["target"].get("src_path", ""))
        != cargo_manifest.parent / "src/lib.rs"
        or _str_list(local.get("features"), "installed host library features") != required
        or local.get("profile", {}).get("test") is not False
        or local.get("profile", {}).get("debug_assertions") is not False
    ):
        raise ValueError("installed host library evidence differs from the approved product binary")
    seen: set[str] = set()
    for row in artifacts:
        row_target = row.get("target", {})
        if row_target.get("kind") != ["lib"]:
            continue
        name = row_target.get("name", "")
        package = row.get("package_id", "")
        if not isinstance(package, str):
            raise ValueError("missing compiler library package identity")
        if not isinstance(name, str):
            raise ValueError("missing compiler library name")
        if name not in HOST_RUNE_LIBRARIES and not (
            package.startswith(f"git+{RUNE_REPOSITORY}?") or name.startswith("rune_")
        ):
            continue
        if (
            name not in HOST_RUNE_LIBRARIES
            or name in seen
            or not package.startswith(RUNE_PACKAGE_PREFIX)
            or _str_list(row.get("features"), f"{name} features") != HOST_RUNE_LIBRARIES[name]
        ):
            raise ValueError(f"unreviewed Rune unit or features in installed host: {name}")
        seen.add(name)
    if seen != HOST_RUNE_LIBRARIES.keys():
        raise ValueError("installed host compiler evidence lacks reviewed Rune library units")
    executable = PureWindowsPath(artifact["executable"])
    return {
        "cargo_entry_evidence_matches": True,
        "target": target,
        "source": entry,
        "built_executable_name": executable.name,
        "expected_installed_executable": "Peaks.exe",
        "cargo_features": sorted(required),
        "declared_optional_dependencies_activated": sorted(activated),
        "rune_ui_units_in_compiler_log": len(seen),
        "resolved_rune_features": sorted(HOST_RUNE_LIBRARIES["rune"]),
        "scope": "installed_host_compile_only",
        "product_startup_attested": False,
        "profile_evidence": "optimized, non-test, no debug assertions",
        "artifact_bytes_attested": False,
        "installer_payload_attested": False,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--manifest", type=Path, default=RUNE_MANIFEST)
    parser.add_argument("--target", required=True, help="reviewed, separate product Cargo bin name")
    parser.add_argument(
        "--entry", required=True, help="reviewed product Rust source path in the crate"
    )
    parser.add_argument(
        "--installed-host",
        action="store_true",
        help="review the disabled native host dependency closure",
    )
    evidence = parser.add_mutually_exclusive_group()
    evidence.add_argument("--cargo-json", type=Path, help="trusted single build's Cargo JSON lines")
    evidence.add_argument(
        "--source-only", action="store_true", help="report declared, not resolved, closure"
    )
    args = parser.parse_args(argv)
    try:
        manifest = tomllib.loads(_read(args.manifest, 1024**2))
        _review_source(manifest, args.target, args.entry)
        source = _local_absolute(args.manifest).parent / args.entry
        _check_ancestors(source)
        if not stat.S_ISREG(_plain_stat(source).st_mode):
            raise ValueError("reviewed product Rust source is not a regular file")
        if args.source_only:
            if args.installed_host:
                features, deps = _guard_installed_host(manifest)
            else:
                features, deps = _guard_features(manifest, {PRODUCT_ENTRY})
            report = {
                "source_declaration_matches": True,
                "target": args.target,
                "source": args.entry,
                "scope": "installed_host_compile_only"
                if args.installed_host
                else "inactive_product_entry_only",
                "declared_local_features": sorted(features),
                "declared_optional_dependencies_activated": sorted(deps),
                "cargo_entry_evidence_matches": False,
                "product_startup_attested": False,
                "artifact_bytes_attested": False,
                "installer_payload_attested": False,
            }
        elif args.cargo_json is None:
            raise ValueError("source entry declared; waiting for Cargo compiler evidence")
        else:
            report = _check_build(
                manifest,
                _read(args.cargo_json, 64 * 1024**2),
                args.target,
                args.entry,
                installed_host=args.installed_host,
            )
    except (OSError, ValueError, TypeError, KeyError, AttributeError) as error:
        parser.exit(2, f"Rune entry proof blocked: {error}\n")
    print(json.dumps(report, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
