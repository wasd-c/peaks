"""Windowed supervisor. The spec embeds UI_HASH and HELPER_HASH at build time."""

import hashlib
import sys
import tempfile
from pathlib import Path

from peaks.adapters.persistence import Database, SecretVault
from peaks.adapters.persistence.secret_vault import WindowsDpapiPepperProvider
from peaks.adapters.playwright_context import installed_channel, open_system_headless_context
from scripts.rune_daily import (
    DailyWorkspace,
    StreamerProfileError,
    dialog,
    main,
    prepare,
    require,
    run_ui,
)


def verified_file(name: str, expected: str) -> Path:
    path = Path(sys.executable).parent / "_internal" / name
    require(path.resolve(strict=True) == path and path.is_file())
    with path.open("rb") as stream:
        require(hashlib.file_digest(stream, "sha256").hexdigest() == expected)
    return path


def smoke(executable: Path) -> int:
    # No real profiles, secrets, client discovery or Riot traffic.
    import keyring
    from keyring.backends.Windows import WinVaultKeyring

    require(isinstance(keyring.get_keyring(), WinVaultKeyring))
    with tempfile.TemporaryDirectory(prefix="rune-daily-test-") as tmp:
        folder = Path(tmp).resolve() / "profile"
        prepare(folder, None)
        import zxingcpp
        from PIL import Image

        from peaks.application.qr_decode import decode_bgra_capture
        from scripts.rune_qr import read_capture

        qr = zxingcpp.create_barcode("rune-smoke", zxingcpp.BarcodeFormat.QRCode)
        pixels = zxingcpp.write_barcode_to_image(qr, scale=4)
        size = (pixels.shape[1], pixels.shape[0])
        with Image.frombytes("L", size, memoryview(pixels).tobytes()) as image:
            for suffix in ("png", "jpg", "bmp", "webp"):
                fixture = folder / f"test.{suffix}"
                image.save(fixture)
                require(decode_bgra_capture(read_capture("file", str(fixture))) == "rune-smoke")
        require("DIB" in Image.OPEN)
        dpapi = WindowsDpapiPepperProvider(folder / ".vault-pepper.dpapi")
        vault = SecretVault(folder / "vault.json", pepper_provider=dpapi)
        with Database(folder / "peaks.sqlite3") as db:
            session = DailyWorkspace(db, vault)
            try:
                require(run_ui(session, executable, True) == 0)
                session.read("pin", {"pin": "4612"})
                session.read("pin", {"pin": "4612"})
                require(vault.is_unlocked)
                require(session.state()["settings"]["autoLockMinutes"] == 0)
                session.read("lock", {})
                require(len(dpapi.read_pepper()) == 32)
                require(run_ui(session, executable, True) == 0)
            finally:
                session.shutdown()
        with open_system_headless_context(installed_channel()) as browser:
            page = browser.browser_context.new_page()
            page.set_content("<title>Rune Daily</title>")
            require(page.title() == "Rune Daily")
    return 0


if __name__ == "__main__":
    check = sys.argv[1:] == ["--smoke"]
    try:
        recovery = sys.argv[1:] == ["--recover"]
        launch = sys.argv[1:]
        require(
            check
            or recovery
            or not launch
            or launch
            in (
                ["--updated"],
                ["--peaks-startup"],
                ["--peaks-open"],
                ["--peaks-quit"],
                ["--quit-peaks"],
            )
        )
        app = verified_file("peaks-rune-daily.exe", UI_HASH)  # noqa: F821
        verified_file("peaks-webdriver.exe", HELPER_HASH)  # noqa: F821
        code = (
            smoke(app)
            if check
            else main(
                app,
                recovery=recovery,
                login=launch == ["--peaks-startup"],
                quit_requested=launch in (["--peaks-quit"], ["--quit-peaks"]),
            )
        )
        if not check and code not in (0, 1, 73):
            raise RuntimeError
    except Exception as exc:
        if not check and isinstance(exc, StreamerProfileError):
            dialog(
                "Le mode streamer de ce profil est actif. Import annulé pour garder les comptes privés."
            )
        elif not check:
            dialog(
                "Impossible de démarrer Rune. Vérifie le dossier de l'application et le profil "
                "Windows utilisé pour le coffre. Le profil d'origine reste disponible."
            )
        else:
            import traceback

            # Only synthetic diagnostics. Never include exception text or local variables.
            trace = traceback.extract_tb(exc.__traceback__)
            (Path(sys.executable).parent / "smoke-error.log").write_text(
                type(exc).__name__
                + "\n"
                + "\n".join(f"{Path(f.filename).name} {f.lineno}" for f in trace)
            )
        code = 2
    raise SystemExit(code)
