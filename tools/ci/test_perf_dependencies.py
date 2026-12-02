import json
from pathlib import Path
import subprocess
import sys
import unittest


HELPER = Path(__file__).with_name("perf-dependencies.py")
MANIFEST = """\
[workspace.dependencies]
desktop = "1"
[profile.release]
debug = true
"""
LOCK = """\
version = 4

[[package]]
name = "perf"
version = "0.1.0"
dependencies = ["engine"]

[[package]]
name = "engine"
version = "1.1.0"
dependencies = ["runtime"]

[[package]]
name = "runtime"
version = "2.0.0"

[[package]]
name = "desktop"
version = "1.0.0"
"""


def unused_pins(before, after, locks=None):
    data = {"manifests": [before, after], "locks": locks, "names": ["engine"], "crate": "perf"}
    result = subprocess.run(
        [sys.executable, str(HELPER)], input=json.dumps(data), text=True,
        capture_output=True, check=True,
    )
    return json.loads(result.stdout)


class PerfDependenciesTest(unittest.TestCase):
    def test_release_profile_preserves_cargo_value_types(self):
        # Cargo enables different levels of debug information for these values.
        self.assertIsNone(unused_pins(MANIFEST, MANIFEST.replace("debug = true", "debug = 1")))

    def test_unused_pin_can_skip_only_when_locked_engine_graph_matches(self):
        manifest = MANIFEST.replace('desktop = "1"', 'desktop = "2"')
        desktop_lock = LOCK.replace('version = "1.0.0"', 'version = "2.1.0"')
        self.assertEqual(unused_pins(MANIFEST, manifest, [LOCK, desktop_lock]), ["desktop"])
        engine_lock = desktop_lock.replace('version = "2.0.0"', 'version = "2.0.1"')
        self.assertIsNone(unused_pins(MANIFEST, manifest, [LOCK, engine_lock]))
