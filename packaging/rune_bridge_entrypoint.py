"""Windows Rune worker. Only the installed Edge/Chrome channels are allowed."""

import os

from peaks.adapters.riot.browser_login import use_system_browser
from peaks.bridge import main


def _smoke_system_browser() -> int:
    from peaks.adapters.playwright_context import installed_channel, open_system_headless_context

    channel = installed_channel()
    with open_system_headless_context(channel) as lease:
        page = lease.browser_context.new_page()
        page.set_content("<title>Peaks Rune</title>")
        if page.title() != "Peaks Rune":
            return 1
    print(f"System browser OK ({channel})")
    return 0


if __name__ == "__main__":
    use_system_browser()
    if (
        os.environ.get("PEAKS_DEMO") == "1"
        and os.environ.get("PEAKS_PACKAGING_BROWSER_SMOKE") == "1"
    ):
        raise SystemExit(_smoke_system_browser())
    raise SystemExit(main())
