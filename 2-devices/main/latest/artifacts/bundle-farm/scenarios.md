## Every scenario

Frames a second are frames presented over the phase's length; in brackets, the median work of a frame.

| phone | app | path | finished | cold start (ms) | PSS at start / end (MB) | scroll | sheet | idle | GPU frames | chose | picture |
|---|---|---|---|---|---|---|---|---|---|---|---|
| SM-S918U1 | snapsearch | cpu | yes | 535 | 104 / 449 | 62 fps (12.5 ms) | 58 fps (2.1 ms) | 0 fps (1.3 ms) | 0 of 692 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/snapsearch.png (1080x2316, 244814 bytes) |
| SM-S918U1 | snapsearch | gpu | yes | 375 | 45 / 314 | 118 fps (8.1 ms) | 120 fps (2.3 ms) | 0 fps (1.0 ms) | 1360 of 1360 | – | – |
| SM-S918U1 | snapsearch | auto-1 | yes | 227 | 49 / 305 | 120 fps (1.7 ms) | 120 fps (2.4 ms) | 0 fps (1.5 ms) | 1378 of 1378 | gpu (measured: gpu 8.18 ms; budget 8.33 ms) | – |
