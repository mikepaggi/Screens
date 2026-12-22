#!/usr/bin/env python3
"""Writes the test fonts next to this file. Needs only Python.

Every printable ASCII character is the same box, so text widths are easy to
work out. "Screens Test" is 1em wide per character, and 0.75em in italic. "Screens Test Variable" has
a weight axis from 400 to 900, and goes from 0.5em wide to 1em along it.
"""
import struct
from pathlib import Path

UPM, FIRST, LAST = 1000, 0x20, 0x7E


def pad(b, n=4):
    return b + b"\0" * (-len(b) % n)


def name_table(names):
    records, strings = b"", b""
    for i, text in sorted(names.items()):
        data = text.encode("utf-16-be")
        records += struct.pack(">6H", 3, 1, 0x409, i, len(data), len(strings))
        strings += data
    return struct.pack(">3H", 0, len(names), 6 + len(records)) + records + strings


def cmap_table():
    count = LAST - FIRST + 1
    segments = struct.pack(">2H", LAST, 0xFFFF) + b"\0\0"
    segments += struct.pack(">2H", FIRST, 0xFFFF)
    segments += struct.pack(">2h", 0, 1)
    segments += struct.pack(">2H", 4, 0)
    glyphs = struct.pack(f">{count}H", *[1] * count)
    size = 14 + len(segments) + len(glyphs)
    sub = struct.pack(">7H", 4, size, 0, 4, 4, 1, 0) + segments + glyphs
    return struct.pack(">4HI", 0, 1, 3, 1, 12) + sub


def font(family, advance, variable=False, italic=False):
    right = advance - 100
    box = struct.pack(">5h", 1, 100, 0, right, 700)
    box += struct.pack(">2H", 3, 0) + bytes([1] * 4)
    box += struct.pack(">4h", 100, 0, right - 100, 0) + struct.pack(">4h", 0, 700, 0, -700)
    box = pad(box)
    style = "Italic" if italic else "Regular"
    ps = family.replace(" ", "") + ("-Italic" if italic else "")
    names = {1: family, 2: style, 3: ps, 4: f"{family} Italic" if italic else family, 5: "Version 1.0", 6: ps}
    tables = {
        "head": struct.pack(
            ">HHIIIHHQQ4h2H3h", 1, 0, 0x10000, 0, 0x5F0F3CF5, 3, UPM, 0, 0,
            100, 0, right, 700, 2 if italic else 0, 8, 2, 0, 0),
        "hhea": struct.pack(
            ">HH3hH11hH", 1, 0, 800, -200, 0, advance, 100, 100, right,
            1, 0, 0, 0, 0, 0, 0, 0, 2),
        "maxp": struct.pack(">I14H", 0x10000, 2, 4, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0),
        "OS/2": struct.pack(
            ">Hh3H11h10x4I4s3H3h2H2I2h3H", 4, advance, 400, 5, 0,
            *[0] * 11, 1, 0, 0, 0, b"TEST", 0x01 if italic else 0x40, FIRST, LAST,
            800, -200, 0, 800, 200, 1, 0, 500, 700, 0, FIRST, 0),
        "hmtx": struct.pack(">HhHh", advance, 0, advance, 100),
        "cmap": cmap_table(),
        "loca": struct.pack(">3H", 0, 0, len(box) // 2),
        "glyf": box,
        "post": struct.pack(">IIhhI16x", 0x30000, 0, -100, 50, 0),
    }
    if variable:
        names |= {256: "Weight", 257: "Regular", 258: "Black"}
        fixed = lambda v: v << 16
        tables["fvar"] = struct.pack(">8H", 1, 0, 16, 2, 1, 20, 2, 8)
        tables["fvar"] += struct.pack(">4s3i2H", b"wght", fixed(400), fixed(400), fixed(900), 0, 256)
        tables["fvar"] += struct.pack(">HHi", 257, 0, fixed(400))
        tables["fvar"] += struct.pack(">HHi", 258, 0, fixed(900))
        # The box's right side and the advance (a phantom point) move by 0.5em.
        deltas = b"\0" + bytes([0x47]) + struct.pack(">8h", 0, 0, 500, 500, 0, 500, 0, 0)
        deltas += bytes([0x87])
        var = struct.pack(">2H", 1, 10) + struct.pack(">2Hh", len(deltas), 0xA000, 0x4000) + deltas
        var = pad(var)
        tables["gvar"] = struct.pack(">4HIHHI", 1, 0, 1, 0, 26, 2, 0, 26)
        tables["gvar"] += struct.pack(">3H", 0, 0, len(var) // 2) + var
    tables["name"] = name_table(names)

    checksum = lambda b: sum(struct.unpack(f">{len(pad(b)) // 4}I", pad(b))) & 0xFFFFFFFF
    n = len(tables)
    power = n.bit_length() - 1
    out = struct.pack(">I4H", 0x10000, n, 16 << power, power, n * 16 - (16 << power))
    offset, body, head_at = 12 + 16 * n, b"", 0
    for tag, data in sorted(tables.items()):
        if tag == "head":
            head_at = offset + len(body)
        out += struct.pack(">4s3I", tag.encode(), checksum(data), offset + len(body), len(data))
        body += pad(data)
    out += body
    adjust = (0xB1B0AFBA - checksum(out)) & 0xFFFFFFFF
    return out[: head_at + 8] + struct.pack(">I", adjust) + out[head_at + 12 :]


here = Path(__file__).parent
(here / "ScreensTest.ttf").write_bytes(font("Screens Test", 1000))
(here / "ScreensTest-Italic.ttf").write_bytes(font("Screens Test", 750, italic=True))
(here / "ScreensTestVariable.ttf").write_bytes(font("Screens Test Variable", 500, variable=True))
