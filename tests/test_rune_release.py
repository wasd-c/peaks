from unittest.mock import Mock

import pytest

from scripts import rune_release as release


def stable(version="0.1.0", **overrides):
    return {
        "tag_name": f"rune-v{version}",
        "prerelease": False,
        "draft": False,
        "assets": [
            {
                "name": f"Peaks-Rune-Setup-{version}-x64.exe",
                "state": "uploaded",
                "size": 1536,
            }
        ],
        **overrides,
    }


def public(version):
    row = stable(version, tag_name="v" + version)
    row["assets"][0]["name"] = f"Peaks-Setup-{version}-x64.exe"
    return row


def test_feed_is_scoped_to_complete_rune_windows_builds():
    assert release.release_status([stable()], "0.1.0-rc.1") == ("available", "0.1.0")
    assert release.release_status([stable()], "0.1.0") == ("current", "")
    assert release.release_status(
        [public("1.2.0"), public("1.11.0"), public("1.3.2")], "1.2.1"
    ) == ("available", "1.11.0")
    assert release.release_status([public("1.0.0")], "2.0.0") == ("current", "")
    assert release.release_status([], "2.0.0") == ("unpublished", "")


@pytest.mark.parametrize(
    "release_row",
    [
        stable(tag_name="v0.7.6"),
        stable(assets=[{"name": "Peaks-Setup-0.7.6.exe", "state": "uploaded", "size": 20}]),
        stable(assets=[]),
        stable(prerelease=True),
        stable(draft=True),
        stable("0.1.0-rc.2"),
        stable("0.1.0/../../other"),
        stable("0.01.0"),
        stable("0.1.65536"),
        stable(
            assets=[{"name": "Peaks-Rune-Setup-0.1.0-x64.exe", "state": "uploaded", "size": True}]
        ),
        stable(assets=[{"name": "Peaks-Rune-Setup-0.1.0-x64.exe", "state": "open", "size": 200}]),
        {"unexpected": True},
    ],
)
def test_feed_rejects_bad_or_other_platform_releases(release_row):
    assert release.release_status([release_row]) == ("unpublished", "")


def test_update_check_is_limited_and_read_only(monkeypatch):
    client = Mock()
    response = client.getresponse.return_value
    response.status = 302
    connection = Mock(return_value=client)
    monkeypatch.setattr(release.http.client, "HTTPSConnection", connection)
    check = release.ReleaseCheck()
    check._run()
    connection.assert_called_once_with("api.github.com", timeout=8)
    assert client.request.call_args.args == ("GET", "/repos/wasd-c/peaks/releases?per_page=30")
    assert check.snapshot()["updateStatus"] == "offline"
    client.close.assert_called_once()
    response.status = 200
    response.read.return_value = b"[" + b" " * release.MAX_FEED + b"]"
    check._run()
    response.read.assert_called_once_with(release.MAX_FEED + 1)
    assert check.snapshot()["updateStatus"] == "offline"


def test_release_timer_does_not_duplicate_requests(monkeypatch):
    clock = Mock(return_value=30)
    monkeypatch.setattr(release, "monotonic", clock)
    background = Mock()
    monkeypatch.setattr(release.threading, "Thread", background)
    check = release.ReleaseCheck()
    check.check()
    clock.return_value += 20
    check.check(manual=True)
    background.return_value.start.assert_called_once()
    assert check.snapshot()["updateStatus"] == "checking"
    monkeypatch.setattr(release, "_feed", lambda: [public("3.4.5")])
    check._run()
    assert check.snapshot() == {"updateStatus": "available", "updateVersion": "3.4.5"}
    check.check()
    background.return_value.start.assert_called_once()
    check.check(manual=True)
    assert background.return_value.start.call_count == 2
    check._run()
    clock.return_value += release.INTERVAL
    check.check()
    assert background.return_value.start.call_count == 3
