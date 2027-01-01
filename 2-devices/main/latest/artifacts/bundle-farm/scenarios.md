## Every scenario

Frames a second are frames presented over the phase's length; in brackets, the median work of a frame.

| phone | app | path | finished | cold start (ms) | PSS at start / end (MB) | scroll | sheet | idle | GPU frames | chose | picture |
|---|---|---|---|---|---|---|---|---|---|---|---|
| SM-S918B | snapsearch | cpu | yes | 396 | 98 / 462 | 69 fps (11.2 ms) | 57 fps (1.9 ms) | 0 fps (1.9 ms) | 0 of 744 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/snapsearch.png (1080x2316, 259375 bytes) |
| SM-S918B | snapsearch | gpu | yes | 363 | 64 / 323 | 118 fps (7.5 ms) | 118 fps (2.4 ms) | 0 fps (1.3 ms) | 1352 of 1352 | – | – |
| SM-S918B | snapsearch | auto-1 | yes | 258 | 61 / 314 | 120 fps (7.4 ms) | 119 fps (2.4 ms) | 0 fps (2.4 ms) | 1366 of 1366 | gpu (measured: gpu 8.05 ms; budget 8.33 ms) | – |
| SM-S918B | snapsearch | auto-2 | yes | 234 | 64 / 331 | 120 fps (2.5 ms) | 118 fps (2.3 ms) | 0 fps (3.7 ms) | 1370 of 1370 | gpu (calibrated earlier: gpu 8.05 ms) | – |
| SM-S918B | snapsearch | auto-3 | yes | 262 | 72 / 328 | 120 fps (2.5 ms) | 118 fps (2.3 ms) | 0 fps (1.3 ms) | 1366 of 1366 | gpu (calibrated earlier: gpu 8.05 ms) | – |
