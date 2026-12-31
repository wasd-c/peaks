from pathlib import Path
from tempfile import TemporaryDirectory
import json
import unittest

from PIL import Image

from compare_pairs import compare


class VisualTest(unittest.TestCase):
    def setUp(self):
        self.temp = TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.old = self.root / "electron"
        self.new = self.root / "rune"
        self.out = self.root / "results"
        self.manifest = self.root / "cases.json"
        self.old.mkdir()
        self.new.mkdir()
        self.item = dict(
            id="search-result", state="success fixture A", locale="fr-FR", scale=1,
            width=14, height=8, electron="scene.png", rune="scene.png",
        )
        self.write_manifest()

    def write_manifest(self):
        self.manifest.write_text(json.dumps([self.item]), encoding="utf-8")

    def make(self, dir, pixel=(0, 0, 0, 255), size=(14, 8)):
        Image.new("RGBA", size, pixel).save(dir / "scene.png")

    def run_pair(self):
        return compare(self.manifest, self.old, self.new, self.out, 8)

    def test_exact_requires_a_pair_of_distinct_files(self):
        for dir in (self.old,self.new):
            self.make(dir)
        passed, rows = self.run_pair()
        self.assertTrue(passed)
        self.assertEqual(rows[0]["changed_pixels"], 0)
        self.assertIsNone(rows[0]["heat_map"])

    def test_subthreshold_single_pixel_is_still_not_exact(self):
        self.make(self.old)
        self.make(self.new)
        p = self.new/"scene.png"
        with Image.open(p) as original:
            frame = original.copy()
        frame.putpixel((4,3), (0,0,1,255))
        frame.save(p)
        passed, rows = self.run_pair()
        self.assertFalse(passed)
        self.assertEqual(rows[0]["changed_pixels"], 1)
        self.assertEqual(rows[0]["pixels_above_diagnostic_threshold"], 0)
        self.assertEqual(rows[0]["bbox"], [4,3,5,4])
        self.assertTrue((self.out / rows[0]["heat_map"]).is_file())

    def test_size_mismatch_not_resized(self):
        self.make(self.old)
        self.make(self.new, size=(28,16))
        passed, rows = self.run_pair()
        self.assertFalse(passed)
        self.assertEqual(rows[0]["status"], "size-mismatch")

    def test_missing_and_external_path_not_silently_skipped(self):
        self.make(self.old)
        passed, rows = self.run_pair()
        self.assertFalse(passed)
        self.assertEqual(rows[0]["missing"], ["rune"])

    def test_path_escape_rejected(self):
        self.item["rune"] = "../scene.png"
        self.write_manifest()
        with self.assertRaisesRegex(ValueError, "relative PNG"):
            self.run_pair()


if __name__ == "__main__":
    unittest.main()
