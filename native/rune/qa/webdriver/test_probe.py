"""Contract tests with fake replies only."""

from pathlib import Path
from unittest.mock import patch

import probe

from scripts.check_rune_stage_qa import qa_finding


def test_only_the_expected_qa_result_is_success():
    valid = b'{"id":1,"result":{"passed":true}}'
    assert probe.accepted(0, valid + b"\n")
    for invalid in (
        valid.replace(b"1", b"2"),
        valid.replace(b"true", b"false"),
        valid.replace(b"true", b"1"),
        valid.replace(b"true", b'true,"unexpected":1'),
        valid + b"\n" + valid,
    ):
        assert not probe.accepted(0, invalid)
    assert not probe.accepted(1, valid)


def test_no_implicit_run():
    with patch.object(probe.sys, "argv", ["probe"]), patch.object(probe, "run") as run:
        assert probe.main() == 2
        run.assert_not_called()


def test_refuse_modified_binary(tmp_path: Path):
    fake = tmp_path / "fake"
    fake.write_bytes(b"fixture")
    assert not probe.verified(fake, probe.DIGEST)


def test_exclude_from_production():
    for name in ("PeaksWebDriverQA.exe", "peaks-webdriver-check.exe"):
        assert qa_finding("resources/tools/" + name)
