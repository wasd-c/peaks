"""Explicit local image input for the existing Riot sign-in flow."""

import base64
from io import BytesIO
from pathlib import Path

from PIL import Image, ImageGrab

from peaks.application.qr_decode import MAX_CAPTURE_DIMENSION, MAX_CAPTURE_PIXELS

MAX_BYTES = 8 * 1024 * 1024
FORMATS = ("PNG", "JPEG", "BMP", "WEBP")


def read_capture(source: str, filename: str | None) -> dict:
    if source == "clipboard" and filename is None:
        image = ImageGrab.grabclipboard()
        if not isinstance(image, Image.Image):
            raise ValueError("No clipboard image")
    elif source == "file" and isinstance(filename, str):
        path = Path(filename)
        if (not path.is_absolute() or path.drive.startswith("\\\\")
                or path.suffix.lower() not in {".png", ".jpg", ".jpeg", ".bmp", ".webp"}
                or not path.is_file() or not 0 < path.stat().st_size <= MAX_BYTES):
            raise ValueError("Invalid image file")
        with path.open("rb") as stream:
            data = stream.read(MAX_BYTES + 1)
        if len(data) > MAX_BYTES:
            raise ValueError("Image too large")
        image = Image.open(BytesIO(data), formats=FORMATS)
    else:
        raise ValueError("Invalid image source")
    with image:
        width, height = image.size
        if (not 0 < max(width, height) <= MAX_CAPTURE_DIMENSION
                or width * height > MAX_CAPTURE_PIXELS or getattr(image, "is_animated", False)):
            raise ValueError("Invalid image dimensions")
        with image.convert("RGBA") as rgba:
            return {"width": width, "height": height, "encoding": "bgra-base64",
                    "pixels": base64.b64encode(rgba.tobytes("raw", "BGRA")).decode("ascii")}
