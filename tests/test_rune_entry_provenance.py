"""Use synthetic Cargo records, never run Cargo or a product binary."""

from __future__ import annotations

import io
import json
import unittest
from contextlib import redirect_stdout
from typing import Any

from scripts import check_rune_entry_provenance as check

TARGET = "reviewed-rune-product"
ENTRY = "src/reviewed_product.rs"


def _manifest() -> dict[str, Any]:
    return {
        "bin": [
            {
                "name": TARGET,
                "path": ENTRY,
                "required-features": ["product-entry", "product-bridge"],
            }
        ],
        "features": {
            "product-entry": ["product-bridge"],
            "product-bridge": ["packaged-sidecar", "bridge-json"],
            "packaged-sidecar": [],
            "bridge-json": ["dep:serde_json"],
            "qa-native": ["rune/tooling"],
            "qa-packaged-bridge": ["bridge-json"],
        },
        "dependencies": {"rune": {"git": "https://example.invalid/rune", "optional": True}},
    }


def _artifact() -> dict[str, Any]:
    return {
        "reason": "compiler-artifact",
        "manifest_path": "C:\\src\\peaks\\native\\rune\\Cargo.toml",
        "target": {
            "kind": ["bin"],
            "name": TARGET,
            "src_path": "C:\\src\\peaks\\native\\rune\\" + ENTRY.replace("/", "\\"),
        },
        "profile": {"opt_level": "3", "test": False, "debug_assertions": False},
        "features": ["product-entry", "product-bridge", "bridge-json", "packaged-sidecar"],
        "executable": f"C:\\src\\peaks\\target\\release\\{TARGET}.exe",
    }


def _trace(artifact: dict[str, Any], *, rune_features: tuple[str, ...] | None = None) -> str:
    events = [artifact, {"reason": "build-finished", "success": True}]
    if rune_features is not None:
        events.insert(
            0,
            {
                "reason": "compiler-artifact",
                "target": {"kind": ["lib"], "name": "rune"},
                "features": list(rune_features),
            },
        )
    return "\n".join(json.dumps(event) for event in events)


def _installed_manifest() -> dict[str, Any]:
    manifest = _manifest()
    manifest["features"].update(
        {
            "product-installed-host": ["product-entry", "product-read-ui"],
            "product-read-ui": [
                "dep:rune",
                "rune/accessibility",
                "rune/cpu-boot",
                "rune/embedded-fonts",
                "rune/json",
                "rune/png",
                "bridge-json",
            ],
        }
    )
    manifest["dependencies"]["rune"].update(
        {
            "git": "https://github.com/anomalyco/rune",
            "rev": "b3dc36baabd082508dd8e613dea2a881b060dfa7",
            "default-features": False,
        }
    )
    return manifest


def _installed_events() -> list[dict[str, Any]]:
    artifact = _artifact()
    artifact["features"] += ["product-read-ui", "product-installed-host"]
    artifact["package_id"] = "path+file:///C:/src/peaks/native/rune#peaks-rune@0.1.0"
    library = dict(
        artifact,
        target={
            "kind": ["lib"],
            "name": "peaks_rune",
            "src_path": "C:\\src\\peaks\\native\\rune\\src\\lib.rs",
        },
        executable=None,
    )
    units = [
        {
            "reason": "compiler-artifact",
            "target": {"kind": ["lib"], "name": name},
            "package_id": f"{check.RUNE_PACKAGE_PREFIX}{name}@0.1.0",
            "features": sorted(features),
        }
        for name, features in check.HOST_RUNE_LIBRARIES.items()
    ]
    return [*units, library, artifact, {"reason": "build-finished", "success": True}]


def _jsonl(events: list[dict[str, Any]]) -> str:
    return "\n".join(json.dumps(event) for event in events)


class RuneEntryProvenanceTests(unittest.TestCase):
    def test_absent_candidate_is_a_blocker_not_a_pass(self) -> None:
        manifest = _manifest()
        manifest["bin"] = [{"name": "peaks-rune", "path": "src/main.rs"}]
        with self.assertRaisesRegex(ValueError, "separate product target absent"):
            check._review_source(manifest, TARGET, ENTRY)

    def test_target_and_source_evidence_agree_but_no_bytes_attested(self) -> None:
        result = check._check_build(_manifest(), _trace(_artifact()), TARGET, ENTRY)
        self.assertTrue(result["cargo_entry_evidence_matches"])
        self.assertEqual(result["expected_installed_executable"], "Peaks.exe")
        self.assertEqual(result["rune_ui_units_in_compiler_log"], 0)
        self.assertFalse(result["product_startup_attested"])
        self.assertFalse(result["artifact_bytes_attested"])
        self.assertFalse(result["installer_payload_attested"])

    def test_renamed_preview_and_its_source_cannot_match(self) -> None:
        artifact = _artifact()
        artifact["target"]["name"] = "peaks-rune"
        artifact["executable"] = "C:\\fake-release\\Peaks.exe"
        with self.assertRaisesRegex(ValueError, "approved product binary target"):
            check._check_build(_manifest(), _trace(artifact), TARGET, ENTRY)
        artifact["target"]["name"] = TARGET
        artifact["target"]["src_path"] = "C:\\src\\peaks\\native\\rune\\src\\main.rs"
        with self.assertRaisesRegex(ValueError, "source entry does not match"):
            check._check_build(_manifest(), _trace(artifact), TARGET, ENTRY)
        manifest = _manifest()
        manifest["bin"][0]["path"] = "src/MAIN.rs"
        with self.assertRaisesRegex(ValueError, "distinct, crate-local"):
            check._review_source(manifest, TARGET, "src/MAIN.rs")

    def test_packaged_archive_smoke_not_valid_product_entry_name_or_source(self) -> None:
        for name, source in (
            ("peaks-rune-packaged-demo-archive-smoke", ENTRY),
            (TARGET, "src/packaged_demo_archive_smoke_main.rs"),
        ):
            with self.subTest(name=name, source=source):
                manifest = _manifest()
                manifest["bin"][0].update(name=name, path=source)
                with self.assertRaisesRegex(ValueError, "distinct, crate-local"):
                    check._review_source(manifest, name, source)

    def test_qa_hidden_in_local_feature_closure_is_rejected(self) -> None:
        artifact = _artifact()
        artifact["features"].append("wrapper")
        manifest = _manifest()
        manifest["features"]["wrapper"] = ["sub-wrapper"]
        manifest["features"]["sub-wrapper"] = ["qa-packaged-bridge"]
        with self.assertRaisesRegex(ValueError, "QA feature reached"):
            check._check_build(manifest, _trace(artifact), TARGET, ENTRY)

    def test_weak_tooling_requests_on_a_renamed_dependency_are_rejected(self) -> None:
        manifest = _manifest()
        manifest["dependencies"]["native-ui"] = {"package": "rune", "optional": True}
        manifest["features"]["product-bridge"].append("native-ui?/tooling")
        with self.assertRaisesRegex(ValueError, "requests a Rune UI dependency"):
            check._review_source(manifest, TARGET, ENTRY)

    def test_even_rune_without_tooling_is_out_of_the_inactive_scope(self) -> None:
        for features in ((), ("tooling",)):
            with (
                self.subTest(features=features),
                self.assertRaisesRegex(ValueError, "Rune UI units appeared"),
            ):
                check._check_build(
                    _manifest(), _trace(_artifact(), rune_features=features), TARGET, ENTRY
                )

    def test_optional_crate_activated_through_dep_ref_cannot_hide(self) -> None:
        manifest = _manifest()
        manifest["features"]["product-bridge"].append("dep:rune")
        with self.assertRaisesRegex(ValueError, "requests a Rune UI dependency"):
            check._review_source(manifest, TARGET, ENTRY)

    def test_product_read_ui_or_defaults_in_compiler_output_are_rejected(self) -> None:
        for feature in (
            "default",
            "product-read-ui",
            "qa-product-reader",
            "qa-product-reader-headless",
            "qa-demo-archive-reader",
            "qa-product-boot-tests",
            "qa-newly-added-fixture",
        ):
            artifact = _artifact()
            artifact["features"].append(feature)
            with (
                self.subTest(feature=feature),
                self.assertRaisesRegex(ValueError, "preview, default or QA"),
            ):
                check._check_build(_manifest(), _trace(artifact), TARGET, ENTRY)

    def test_current_source_declaration_passes_without_attesting_compiler_or_startup(self) -> None:
        output = io.StringIO()
        with redirect_stdout(output):
            code = check.main(
                [
                    "--source-only",
                    "--target",
                    "peaks-rune-product",
                    "--entry",
                    "src/product_main.rs",
                ]
            )
        self.assertEqual(code, 0)
        result = json.loads(output.getvalue())
        self.assertTrue(result["source_declaration_matches"])
        self.assertEqual(
            result["declared_local_features"],
            ["bridge-json", "packaged-sidecar", "product-bridge", "product-entry"],
        )
        self.assertEqual(result["declared_optional_dependencies_activated"], ["serde_json"])
        self.assertFalse(result["cargo_entry_evidence_matches"])
        self.assertFalse(result["product_startup_attested"])

    def test_debug_shape_and_partial_or_mixed_runs_do_not_pass(self) -> None:
        artifact = _artifact()
        artifact["profile"]["debug_assertions"] = True
        with self.assertRaisesRegex(ValueError, "non-debug-assertions build"):
            check._check_build(_manifest(), _trace(artifact), TARGET, ENTRY)
        valid = _trace(_artifact())
        with self.assertRaisesRegex(ValueError, "missing Cargo build-finished"):
            check._check_build(_manifest(), valid.rsplit("\n", 1)[0], TARGET, ENTRY)
        with self.assertRaisesRegex(ValueError, "multiple or concatenated builds"):
            check._check_build(_manifest(), valid + "\n" + valid, TARGET, ENTRY)

    def test_installed_host_is_separate_from_inactive_provenance(self) -> None:
        trace = _jsonl(_installed_events())
        result = check._check_build(
            _installed_manifest(), trace, TARGET, ENTRY, installed_host=True
        )
        self.assertEqual(result["scope"], "installed_host_compile_only")
        self.assertEqual(
            result["resolved_rune_features"],
            [
                "accessibility",
                "cpu-boot",
                "embedded-fonts",
                "embedded-mono",
                "embedded-sans",
                "json",
                "png",
            ],
        )
        self.assertEqual(result["rune_ui_units_in_compiler_log"], 21)
        self.assertFalse(result["product_startup_attested"])
        self.assertFalse(result["artifact_bytes_attested"])
        self.assertFalse(result["installer_payload_attested"])
        with self.assertRaisesRegex(ValueError, "preview, default or QA"):
            check._check_build(_installed_manifest(), trace, TARGET, ENTRY)

    def test_installed_host_rejects_source_preview_qa_and_rune_default_or_tooling(self) -> None:
        for added in (
            "preview-ui",
            "qa-future-helper",
            "default",
            "rune/default",
            "rune/tooling",
            "rune?/tooling",
        ):
            with self.subTest(added=added), self.assertRaisesRegex(ValueError, "installed host"):
                manifest = _installed_manifest()
                manifest["features"]["product-installed-host"].append(added)
                check._check_build(
                    manifest, _jsonl(_installed_events()), TARGET, ENTRY, installed_host=True
                )
        for modified in (
            {"default-features": True},
            {"git": "https://example.invalid/rune"},
            {"features": ["tooling"]},
        ):
            with (
                self.subTest(modified=modified),
                self.assertRaisesRegex(ValueError, "pinned declaration"),
            ):
                manifest = _installed_manifest()
                manifest["dependencies"]["rune"].update(modified)
                check._check_build(
                    manifest, _jsonl(_installed_events()), TARGET, ENTRY, installed_host=True
                )

    def test_installed_host_rejects_resolved_features_and_extra_units(self) -> None:
        for unit, bad_feature in (
            ("rune", "tooling"),
            ("rune", "default"),
            ("rune_render", "frame-profile"),
            ("rune_edit", "unexpected"),
        ):
            events = _installed_events()
            next(row for row in events if row.get("target", {}).get("name") == unit)[
                "features"
            ].append(bad_feature)
            with (
                self.subTest(unit=unit, feature=bad_feature),
                self.assertRaisesRegex(ValueError, "unreviewed Rune unit or features"),
            ):
                check._check_build(
                    _installed_manifest(), _jsonl(events), TARGET, ENTRY, installed_host=True
                )
        events = _installed_events()
        extra = dict(events[0], target={"kind": ["lib"], "name": "rune_notify"})
        events.insert(0, extra)
        with self.assertRaisesRegex(ValueError, "unreviewed Rune unit"):
            check._check_build(
                _installed_manifest(), _jsonl(events), TARGET, ENTRY, installed_host=True
            )

    def test_installed_host_rejects_missing_duplicate_wrong_revision_or_mismatched_library(
        self,
    ) -> None:
        events = _installed_events()
        with self.assertRaisesRegex(ValueError, "lacks reviewed Rune library units"):
            check._check_build(
                _installed_manifest(), _jsonl(events[1:]), TARGET, ENTRY, installed_host=True
            )
        with self.assertRaisesRegex(ValueError, "unreviewed Rune unit"):
            check._check_build(
                _installed_manifest(),
                _jsonl([events[0], *events]),
                TARGET,
                ENTRY,
                installed_host=True,
            )
        events[0]["package_id"] = events[0]["package_id"].replace(check.RUNE_REVISION, "0" * 40)
        with self.assertRaisesRegex(ValueError, "unreviewed Rune unit"):
            check._check_build(
                _installed_manifest(), _jsonl(events), TARGET, ENTRY, installed_host=True
            )
        events = _installed_events()
        events[-3]["features"] = [*events[-3]["features"], "qa-future-helper"]
        with self.assertRaisesRegex(ValueError, "library evidence differs"):
            check._check_build(
                _installed_manifest(), _jsonl(events), TARGET, ENTRY, installed_host=True
            )

    def test_current_source_installed_host_contract(self) -> None:
        output = io.StringIO()
        with redirect_stdout(output):
            code = check.main(
                [
                    "--source-only",
                    "--installed-host",
                    "--target",
                    "peaks-rune-product",
                    "--entry",
                    "src/product_main.rs",
                ]
            )
        self.assertEqual(code, 0)
        result = json.loads(output.getvalue())
        self.assertEqual(result["scope"], "installed_host_compile_only")
        self.assertEqual(
            result["declared_local_features"],
            [
                "bridge-json",
                "packaged-sidecar",
                "product-bridge",
                "product-entry",
                "product-installed-host",
                "product-read-ui",
            ],
        )
        self.assertEqual(result["declared_optional_dependencies_activated"], ["rune", "serde_json"])
        self.assertFalse(result["cargo_entry_evidence_matches"])
        self.assertFalse(result["product_startup_attested"])


if __name__ == "__main__":
    unittest.main()
