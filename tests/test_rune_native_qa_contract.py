"""Statically check the reviewed native QA boundary; no Cargo or app execution."""

from __future__ import annotations

import json
import re
import tomllib
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
RUNE = ROOT / "native/rune"
GUIDE = ROOT / "docs/rune-feature-guide.md"
CONTRACT = RUNE / "qa/native-qa-contract.json"


def _read(name: str) -> str:
    return (RUNE / "src" / name).read_text(encoding="utf-8").split("#[cfg(test)]\nmod tests", 1)[0]


def _modes(mode: str) -> dict[str, str]:
    mapping = re.search(r"\bconst\s+ISOLATED\b.*?=\s*\[(.*?)\];", mode, re.S)
    if mapping is None:
        raise ValueError("could not find the isolated PreviewMode declaration")
    pairs = re.findall(r'\(\s*"(--peaks-preview-[a-z-]+)"\s*,\s*Self::(\w+)\s*,?\s*\)', mapping[1])
    if len(dict(pairs)) != len(pairs):
        raise ValueError("duplicate isolated preview switch")
    return dict(pairs)


def _compact(source: str) -> str:
    return re.sub(r"\s+", "", source)


def _reachable_features(features: dict[str, list[str]], initial: list[str]) -> set[str]:
    reached: set[str] = set()
    pending = list(initial)
    while pending:
        feature = pending.pop()
        if feature in reached or feature not in features:
            continue
        reached.add(feature)
        pending.extend(features[feature])
    return reached


class NativeQASourceContractTests(unittest.TestCase):
    def setUp(self) -> None:
        self.contract = json.loads(CONTRACT.read_text(encoding="utf-8"))
        self.boot = _compact(_read("preview_boot.rs"))

    def test_isolated_routes_are_listed_and_dispatch_without_standard_setup(self) -> None:
        preview = _read("preview_mode.rs")
        observed = _modes(preview)
        self.assertTrue(observed)
        self.assertEqual(observed, self.contract["isolated_preview_modes"])
        early_dispatch = self.boot.split("Ok(PreviewMode::Standard)", 1)[0]
        for variant in observed.values():
            with self.subTest(variant=variant):
                slot = early_dispatch.split(f"Ok(PreviewMode::{variant})=>{{", 1)[1]
                self.assertIn(".run();return;", slot.split("Ok(PreviewMode::", 1)[0])
        self.assertNotIn("Session::from_args()", early_dispatch)
        self.assertNotIn("win32::run_preview", early_dispatch)
        self.assertIn('text.starts_with("--peaks-")&&text!=flag', _compact(preview))

    def test_poster_runner_is_strict_and_bound_to_its_lab(self) -> None:
        entry = self.contract["poster"]
        source = _read("preview_mode.rs")
        self.assertIn(f'.strip_prefix("{entry["switch_prefix"]}")', source)
        runner = source.split("match flag {", 1)[1].split("_ => return false", 1)[0]
        required = set(re.findall(r'"(--[a-z-]+)"\s*=>\s*required\[\d+\]\s*=\s*true', runner))
        flags = set(re.findall(r'"(--[a-z-]+)"', runner))
        self.assertEqual(required, set(entry["required_runner_flags"]))
        self.assertEqual(flags - required, set(entry["optional_runner_flags"]))
        self.assertTrue(entry["headless_only"])
        poster = self.boot.split("Ok(PreviewMode::PosterOutput(profile))", 1)[1].split(
            "Ok(PreviewMode::Standard)", 1
        )[0]
        self.assertIn('!cfg!(all(windows,any(debug_assertions,feature="qa-native")))', poster)
        self.assertIn("||!rune::tooling::is_headless()", poster)
        self.assertIn("||!crate::preview_mode::poster_headless_args(&args)", poster)
        output = _compact(_read("preview_export_store.rs"))
        self.assertIn(f'.join("{entry["lab_root_relative_to_crate"]}")', output)
        self.assertIn(
            f"validate_relative(Path::new(name),{entry['profile_max_components']})", output
        )

    def test_preferences_and_active_fixtures_use_deliberately_separate_paths(self) -> None:
        prefs = self.contract["preferences"]
        self.assertIn(
            f'.strip_prefix("{prefs["switch_prefix"]}")', _read("preview_preferences_flow.rs")
        )
        store = _compact(_read("preview_preferences_store.rs"))
        self.assertIn(f'constLAB:&str="{prefs["lab_root_relative_to_crate"]}";', store)
        self.assertIn(f"constPROFILE_DEPTH_LIMIT:usize={prefs['profile_max_components']};", store)

        qa = self.contract["active_native_qa"]
        source = _compact(_read("active_qa.rs"))
        values = "|".join(f'"{value}"' for value in qa["values"])
        self.assertIn(f'std::env::var("{qa["environment"]}").as_deref(),Ok({values})', source)
        for key, value in qa["requires_demo_environment"].items():
            self.assertIn(f'std::env::var("{key}").as_deref()!=Ok("{value}")', source)
        for env, directory in qa["isolated_environment_paths"].items():
            self.assertIn(f'("{env}","{directory}")', source)
        self.assertIn(f'.starts_with("{qa["disposable_working_directory_prefix"]}")', source)
        self.assertIn(
            'cfg(all(windows,any(debug_assertions,feature="qa-native")))]ifactive_qa::requested()',
            self.boot,
        )
        self.assertEqual(qa["may_open_native_window"], '"--native".to_owned()' in source)

    def test_cargo_defaults_do_not_enable_product_or_qa_and_smoke_stays_separate(self) -> None:
        cargo = tomllib.loads((RUNE / "Cargo.toml").read_text(encoding="utf-8"))
        features = cargo["features"]
        expectation = self.contract["cargo"]
        smoke = self.contract["packaged_smoke"]
        reader = self.contract["packaged_reader_smoke"]
        policy = self.contract["release_exclusion_policy"]
        self.assertEqual(features["default"], expectation["default_features"])
        self.assertEqual(
            set(features[expectation["native_qa_feature"]]),
            {expectation["preview_ui_feature"], expectation["native_qa_tooling_dependency"]},
        )
        archive = self.contract["packaged_demo_archive_smoke"]
        self.assertEqual(
            set(policy["qa_only_features"]),
            {feature for feature in features if feature.startswith("qa-")},
        )
        self.assertEqual(
            set(policy["qa_only_binaries"]),
            {
                binary["name"]
                for binary in cargo["bin"]
                if set(binary.get("required-features", [])) & set(policy["qa_only_features"])
            },
        )
        self.assertEqual(
            policy["qa_only_binaries"], [smoke["binary"], reader["binary"], archive["binary"], self.contract["dev_reader"]["binary"]]
        )
        prod = expectation["production_bridge_feature"]
        default = _reachable_features(features, features["default"])
        self.assertNotIn(prod, default)
        self.assertEqual(set(features[prod]), {"packaged-sidecar", "bridge-json"})
        self.assertEqual(set(features[smoke["cargo_feature"]]), {"packaged-sidecar", "bridge-json"})
        self.assertTrue(set(policy["qa_only_features"]).isdisjoint(default))
        self.assertFalse(policy["claim_fixture_switches_compiled_out"])
        bins = {binary["name"]: binary for binary in cargo["bin"]}
        self.assertEqual(bins[smoke["binary"]]["path"], "src/packaged_smoke_main.rs")
        self.assertEqual(bins[smoke["binary"]]["required-features"], [smoke["cargo_feature"]])
        self.assertEqual(bins["peaks-rune"]["path"], "src/main.rs")
        self.assertEqual(
            bins["peaks-rune"]["required-features"], [expectation["preview_ui_feature"]]
        )
        product_entry = expectation["inactive_product_entry"]
        entry_feature = product_entry["feature"]
        entry = bins[product_entry["binary"]]
        self.assertEqual(entry["path"], product_entry["source"])
        self.assertEqual(set(entry["required-features"]), {entry_feature, prod})
        self.assertEqual(features[entry_feature], [prod])
        self.assertNotIn(entry_feature, default)
        for product_feature in (entry_feature, "product-installed-host"):
            self.assertTrue(
                _reachable_features(features, [product_feature]).isdisjoint(policy["qa_only_features"])
            )
        self.assertTrue(product_entry["requires_no_default_features"])
        self.assertFalse(product_entry["startup_enabled"])
        source = _compact(_read("packaged_smoke_main.rs"))
        self.assertIn("#[cfg(windows)]", source)
        self.assertIn(f'switch=="{smoke["profile_switch"]}"', source)
        self.assertIn(f'extra[0]=="{smoke["optional_status_switch"]}"', source)
        source = _compact(_read("bridge_packaged_smoke.rs"))
        self.assertIn(f'.join("{smoke["lab_root_relative_to_crate"]}")', source)
        self.assertIn(
            f"validate_relative(Path::new(profile),{smoke['profile_max_components']})", source
        )
        self.assertIn("BackendMode::Synthetic", source)

    def test_packaged_reader_is_a_qa_target_not_a_product_launcher(self) -> None:
        reader = self.contract["packaged_reader_smoke"]
        cargo = tomllib.loads((RUNE / "Cargo.toml").read_text(encoding="utf-8"))
        features = cargo["features"]
        bins = {binary["name"]: binary for binary in cargo["bin"]}
        self.assertEqual(bins[reader["binary"]]["path"], reader["source"])
        self.assertEqual(bins[reader["binary"]]["required-features"], [reader["cargo_feature"]])
        self.assertEqual(features[reader["cargo_feature"]], ["bridge-json"])
        self.assertIn(reader["cargo_feature"], features[reader["headless_harness_feature"]])
        self.assertNotIn(
            "packaged-sidecar", _reachable_features(features, [reader["headless_harness_feature"]])
        )
        self.assertTrue(reader["supervisor_owns_process_launch"])
        source = _compact(_read(Path(reader["source"]).name))
        self.assertIn(f'"{reader["stdio_switch"]}"', source)
        self.assertIn("!input.is_terminal()", source)
        self.assertIn("!output.is_terminal()", source)
        self.assertNotIn("Command::new", source)

    def test_packaged_archive_reader_and_sandbox_profile_remain_qa_only(self) -> None:
        archive = self.contract["packaged_demo_archive_smoke"]
        cargo = tomllib.loads((RUNE / "Cargo.toml").read_text(encoding="utf-8"))
        bins = {binary["name"]: binary for binary in cargo["bin"]}
        self.assertEqual(bins[archive["binary"]]["path"], archive["source"])
        self.assertEqual(bins[archive["binary"]]["required-features"], [archive["cargo_feature"]])
        self.assertNotIn(
            "packaged-sidecar", _reachable_features(cargo["features"], [archive["cargo_feature"]])
        )
        source = _compact(_read(Path(archive["source"]).name))
        self.assertIn(f'"{archive["stdio_switch"]}"', source)
        self.assertIn("!input.is_terminal()", source)
        self.assertIn("!output.is_terminal()", source)
        self.assertNotIn("Command::new", source)
        self.assertTrue(archive["supervisor_owns_process_launch"])
        sandbox = self.contract["sandbox_vault"]
        prepare = (RUNE / "qa/candidates/Prepare-B7VaultSandbox.ps1").read_text(encoding="utf-8")
        self.assertIn(f"'{sandbox['disposable_working_directory_prefix']}'", prepare)
        self.assertIn(f"'{sandbox['configuration_file']}'", prepare)

    def test_dev_reader_is_a_separate_supervised_capability(self) -> None:
        entry = self.contract["dev_reader"]
        cargo = tomllib.loads((RUNE / "Cargo.toml").read_text(encoding="utf-8"))
        bins = {binary["name"]: binary for binary in cargo["bin"]}
        self.assertEqual(bins[entry["binary"]]["path"], entry["source"])
        self.assertEqual(bins[entry["binary"]]["required-features"], [entry["cargo_feature"]])
        closure = _reachable_features(cargo["features"], [entry["cargo_feature"]])
        self.assertTrue(closure.isdisjoint({"packaged-sidecar", "product-entry", "preview-ui"}))
        self.assertTrue(entry["supervisor_owns_process_launch"])
        source = _compact(_read(Path(entry["source"]).name))
        for field in ("stdio_switch", "headless_switch"):
            self.assertIn(f'"{entry[field]}"', source)
        for guard in ("!input.is_terminal()", "!output.is_terminal()"):
            self.assertIn(guard, source)
        self.assertNotIn("Command::new", source)
        self.assertIn('feature="qa-dev-reader"', _compact(_read("product_main.rs")))
        self.assertIn('feature="qa-dev-reader"', _compact(_read("lib.rs")))

    def test_tray_benchmark_is_explicit_not_a_startup_default(self) -> None:
        benchmark = self.contract["tray_surface_benchmark"]
        source = _compact(_read("windows_shell_win32.rs"))
        self.assertIn(f'constRELEASE_TRAY_GPU:&str="{benchmark["switch"]}";', source)
        self.assertIn("args.into_iter().any(|arg|arg.as_ref()==RELEASE_TRAY_GPU)", source)
        self.assertIn(
            f'cfg(all(windows,feature="{benchmark["cargo_feature"]}"))',
            _compact(_read("windows_shell.rs")),
        )
        self.assertFalse(benchmark["distribution_default"])

    def test_feature_guide_files_still_exist_and_point_to_contract(self) -> None:
        guide = GUIDE.read_text(encoding="utf-8")
        known = {p.name for p in (RUNE / "src").rglob("*.rs")}
        references = set(re.findall(r"\b([a-z][a-z0-9_]*\.rs)\b", guide))
        self.assertTrue(references)
        self.assertEqual(references - known, set())
        self.assertIn(f"](../{CONTRACT.relative_to(ROOT).as_posix()})", guide)
        self.assertEqual(
            set(self.contract["release_exclusion_policy"]["excluded_fixture_tree_locations"]),
            {"native/rune/qa"}
            | {
                f"native/rune/{self.contract[scope]['lab_root_relative_to_crate']}"
                for scope in ("poster", "preferences", "packaged_smoke")
            },
        )


if __name__ == "__main__":
    unittest.main()
