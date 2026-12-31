"""Pure gate and fixture tests for the opt-in frozen bridge source trim."""
from __future__ import annotations

import hashlib
import importlib.util
import json
import sys
import tempfile
import unittest
from copy import deepcopy
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
SPEC = ROOT / "packaging/PeaksBridge.spec"
module_spec = importlib.util.spec_from_file_location("bridge_source_trim_test", ROOT / "packaging/bridge_source_trim.py")
assert module_spec is not None and module_spec.loader is not None
trim = importlib.util.module_from_spec(module_spec)
sys.modules[module_spec.name] = trim
module_spec.loader.exec_module(trim)


class SourceTrimGateTests(unittest.TestCase):
    def make(self, rows):
        # Do not call native OS/version admission; these are all pure fixtures.
        trial = object.__new__(trim.SourceTrim)
        trial.manifest = {"removed_sources": rows}
        trial._seen = set()
        return trial

    def test_checked_option_is_explicit_and_default_keeps_sources(self):
        self.assertFalse(trim.checked_option(None))
        self.assertFalse(trim.checked_option("0"))
        self.assertTrue(trim.checked_option("1"))
        for value in ("", "true", "yes", "01"):
            with self.subTest(value=value), self.assertRaises(ValueError):
                trim.checked_option(value)
        spec = SPEC.read_text(encoding="utf-8")
        self.assertIn('if source_trim is None:\n        package_datas, package_binaries, package_hidden = collect_all(package)', spec)
        self.assertIn('if source_trim is not None:\n    source_trim.verify_modules(pyz)', spec)

    def test_manifest_exact_set_and_no_hooks(self):
        proof = trim.read_manifest()
        self.assertEqual(trim.sha_file(trim.MANIFEST), trim.MANIFEST_SHA)
        with patch.object(trim, "sha_file", return_value="0" * 64), self.assertRaises(ValueError):
            trim.SourceTrim()
        self.assertEqual(len(proof["removed_sources"]), 171)
        self.assertEqual(sum(name.startswith("patchright/") for name in proof["removed_sources"]), 64)
        self.assertEqual(len({row["module"] for row in proof["removed_sources"].values()}), 171)
        self.assertFalse(set(proof["removed_sources"]) & trim.HOOKS)
        for path in ("../keyring/foo.py", "keyring/../foo.py", "keyring//foo.py", "keyring/foo.pyd", "keyring/foo-bar.py"):
            with self.subTest(path=path), self.assertRaises(ValueError):
                trim.module_name(path)

    def test_rejects_modified_manifest_and_wrong_target(self):
        doc = trim.read_manifest()
        with tempfile.TemporaryDirectory(prefix="peaks-trim-fixture-") as temp:
            path = Path(temp) / "fixture.json"
            bad = deepcopy(doc)
            row = bad["removed_sources"].pop(next(iter(bad["removed_sources"])))
            bad["removed_sources"]["patchright/_impl/__pyinstaller/hook-playwright.sync_api.py"] = row
            path.write_text(json.dumps(bad), encoding="utf-8")
            with self.assertRaises(ValueError):
                trim.read_manifest(path)
            del bad["removed_sources"]["patchright/_impl/__pyinstaller/hook-playwright.sync_api.py"]
            bad["removed_sources"]["../foreign.py"] = row
            path.write_text(json.dumps(bad), encoding="utf-8")
            with self.assertRaises(ValueError):
                trim.read_manifest(path)
        with patch.object(trim, "read_manifest", return_value=doc), patch.object(trim.sysconfig, "get_platform", return_value="win-arm64"), self.assertRaises(ValueError):
            trim.SourceTrim()
        with patch.object(trim, "read_manifest", return_value=doc), patch.object(trim.sys, "platform", "win32"), patch.object(trim.sysconfig, "get_platform", return_value="win-amd64"), patch.object(trim.sys, "version_info", (3, 13, 17)), patch.object(trim, "version", return_value="unattested"), self.assertRaises(ValueError):
            trim.SourceTrim()

    def test_collection_exact_and_compiled_module_required(self):
        with tempfile.TemporaryDirectory(prefix="peaks-trim-fixture-") as temp:
            root = Path(temp)
            synthetic = root / "sample.py"
            synthetic.write_bytes(b"non-user fixture source")
            code = b"synthetic compiled module payload"
            name = "keyring/sample.py"
            rows = {name: {"source_sha256": trim.sha_file(synthetic), "module": "keyring.sample",
                           "module_sha256": hashlib.sha256(code).hexdigest()}}
            trial = self.make(rows)
            keeps = [(str(root / "resource.json"), "keyring"), (str(root / "sample.pyi"), "keyring")]
            source = (str(synthetic), "keyring")
            binaries, hidden = [(str(root / "native.pyd"), "keyring")], ["keyring.sample"]
            def collect(package, *, include_py_files):
                self.assertEqual(package, "keyring")
                return ([*keeps, source] if include_py_files else keeps, binaries, hidden)
            self.assertEqual(trial.collect("keyring", collect), (keeps, binaries, hidden))
            good = SimpleNamespace(toc={"keyring.sample": (0, 0, 0)}, extract=lambda name, raw: code)
            trial.verify_raw_modules(good)
            for toc, payload in (({}, code), ({"keyring.sample": (2, 0, 0)}, code), (good.toc, b"changed")):
                with self.subTest(toc=toc, payload=payload), self.assertRaises(ValueError):
                    trial.verify_raw_modules(SimpleNamespace(toc=toc, extract=lambda name, raw, value=payload: value))
            synthetic.write_bytes(b"different source")
            with self.assertRaises(ValueError):
                self.make(rows).collect("keyring", collect)

    def test_rejects_unexpected_removed_data_or_added_imports(self):
        with tempfile.TemporaryDirectory(prefix="peaks-trim-fixture-") as temp:
            data = Path(temp) / "unexpected.json"
            data.write_text("{}", encoding="utf-8")
            for path, alternate in ((data, ["keyring"]), (data.with_suffix(".py"), ["keyring", "unknown"])):
                path.write_bytes(b"fixture")
                def collector(package, *, include_py_files, fixture_path=path, fixture_imports=alternate):
                    return ([(str(fixture_path), package)] if include_py_files else [], [],
                            ["keyring"] if include_py_files else fixture_imports)
                with self.subTest(path=path), self.assertRaises(ValueError):
                    self.make({}).collect("keyring", collector)

    def test_build_hooks_retained_under_exact_names(self):
        with tempfile.TemporaryDirectory(prefix="peaks-trim-fixture-") as temp:
            root = Path(temp)
            hooks = []
            for name in trim.HOOKS:
                file = root / PureName(name)
                file.parent.mkdir(parents=True, exist_ok=True)
                file.write_bytes(b"fixture")
                hooks.append((str(file), "patchright/_impl/__pyinstaller"))
            def collector(package, *, include_py_files):
                return (hooks if include_py_files else [], [], [])
            self.assertEqual(self.make({}).collect("patchright", collector)[0], hooks)


def PureName(name: str) -> Path:
    from pathlib import PurePosixPath
    return Path(*PurePosixPath(name).parts)


if __name__ == "__main__":
    unittest.main()
