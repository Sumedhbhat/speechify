import struct
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).parent


def macho(code, uuid, signature, sign_at=None, sign_size=None):
    commands_size = 72 + 24 + 16
    start = 32 + commands_size
    header = struct.pack("<IiiIIIII", 0xFEEDFACF, 0, 0, 2, 3, commands_size, 0, 0)
    segment = struct.pack("<II16sQQQQiiII", 0x19, 72, b"__TEXT", 0, 0, start, len(code), 5, 5, 0, 0)
    sign_at = start + len(code) if sign_at is None else sign_at
    size = len(signature) if sign_size is None else sign_size
    commands = segment + struct.pack("<II", 0x1B, 24) + uuid + struct.pack("<IIII", 0x1D, 16, sign_at, size)
    return header + commands + code + signature


class SameBuild(unittest.TestCase):
    def compare(self, first, second):
        with tempfile.TemporaryDirectory() as tmp:
            a, b = Path(tmp, "a"), Path(tmp, "b")
            a.write_bytes(first)
            b.write_bytes(second)
            return subprocess.run([sys.executable, str(HERE / "same-build.py"), str(a), str(b)]).returncode == 0

    def test_identical_files_are_the_same(self):
        self.assertTrue(self.compare(b"MZ program", b"MZ program"))

    def test_other_files_must_match_exactly(self):
        self.assertFalse(self.compare(b"MZ program", b"MZ progran"))

    def test_mach_o_ignores_its_uuid_and_signature(self):
        first = macho(b"code" * 8, b"\x01" * 16, b"\x0a" * 32)
        second = macho(b"code" * 8, b"\x02" * 16, b"\x0b" * 32)
        self.assertTrue(self.compare(first, second))

    def test_mach_o_code_must_match(self):
        first = macho(b"code" * 8, b"\x01" * 16, b"\x0a" * 32)
        second = macho(b"codf" * 8, b"\x01" * 16, b"\x0a" * 32)
        self.assertFalse(self.compare(first, second))

    def test_a_signature_range_over_the_code_is_not_ignored(self):
        start = 32 + 72 + 24 + 16
        first = macho(b"code" * 8, b"\x01" * 16, b"\x0a" * 32, sign_at=start, sign_size=64)
        second = macho(b"codf" * 8, b"\x01" * 16, b"\x0a" * 32, sign_at=start, sign_size=64)
        self.assertFalse(self.compare(first, second))

    def test_a_signature_that_does_not_end_the_file_is_not_ignored(self):
        first = macho(b"code" * 8, b"\x01" * 16, b"\x0a" * 32, sign_size=16)
        second = macho(b"code" * 8, b"\x01" * 16, b"\x0b" * 32, sign_size=16)
        self.assertFalse(self.compare(first, second))

    def test_a_missing_build_is_not_the_same(self):
        self.assertFalse(subprocess.run([sys.executable, str(HERE / "same-build.py"), "/nonexistent/a", "/nonexistent/b"]).returncode == 0)


if __name__ == "__main__":
    unittest.main()
