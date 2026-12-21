"""Writes a Windows resource file with the program's name and version. Usage: windows-details.py OUTPUT"""
import struct, sys, tomllib

version = tomllib.load(open("Cargo.toml", "rb"))["package"]["version"]
major, minor, patch = map(int, version.split("."))


def pad(data):
    return data + b"\0" * (-len(data) % 4)


def block(key, value=b"", children=(), text=False):
    size = len(value) // 2 if text else len(value)
    body = pad(b"\0" * 6 + (key + "\0").encode("utf-16-le")) + value
    for child in children:
        body = pad(body) + child
    return struct.pack("<HHH", len(body), size, int(text)) + body[6:]


def entry(kind, name, language, data):
    return pad(struct.pack("<IIHHHHIHHII", len(data), 32, 0xFFFF, kind, 0xFFFF, name, 0, 0, language, 0, 0) + data)


details = {
    "FileDescription": "tinycode, a coding assistant for the terminal",
    "FileVersion": version,
    "InternalName": "tinycode",
    "OriginalFilename": "tinycode.exe",
    "ProductName": "tinycode",
    "ProductVersion": version,
}
strings = [block(key, (value + "\0").encode("utf-16-le"), text=True) for key, value in details.items()]
number = (major << 16 | minor, patch << 16)
fixed = struct.pack("<13I", 0xFEEF04BD, 0x10000, *number, *number, 0x3F, 0, 0x40004, 1, 0, 0, 0)
info = block("VS_VERSION_INFO", fixed, [
    block("StringFileInfo", children=[block("040904B0", children=strings)]),
    block("VarFileInfo", children=[block("Translation", struct.pack("<HH", 0x409, 1200))]),
])
with open(sys.argv[1], "wb") as file:
    file.write(entry(0, 0, 0, b"") + entry(16, 1, 0x409, info))
