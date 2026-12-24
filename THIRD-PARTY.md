# Third-party software in Keeperlight

Keeperlight is built with open source parts. The full licence texts are at the addresses below.

## rawler (LGPL 2.1)

`keeperlight-raw.exe` is a separate program that decodes RAW files without a usable stored preview. It is built on
[rawler 0.8](https://github.com/dnglab/dnglab/tree/main/rawler), Copyright the dnglab contributors, licensed under the
GNU Lesser General Public License 2.1 (https://www.gnu.org/licenses/old-licenses/lgpl-2.1.html).

Keeperlight starts it as its own process and exchanges only a file path and pixels with it, so you can replace the
file with your own build. Its source is the `raw-helper` folder of https://github.com/fabwaseem/keeperlight. rawler itself is used
unmodified.

## Font

Archivo, Copyright the Archivo Project Authors, SIL Open Font License 1.1 (https://openfontlicense.org).

## Face finder

`yunet.onnx` finds where faces are in a picture. It is YuNet (version 2023mar, 232,589 bytes) from the
[OpenCV Model Zoo](https://github.com/opencv/opencv_zoo/tree/main/models/face_detection_yunet), under the MIT licence:

MIT License

Copyright (c) 2020 Shiqi Yu <shiqi.yu@gmail.com>

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

`face-landmarks.onnx` measures how far eyes are open. It is the landmark part of Google's
[MediaPipe Face Landmarker](https://ai.google.dev/edge/mediapipe/solutions/vision/face_landmarker) (float16, version 1, 4,921,016 bytes),
converted to ONNX, under the [Apache License 2.0](https://www.apache.org/licenses/LICENSE-2.0). Copyright The MediaPipe Authors.

Both run on [rten](https://github.com/robertknight/rten) 0.28, MIT or Apache 2.0, inside the app and on this PC only.

## Main libraries

| Part | Licence |
|---|---|
| Tauri, wry, tao and the Tauri plugins | MIT or Apache 2.0 |
| React, zustand, TanStack Virtual, Base UI | MIT |
| Tailwind CSS | MIT |
| SQLite (through rusqlite, MIT) | Public domain |
| zune-jpeg | MIT, Apache 2.0 or zlib |
| jpeg-encoder | (MIT or Apache 2.0) and IJG. This software is based in part on the work of the Independent JPEG Group. |
| fast_image_resize, quick-xml, chrono, serde | MIT, or MIT or Apache 2.0 |
| blake3 | CC0 1.0, Apache 2.0 or Apache 2.0 with LLVM exception |
| cssparser, selectors, dtoa-short, option-ext (used unmodified by Tauri; sources on crates.io) | MPL 2.0 |
| ICU4X data and code | Unicode 3.0 |

The 32 sample pictures were made for Keeperlight: 24 by the program in `src-tauri/core/examples/fixtures.rs`, 8 with Blender by
`scripts/sample-portrait.py`. They show no real people or places.
