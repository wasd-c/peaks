"""Build the separate Windows QA package. No download and no production entry point."""

import hashlib
import shutil
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
TARGET = HERE.parents[1] / "target"
ARCHIVE = (
    TARGET / "system-browser-wheel-lab/chromedriver-159.0.8154.112-win64/chromedriver-win64.zip"
)
ZIP_HASH = "5fdd353de54a18eb904c0c5df5d98184e7db6725cc95bbfd1848cb2e6bf8c269"
QA = TARGET / "webdriver-qa"
RUST = QA / "release/peaks-webdriver-check.exe"
OUTPUT = QA / "package"


def build() -> None:
    if OUTPUT.exists():
        raise FileExistsError("Keep or move the previous QA package before rebuilding")
    with ARCHIVE.open("rb") as file:
        if hashlib.file_digest(file, "sha256").hexdigest() != ZIP_HASH:
            raise ValueError("Unexpected driver archive")
    with tempfile.TemporaryDirectory(dir=QA) as scratch:
        temp = Path(scratch)
        assets = temp / "assets"
        assets.mkdir()
        with zipfile.ZipFile(ARCHIVE) as archive:
            for name in (
                "chromedriver.exe",
                "LICENSE.chromedriver",
                "THIRD_PARTY_NOTICES.chromedriver",
            ):
                (assets / name).write_bytes(archive.read("chromedriver-win64/" + name))
        binary = shutil.copyfile(RUST, assets / RUST.name)
        digest = hashlib.sha256(binary.read_bytes()).hexdigest()
        (temp / "probe_pin.py").write_text(f'SHA256 = "{digest}"\n', encoding="ascii")
        subprocess.run(
            [
                sys.executable,
                "-m",
                "PyInstaller",
                "--onedir",
                "--name",
                "PeaksWebDriverQA",
                "--log-level",
                "WARN",
                "--paths",
                str(temp),
                "--add-data",
                f"{assets};.",
                "--exclude-module",
                "peaks",
                "--exclude-module",
                "playwright",
                "--exclude-module",
                "patchright",
                str(HERE / "probe.py"),
            ],
            cwd=temp,
            check=True,
        )
        stage = temp / "dist/PeaksWebDriverQA"
        blocked = {"chrome.exe", "node.exe", "playwright", "patchright", "peaksbridge.exe"}
        if any(p.name.casefold() in blocked for p in stage.rglob("*")):
            raise ValueError("Unexpected additional runtime in QA package")
        stage.rename(OUTPUT)


if __name__ == "__main__":
    build()
