# Speed

Release build of 2026-12-24, 5,000 frames made of 36 real camera files (hard links), one run, files already in the Windows file cache.
Other programs kept the processor at 88 to 99%. Reading a card or a cold disk was not measured.

| What | Budget | Measured |
|---|---|---|
| App start to usable window | 1 s | 0.53 to 0.87 s (4 starts) |
| Start to first picture, 5,000 frames | 2 s | 1.2 s |
| Key to picture, 6 frames a second | 50 ms median | 23 ms median, 52 ms p95, 65 ms worst |
| Key to picture, 12 frames a second | 50 ms median | 15 ms median, 26 ms p95, 38 ms worst |
| Jump to a frame never seen | 100 ms median | 19 ms median, 270 ms worst |
| Contact sheet scrolling | 16.7 ms a picture | 8.3 ms median, **18.2 ms p95: over budget** |
| Reject to the next best | 100 ms | 37 ms median, 59 ms worst |
| New folder: moments of the day on screen | 3 s | 1.4 s |
| New folder: first proposal | 5 s | 4.4 s |
| New folder: every frame looked at | none set | 47 s for 5,000 frames from 35 cameras. With Galaxy S9 files, which hold no preview and must be developed one by one, 155 s |
| Eyes and focus check | none set | 22 frames a second, so about 4 minutes for 5,000. The shortlist can be used meanwhile |
| Memory, start screen | 300 MB | 292 MB in 7 processes, 7 MB of it the app, the rest WebView2 |
| Memory, 32 samples open | none set | 538 MB |

Budgets for the shortlist and memory were written down together with the results, not before.
Repeat: `node e2e/links.mjs <RAW folder> <new folder>`, then `node e2e/speed.mjs <new folder>` and `node e2e/footprint.mjs`.
