# Keeperlight guide

## Install

1. Download `Keeperlight_0.1.0_x64-setup.exe` from the [releases](https://github.com/fabwaseem/keeperlight/releases).
2. The file is not signed, so Windows may show "Windows protected your PC". To check the download first, run
   `Get-FileHash Keeperlight_0.1.0_x64-setup.exe` and compare it with `SHA256SUMS.txt` on the release page.
3. If they match, choose "More info", then "Run anyway". The installer needs no administrator rights. It downloads Microsoft's WebView2 if the
   PC lacks it.

## Cull a wedding

1. Open the folder or card (`Ctrl+O`), or copy the card first with a checksum for every file (`Ctrl+I`).
2. Two cameras? Folder menu, *Match camera clocks*: choose the same moment in both.
3. Press `D` for the shortlist. Each strip is one moment with a proposed frame and the reason for it. In a new folder, moments fill in one
   after the other.
4. `P` keeps a frame, `X` rejects it and shows the next best. `V` shows every face of a burst side by side.
5. `Ctrl+Enter` picks what is left on the shortlist. Nothing is rejected, and one Undo takes it back.
6. `M` shows moments without a pick. Then export (`Ctrl+E`), or let your editor read the XMP files.

| Key | Does |
|---|---|
| `P` `X` `U` | Pick, reject, clear |
| `1` to `5`, `6` to `9` | Stars, colour labels |
| `Space` | 100% and back |
| `E` `C` `G` `V` `D` | Single, compare, sheet, faces, shortlist |
| `N` | Next face at 100% |
| `F1` | All shortcuts |

## RAW formats

**Verified with 36 real camera files from 13 makers.** Each was opened in the real app and checked for picture, orientation, colour,
shooting data and 100% view. Marking them changed no RAW file (MD5 before and after).

| Format | Cameras |
|---|---|
| Canon CR3 | EOS R3, R5, R6, M50 |
| Canon CR2 | EOS 5D Mark IV, 7D, 80D |
| Nikon NEF | Z 9, Z 6 II, Z fc, D850, D750, D500, Df (portrait) |
| Sony ARW | A1, A9 II, A7 III, A7 IV, A6400 |
| Fujifilm RAF | X-T4, X-T30 II, X100VI (portrait), GFX50S II |
| Panasonic RW2 | S5 |
| Olympus and OM System ORF | E-M1 Mark III, OM-1 Mark II, XZ-10 (portrait) |
| Pentax PEF, DNG | K-3 Mark III, K-1 |
| Samsung SRW | NX1, NX200 (portrait) |
| Other DNG | Leica X2, Pixel 4a, iPhone 12 Pro (portrait), Galaxy S9 (portrait), Adobe DNG Converter |

NRW is read by the same code as NEF but was not tested with a real file. Other models of these makers usually share the layout; that is
likely, not checked. Sources, hashes and licence are in [docs/CAMERA-FILES.md](docs/CAMERA-FILES.md) (36 files, about 1 GB, CC0).

What to expect:

- **100% view.** It uses the camera's own preview when that is at least half the sensor's width. The A7 III, A9 II, A6400, S5,
  GFX50S II, X2 and Pixel 4a files store less, the Galaxy S9 file nothing, so the separate program `keeperlight-raw` develops the RAW with rawler. That takes 0.4 to 2.5
  seconds the first time, and its tones are matched to the camera's preview.
- **Eyes.** "Eyes closed?" is a hint. People looking down can get it too, and some closed eyes are missed. Faces under 48 pixels in the
  checked picture get no answer. It was tried on 49 public photos and the rendered sample portraits, not on a real wedding.
- **Fujifilm, Olympus and OM** store previews of 3200 to 4416 pixels, and 100% shows those pixels. The side panel says so.
- **Lens names.** Nikon DSLRs store only the range, so "24-70mm f/2.8" appears. Pentax lenses, and fixed lenses that record nothing, read
  "Not recorded".

## XMP and other apps

- The sidecar is `NAME.xmp` next to the photo. Unknown fields are kept as they are.
- Stars are `xmp:Rating`. A reject is `xmp:Rating="-1"` with `xmpDM:pick="-1"`, a pick is `xmpDM:pick="1"`.
- Labels use Lightroom's names or Bridge's names. Choose in Settings.
- Lightroom reads sidecars for RAW files only, not for JPEGs. Not every app reads `xmpDM:pick`, so stars and labels are the safest
  way to carry a selection across.
- Compatibility was checked by the structure of the files, not inside those apps.

## Privacy

Keeperlight has no account, no telemetry and makes no network calls. Faces are found on your PC by two small models inside the app. It keeps
where a face is, how sharp it is and how far its eyes are open, never who it is. Clearing the thumbnails in Settings deletes that too.

Marks and settings are in `%APPDATA%\app.keeperlight.desktop`, thumbnails in `%LOCALAPPDATA%` under the same name.
More in [SECURITY.md](SECURITY.md).

## Questions

**Does it change my photos?** No. Marks go into `NAME.xmp` beside the photo. Export can move files, and Undo moves them back.

**Does it delete anything?** No. A reject is only a mark.

**Can I trust "Eyes closed?"** It is a hint. You decide.

## Development in brief

`src` is the React interface, `src-tauri/core` the engine without Tauri, `src-tauri/src` the commands, and `raw-helper` the separate RAW
decoder. Design rules are in [DESIGN.md](../DESIGN.md), measurements in [PERFORMANCE.md](PERFORMANCE.md).

`pnpm e2e` drives the real app and needs `cargo build -p keeperlight`. The flow with real camera files is skipped unless you download
[those files](CAMERA-FILES.md).
