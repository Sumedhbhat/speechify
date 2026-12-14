import struct
import subprocess
import sys
from pathlib import Path

MACHO_64 = 0xFEEDFACF
LC_UUID = 0x1B
LC_CODE_SIGNATURE = 0x1D
LC_SEGMENT_64 = 0x19


def program(data):
    if len(data) < 32 or struct.unpack_from("<I", data, 0)[0] != MACHO_64:
        return data
    out = bytearray(data)
    commands, commands_size = struct.unpack_from("<II", data, 16)
    content_end = 32 + commands_size
    signature = None
    offset = 32
    for _ in range(commands):
        command, size = struct.unpack_from("<II", data, offset)
        if command == LC_UUID:
            out[offset + 8 : offset + 24] = bytes(16)
        elif command == LC_CODE_SIGNATURE:
            signature = struct.unpack_from("<II", data, offset + 8)
        elif command == LC_SEGMENT_64 and data[offset + 8 : offset + 24].rstrip(b"\0") != b"__LINKEDIT":
            file_offset, file_size = struct.unpack_from("<QQ", data, offset + 40)
            content_end = max(content_end, file_offset + file_size)
        offset += size
    if signature:
        start, length = signature
        if start < content_end or start + length != len(data):
            return data
        out[start : start + length] = bytes(length)
    return bytes(out)


def signed(path):
    result = subprocess.run(["codesign", "--verify", "--strict", str(path)], capture_output=True)
    return result.returncode == 0


def libraries(binary):
    return {p.name: p for p in Path(binary).parent.iterdir() if p.name.endswith(".dll") or ".so" in p.suffixes}


def same(first, second):
    try:
        data = [Path(path).read_bytes() for path in (first, second)]
        if program(data[0]) != program(data[1]):
            return False
        left, right = libraries(first), libraries(second)
        if left.keys() != right.keys() or any(path.read_bytes() != right[name].read_bytes() for name, path in left.items()):
            return False
    except (OSError, struct.error):
        return False
    if data[0] != data[1] and sys.platform == "darwin":
        return signed(first) and signed(second)
    return True


if __name__ == "__main__":
    sys.exit(0 if same(sys.argv[1], sys.argv[2]) else 1)
