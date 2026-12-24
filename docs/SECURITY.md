# Security and privacy

Not audited by anyone outside the project. This is what the app holds, what could go wrong, and what was tested.

## What it holds

| Thing | Where | Why it matters |
|---|---|---|
| The photos | Where the photographer keeps them | Often private people, often not repeatable |
| Marks and captions | `NAME.xmp` beside the photo, and the app's database | Hours of work |
| Places and sizes of faces, how far eyes are open, sharpness | Cache in `%LOCALAPPDATA%` | Says where a face is, never who it is. The faces view lines people up by their place in the picture alone. No face print is made and no name is guessed |

Nothing leaves the PC. There is no account, no telemetry and no upload. Clearing the thumbnails in Settings also deletes what was found
about faces.

## Who could attack it, and how

| Way in | What could happen | What stops it | Tested by |
|---|---|---|---|
| A crafted or damaged photo on a client's card | Crash, endless loop, all memory used | Every offset is checked against the file, at most 512 MB is read for one preview, pictures over 400 megapixels are refused, a crash in a decoder is caught and shown on that frame | Units in `tiff.rs` and `image.rs`; flow "damaged files and a stopped card copy" |
| A RAW file that breaks the full decoder | Code running inside the app | The decoder is a separate program with no window, one file at a time, 40 s and 1 GB at most, and ends with the app | Flows "developing a file…" and "closing while a RAW is developed" |
| A crafted sidecar | Entity bomb, deep nesting, giant file, lost edits | No entity is expanded, 64 MB at most, a file that cannot be understood is never overwritten | Unit `hostile_sidecars_are_refused_and_left_alone`, `broken_sidecars_are_never_overwritten` |
| Text from a photo shown in the interface | Script running in the window | React writes text as text, no HTML is ever inserted, scripts only from the app itself (content security policy) | Policy in `tauri.conf.json`; no `dangerouslySetInnerHTML` in `src` |
| A script that got into the window anyway | Reading or deleting other files | The window has no file, shell or network permission. It can only name frames of the open folder by number, and Rust checks each one | `capabilities/main.json` |
| Names and templates with `..`, `CON` or a drive letter | Writing outside the chosen folder | Names are cleaned in Rust, destinations inside the source are refused | Units in `text.rs` and `ingest.rs` |
| A bad copy or a pulled card | Lost photos | Every copy is read back and compared, half files are removed, nothing is ever deleted from a card | Flow "copy from card" |

The two face models are inside the program and only do arithmetic on pixels. They are not downloaded and cannot be replaced by a file in the
photo folder.

## Network

None. Buttons in the About tab open a web page in the browser, only when clicked.

## Known limits

- The installer is not signed yet, so Windows cannot confirm who made it.
- The RAW decoder is a separate process, but not a locked-down one: it runs with the user's rights.
- Someone who can use the Windows account can read the cache, like any other file of that user.
