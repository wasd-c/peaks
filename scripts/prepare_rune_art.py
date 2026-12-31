"""Build display-sized artwork for the daily Rune binary. Source files stay intact."""

from __future__ import annotations

import io
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from PIL import Image, ImageChops, ImageStat

ROOT = Path(__file__).resolve().parents[1]
RIOT = Path("src/peaks/ui/assets/riot")
RENDERER = Path("src/renderer/assets")
RANK_LIMIT = 96  # Accounts grid, 48 logical pixels at 2x.

# Longest sides passed to ImageCache.load_scaled, including the requested scale.
# Keep the separate square icon, vertical cover and report portrait for each ID.
# Sprite sheets retain their original PNG headers and 48 px crop coordinates.
RULES = (
    (RENDERER / "profiles/tft-units", "*.png", 80),
    (RENDERER / "account-icons/valorant-cards", "*-card.webp", 400),
    (RENDERER / "account-icons/champions", "*.png", 264),
    (RIOT / "valorant/agents", "*.png", 264),
    (RIOT / "valorant/portraits", "*.png", 800),
    (RIOT / "valorant/ranks", "*.png", RANK_LIMIT),
    (RIOT / "lol/ranks", "*.png", RANK_LIMIT),
    (RIOT / "tft/ranks", "*.png", RANK_LIMIT),
    (RIOT / "artwork", "tft-default-arena.png", 768),
    (Path("native/rune/assets/recap-maps"), "val-*.png", 768),
)


def encode(original: bytes, limit: int) -> bytes:
    with Image.open(io.BytesIO(original)) as source:
        if getattr(source, "is_animated", False):
            raise ValueError("Animated artwork would lose frames")
        image = source.convert("RGBA")
    image.thumbnail((limit, limit), Image.Resampling.LANCZOS)
    candidate = io.BytesIO()
    # Alpha must survive exactly, even on a small crest. Avoid chroma subsampling
    # altogether for the smallest emblems.
    lossless = limit == RANK_LIMIT
    image.save(candidate, "WEBP", quality=86, method=5, lossless=lossless, alpha_quality=100)
    if candidate.tell() >= len(original):
        return original
    with Image.open(candidate) as decoded:
        check = decoded.convert("RGBA")
        if (
            check.size != image.size
            or ImageChops.difference(image.getchannel("A"), check.getchannel("A")).getbbox()
        ):
            raise ValueError("WebP size or alpha changed")
        # Measure visible pixels, ignoring RGB hidden under transparent edges.
        diff = ImageChops.difference(image.convert("RGBa"), check.convert("RGBa"))
        if max(ImageStat.Stat(diff).rms) > 10:
            candidate = io.BytesIO()
            image.save(candidate, "WEBP", lossless=True, method=5)
    result = candidate.getvalue()
    return result if len(result) < len(original) else original


def prepare(out: Path) -> None:
    def convert(job: tuple[Path, int]) -> tuple[int, int]:
        path, limit = job
        original = path.read_bytes()
        data = encode(original, limit)
        dest = out / (path.relative_to(ROOT).as_posix() + ".bin")
        dest.write_bytes(data)
        return len(original), len(data)

    with ThreadPoolExecutor(max_workers=8) as pool:
        for folder, pattern, limit in RULES:
            source = ROOT / folder
            print(f"cargo:rerun-if-changed={source}")
            paths = sorted(source.glob(pattern))
            if not paths:
                raise ValueError(f"No inputs for {folder}/{pattern}")
            (out / folder).mkdir(parents=True, exist_ok=True)
            sizes = list(pool.map(convert, ((path, limit) for path in paths)))
            before, after = map(sum, zip(*sizes, strict=True))
            print(f"{folder}  {len(paths)} files  {before} -> {after} bytes", flush=True)


if __name__ == "__main__":
    prepare(Path(sys.argv[1]))
