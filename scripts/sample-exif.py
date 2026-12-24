# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2026 Waseem Anjum

"""Adds shooting data to the rendered portraits: python scripts/sample-exif.py <rendered folder> <samples folder>
Six frames are one burst of the first camera. Two come from a second camera whose clock is an hour behind."""
import sys
from pathlib import Path
from PIL import Image
from PIL.TiffImagePlugin import IFDRational as R

src, dst = map(Path, sys.argv[1:3])
for n in range(8):
    second = n > 5
    im = Image.open(src / f"{n}.jpg")
    e = Image.Exif()
    e[0x10F], e[0x110] = ("Canon", "Canon EOS R5") if second else ("NIKON CORPORATION", "NIKON Z 8")
    e[0x112] = 1
    time = f"2026:06:20 10:52:{12 + (n - 6) * 3}" if second else f"2026:06:20 11:52:1{n // 5}"
    e[0x132] = time
    x = e.get_ifd(0x8769)
    x[0x9003], x[0x9291] = time, f"{n * 200 % 1000:03}"
    x[0x829A], x[0x829D], x[0x8827] = R(1, 250), R(28, 10), 400
    x[0x920A] = R(85 if second else 105, 1)
    x[0xA001] = 1
    x[0xA434] = "RF85mm F1.2 L USM" if second else "NIKKOR Z 70-200mm f/2.8 VR S"
    im.save(dst / f"SAMPLE_{4125 + n}.jpg", quality=88, exif=e)
