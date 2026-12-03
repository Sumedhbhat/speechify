import struct
import sys
from pathlib import Path

MACHO_64 = 0xFEEDFACF
LC_UUID = 0x1B
LC_CODE_SIGNATURE = 0x1D


def program(data):
    if len(data) < 32 or struct.unpack_from("<I", data, 0)[0] != MACHO_64:
        return data
    out = bytearray(data)
    commands = struct.unpack_from("<I", data, 16)[0]
    offset = 32
    for _ in range(commands):
        command, size = struct.unpack_from("<II", data, offset)
        if command == LC_UUID:
            out[offset + 8 : offset + 24] = bytes(16)
        elif command == LC_CODE_SIGNATURE:
            start, length = struct.unpack_from("<II", data, offset + 8)
            out[start : start + length] = bytes(length)
        offset += size
    return bytes(out)


def same(first, second):
    try:
        return program(Path(first).read_bytes()) == program(Path(second).read_bytes())
    except (OSError, struct.error):
        return False


if __name__ == "__main__":
    sys.exit(0 if same(sys.argv[1], sys.argv[2]) else 1)
