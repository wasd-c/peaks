
"""Keep readiness coverage synchronized with the Rust IPC allowlists."""
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ALLOWLIST = ROOT/"native/rune/src/bridge_commands.rs"
READINESS = ROOT/"docs/rune-function-readiness.md"


class ReadinessCoverage(unittest.TestCase):
    def test_every_allowed_action_is_discussed_explicitly(self):
        source = ALLOWLIST.read_text(encoding="utf-8")
        notes = READINESS.read_text(encoding="utf-8")
        families = notes.split("## Couverture des commandes par famille", 1)[1].split("## ", 1)[0]
        for group in ("BridgeCommand", "NativeAction"):
            with self.subTest(group=group):
                declaration = source.split(f"define_commands!({group} {{", 1)[1].split("});", 1)[0]
                names = re.findall(r'=> "([a-z0-9_]+)",', declaration)
                self.assertTrue(names, f"Could not read the {group} allowlist")
                missing = [name for name in names if not re.search(rf"\b{re.escape(name)}\b", families)]
                self.assertEqual(missing, [], "Update the readiness families for new commands")


if __name__ == "__main__":
    unittest.main()
