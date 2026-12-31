"""Build-time art conversion must preserve the layout and offline catalogue."""

import io
from pathlib import Path

import pytest
from PIL import Image, ImageChops

from scripts import prepare_rune_art as art


def test_rank_transparency_and_visible_pixels_are_lossless_after_scaling() -> None:
    image = Image.new("RGBA", (256, 128), (12, 208, 75, 255))
    image.putalpha(Image.linear_gradient("L").resize(image.size))
    source = io.BytesIO()
    image.save(source, "PNG")
    data = art.encode(source.getvalue(), art.RANK_LIMIT)
    assert len(data) < len(source.getvalue())
    image.thumbnail((art.RANK_LIMIT, art.RANK_LIMIT), Image.Resampling.LANCZOS)
    with Image.open(io.BytesIO(data)) as decoded:
        assert decoded.size == (96, 48)
        diff = ImageChops.difference(image.convert("RGBa"), decoded.convert("RGBa"))
        assert diff.getbbox(alpha_only=False) is None


def test_card_keeps_full_aspect_ratio_and_smaller_source_when_appropriate() -> None:
    source = io.BytesIO()
    Image.new("RGB", (268, 640), "navy").save(source, "PNG")
    with Image.open(io.BytesIO(art.encode(source.getvalue(), 400))) as card:
        assert card.size == (168, 400)
    small = io.BytesIO()
    Image.new("RGB", (16, 16), "navy").save(small, "WEBP", lossless=True)
    assert art.encode(small.getvalue(), 400) == small.getvalue()


def test_animation_is_never_silently_flattened() -> None:
    source = io.BytesIO()
    Image.new("RGB", (8, 8), "red").save(
        source, "PNG", save_all=True, append_images=[Image.new("RGB", (8, 8), "blue")]
    )
    with pytest.raises(ValueError, match="frames"):
        art.encode(source.getvalue(), 80)


def test_preparation_preserves_sources_and_distinct_ids(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(art, "ROOT", tmp_path)
    monkeypatch.setattr(art, "RULES", ((Path("units"), "*.png", 80),))
    folder = tmp_path / "units"
    folder.mkdir()
    Image.new("RGB", (512, 512), "red").save(folder / "a.png")
    original = (folder / "a.png").read_bytes()
    (folder / "b.png").write_bytes(original)
    out = tmp_path / "generated"
    art.prepare(out)
    assert (folder / "a.png").read_bytes() == original
    assert (out / "units/a.png.bin").read_bytes() == (out / "units/b.png.bin").read_bytes()
