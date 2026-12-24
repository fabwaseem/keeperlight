<p align="center"><img src="assets/logo.png" width="112" alt="Keeperlight logo"></p>
<h1 align="center">Keeperlight</h1>
<p align="center">Fast photo culling for photographers. Free, offline and open source.</p>
<p align="center">
  <a href="https://github.com/fabwaseem/keeperlight/actions/workflows/ci.yml"><img src="https://github.com/fabwaseem/keeperlight/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/fabwaseem/keeperlight/releases"><img src="https://img.shields.io/github/v/release/fabwaseem/keeperlight" alt="Release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/licence-AGPL--3.0--only-blue" alt="Licence: AGPL-3.0-only"></a>
</p>

![The shortlist: a day cut into strips of film, each with a proposed frame](docs/screenshots/shortlist.webp)

After a wedding there are thousands of frames, and somebody blinks in most of them. Keeperlight proposes a balanced shortlist of the whole day,
says why it chose each frame, and leaves every decision to you.

## What it does

- **Shortlist of the day.** Splits the day into moments, proposes the best frame of each scene, and shows pauses and missing file numbers.
- **Everybody's face, side by side.** One row per person across a burst, with hints for closed eyes and soft focus.
- **Matches the clocks of two cameras** from one moment that both caught.
- **Opens RAW files without an import**, and culls with one key per decision.
- **Copies cards** to one or two places and checks every copy.
- **Works with your editor.** Marks and captions go into standard XMP files. RAW files are never changed.

| Faces of a burst | Single frame |
|---|---|
| ![Five people in six frames, closed eyes marked](docs/screenshots/faces.webp) | ![One large frame with film strip and camera data](docs/screenshots/single.webp) |

![Matching the clocks of two cameras](docs/screenshots/match-clocks.webp)

The people in these pictures are rendered figures. The title bar was cropped off.

## Download

| System | Status |
|---|---|
| Windows 10 and 11, 64-bit | [Installer](https://github.com/fabwaseem/keeperlight/releases). Not signed, so Windows shows a warning |
| Linux, macOS | Not supported yet; contributions are welcome |

Start with the sample shoot on the first screen, then press `D`. The [guide](docs/GUIDE.md) covers installing, keys, RAW formats and questions.

This is a first release. It was tested with 36 real camera files from 13 makers, but not yet by a photographer on a real wedding, and reading its
XMP files in Lightroom, Capture One and Bridge was not tried.

## Privacy

No account, no telemetry, no network calls. Faces are found on your PC, and nobody is identified.

## Build from source

You need Rust, Node 24, pnpm and the [Tauri prerequisites](https://tauri.app/start/prerequisites/) for Windows.

```powershell
pnpm install
pnpm raw-helper     # builds the RAW decoder once
pnpm tauri dev
pnpm test
cargo test --workspace
pnpm tauri build    # installer in target/release/bundle/nsis
```

## Contributing

Problems and ideas are welcome in the [issues](https://github.com/fabwaseem/keeperlight/issues). See [CONTRIBUTING.md](CONTRIBUTING.md).

## Licence

Copyright (C) 2026 [Waseem Anjum](https://fabwaseem.com/). [AGPL-3.0-only](LICENSE). Parts made by others keep their own licences:
[THIRD-PARTY.md](THIRD-PARTY.md).
