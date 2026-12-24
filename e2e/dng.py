# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2026 Waseem Anjum

"""Writes a small uncompressed Bayer DNG with no preview, to exercise keeperlight-raw. python dng.py out.dng"""
import struct, sys
W, H = 1200, 800
LEVEL = {(0, 0): 0, (1, 0): 1, (0, 1): 1, (1, 1): 2}  # RGGB
def scene(x, y):
    if (x // 200 + y // 200) % 2: return (0.60, 0.20, 0.15)
    return (0.2, 0.45, 0.25) if x < 600 else (0.2, 0.3, 0.6)
px = bytearray()
for y in range(H):
    for x in range(W):
        px += struct.pack("<H", int(500 + scene(x, y)[LEVEL[(x & 1, y & 1)]] * 14000))
S = {1: 1, 2: 1, 3: 2, 4: 4, 5: 8, 10: 8}
def rat(v): return b"".join(struct.pack("<ii", round(a * 10000), 10000) for a in v)
tags = [
    (254, 4, 1, struct.pack("<I", 0)), (256, 4, 1, struct.pack("<I", W)), (257, 4, 1, struct.pack("<I", H)),
    (258, 3, 1, struct.pack("<H", 16)), (259, 3, 1, struct.pack("<H", 1)), (262, 3, 1, struct.pack("<H", 32803)),
    (271, 2, 11, b"TestCamera\0"), (272, 2, 8, b"Bayer 1\0"), (273, 4, 1, None), (274, 3, 1, struct.pack("<H", 6)),
    (277, 3, 1, struct.pack("<H", 1)), (278, 4, 1, struct.pack("<I", H)), (279, 4, 1, struct.pack("<I", len(px))),
    (284, 3, 1, struct.pack("<H", 1)), (33421, 3, 2, struct.pack("<HH", 2, 2)), (33422, 1, 4, bytes([0, 1, 1, 2])),
    (50706, 1, 4, bytes([1, 4, 0, 0])), (50708, 2, 19, b"TestCamera Bayer 1\0"), (50714, 3, 1, struct.pack("<H", 500)),
    (50717, 4, 1, struct.pack("<I", 14500)),
    (50721, 10, 9, rat([3.2406, -1.5372, -0.4986, -0.9689, 1.8758, 0.0415, 0.0557, -0.2040, 1.0570])),
    (50728, 5, 3, rat([1, 1, 1])), (50778, 3, 1, struct.pack("<H", 21)),
]
at = 8 + 2 + 12 * len(tags) + 4
body, extra = b"", b""
for t, k, n, v in tags:
    if t == 273: body += struct.pack("<HHII", t, k, n, 0xFFFFFFFF); continue
    if len(v) <= 4: body += struct.pack("<HHI", t, k, n) + v.ljust(4, b"\0")
    else: body += struct.pack("<HHII", t, k, n, at + len(extra)); extra += v + b"\0" * (len(v) % 2)
start = at + len(extra)
body = body.replace(struct.pack("<HHII", 273, 4, 1, 0xFFFFFFFF), struct.pack("<HHII", 273, 4, 1, start))
open(sys.argv[1], "wb").write(b"II*\0" + struct.pack("<IH", 8, len(tags)) + body + b"\0\0\0\0" + extra + px)
