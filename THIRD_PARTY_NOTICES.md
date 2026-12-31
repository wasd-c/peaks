# Third-party notices

Peaks is an independent project and is not endorsed by Riot Games. Riot Games,
League of Legends, Teamfight Tactics, VALORANT, and their associated marks and
artwork are trademarks or registered trademarks of Riot Games, Inc.

## Teamfight Tactics champion data

Peaks uses archived set catalogs and a December 15, 2026 PBE snapshot of
MetaTFT's Set 19 [English](https://data.metatft.com/lookups/TFTSet19_latest_en_us.json),
[French](https://data.metatft.com/lookups/TFTSet19_latest_fr_fr.json) and
[Korean](https://data.metatft.com/lookups/TFTSet19_latest_ko_kr.json) lookups.
The source dates and file hashes are recorded in `native/rune/assets/tft-casts.json`.
Ability values can change between patches.

## VALORANT graphics comparisons in Peaks Rune

The Optimization view embeds the following original gameplay captures in
`native/rune/assets/optimization/`. Game artwork belongs to Riot Games.

- Wolfgang Andermahr, [ComputerBase](https://www.computerbase.de/artikel/gaming/valorant-benchmark-test.72352/), Haven at [low](https://pics.computerbase.de/9/3/3/1/1/5-1080.b0d90b09.jpg) and [high](https://pics.computerbase.de/9/3/3/1/1/4-1080.1899c3af.jpg) settings.
- Gary, [Gaming PC Builder](https://www.gamingpcbuilder.com/best-graphics-setting-for-valorant/), The Range at [low](https://www.gamingpcbuilder.com/wp-content/uploads/preset-2-low.webp), [medium](https://www.gamingpcbuilder.com/wp-content/uploads/preset-2-medium-off.webp), [medium with effects](https://www.gamingpcbuilder.com/wp-content/uploads/preset-2-medium-on.webp) and [high](https://www.gamingpcbuilder.com/wp-content/uploads/preset-2-high.webp) settings.

## Adapted and reference source

The headed browser sign-in, account/factor inspection, and fixed Riot Mobile
enable/verify requests are narrow adaptations of [Riot Games Mobile 2FA
Bypass](https://github.com/Askin242/RiotGames-Mobile-2FA-Bypass). Peaks adds an
explicit read-only preparation and confirmation boundary, exact selected-account
binding, refusal to rotate an existing factor, encrypted seed persistence
before verification, and redacted diagnostics. Peaks does not adapt that
project's push-approval/device registration, plaintext credential storage,
TLS-unpinning, unauthenticated LAN server, or unsigned self-updater features.

The verified Windows Riot lockfile discovery and local VALORANT identity path
were informed by
[VALORANT-rank-yoinker](https://github.com/zayKenyon/VALORANT-rank-yoinker).
Peaks additionally binds the lockfile PID to the expected live Riot executable,
keeps lockfile credentials inside the Python service, and does not reveal
identities hidden by streamer/incognito protections.

The complete notices required by those projects' licenses follow.

The onboarding visual effects adapt the SpecularButton, CRTWarp, and ASCIIText
components from [React Bits](https://github.com/DavidHDev/react-bits).

### React Bits — MIT + Commons Clause License Condition v1.0

Copyright (c) 2026 David Haz

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, and distribute the Software **as part of
an application, website, or product**, subject to the following conditions:
The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

#### Commons Clause Restriction

You may use this Software, including for any commercial purpose, **so long as
you do not sell, sublicense, or redistribute the components themselves-whether
alone, in a bundle, or as a ported version.**

#### No Warranty

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

### Riot Games Mobile 2FA Bypass — MIT License

Copyright (c) 2026 Sysy's

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

### VALORANT-rank-yoinker — ISC License

Copyright (c) 2021–2023 Zay Kenyon and Contributors

Permission to use, copy, modify, and/or distribute this software for any
purpose with or without fee is hereby granted, provided that the above
copyright notice and this permission notice appear in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR ANY
SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES WHATSOEVER
RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN ACTION OF CONTRACT,
NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF OR IN CONNECTION WITH THE
USE OR PERFORMANCE OF THIS SOFTWARE.

## Runtime and artwork

Windows Rune builds control an installed Chrome or Edge through the bundled
`peaks-webdriver.exe` Rust helper and do not include Playwright Python, a Node
driver, Chromium or FFmpeg. The user supplies Chrome or Edge.

The following browser notices apply to legacy Electron builds.

[Patchright Python](https://github.com/Kaliiiiiiiiii-Vinyzu/patchright-python)
is distributed under the Apache License 2.0 and is based on Microsoft
Playwright. Electron pins Patchright and packages its Python modules and driver;
the frozen onedir artifact also retains Patchright's complete license in its
package metadata. Electron builds stage the exact Chrome for Testing revision
declared by the pinned Patchright package. Its upstream attribution and license
notices are retained in the browser distribution's `ABOUT` file. Patchright's
staged FFmpeg helper is distributed under LGPL 2.1; its complete
`COPYING.LGPLv2.1` is retained beside the executable.

Artwork in `src/peaks/ui/assets/riot/` is downloaded from Riot's developer
asset bundle or the community-run valorant-api.com media service. The manifest
beside those files records each source URL. Do not imply Riot endorsement when
redistributing the app.

QR decoding uses zxing-cpp under the Apache License 2.0.

### Lucide React 1.47.0 - ISC License and Feather MIT License

Native interface vector glyphs, including current-match standby radar, reproduce
the original installed Lucide React 1.47.0 icon geometry. Complete upstream
license notice follows.

ISC License

Copyright (c) 2026 Lucide Icons and Contributors

Permission to use, copy, modify, and/or distribute this software for any
purpose with or without fee is hereby granted, provided that the above
copyright notice and this permission notice appear in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.

---

The following Lucide icons are derived from the Feather project:

airplay, alert-circle, alert-octagon, alert-triangle, aperture, arrow-down-circle, arrow-down-left, arrow-down-right, arrow-down, arrow-left-circle, arrow-left, arrow-right-circle, arrow-right, arrow-up-circle, arrow-up-left, arrow-up-right, arrow-up, at-sign, calendar, cast, check, chevron-down, chevron-left, chevron-right, chevron-up, chevrons-down, chevrons-left, chevrons-right, chevrons-up, circle, clipboard, clock, code, columns, command, compass, corner-down-left, corner-down-right, corner-left-down, corner-left-up, corner-right-down, corner-right-up, corner-up-left, corner-up-right, crosshair, database, divide-circle, divide-square, dollar-sign, download, external-link, feather, frown, hash, headphones, help-circle, info, italic, key, layout, life-buoy, link-2, link, loader, lock, log-in, log-out, maximize, meh, minimize, minimize-2, minus-circle, minus-square, minus, monitor, moon, more-horizontal, more-vertical, move, music, navigation-2, navigation, octagon, pause-circle, percent, plus-circle, plus-square, plus, power, radio, rss, search, server, share, shopping-bag, sidebar, smartphone, smile, square, table-2, tablet, target, terminal, trash-2, trash, triangle, tv, type, upload, x-circle, x-octagon, x-square, x, zoom-in, zoom-out

The MIT License (MIT) (for the icons listed above)

Copyright (c) 2013-present Cole Bemis

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
