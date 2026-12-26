## Every scenario

Frames a second are frames presented over the phase's length; in brackets, the median work of a frame.

| phone | app | path | finished | cold start (ms) | PSS at start / end (MB) | scroll | sheet | idle | GPU frames | chose | picture |
|---|---|---|---|---|---|---|---|---|---|---|---|
| SM-A065M | snapsearch | cpu | yes | 1632 | 35 / 174 | 20 fps (38.6 ms) | 49 fps (7.8 ms) | 0 fps (3.6 ms) | 0 of 338 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/snapsearch.png (720x1600, 169858 bytes) |
| SM-A065M | snapsearch | gpu | yes | 1896 | 41 / 168 | 27 fps (27.0 ms) | 58 fps (6.2 ms) | 0 fps (8.4 ms) | 427 of 427 | – | – |
| SM-A065M | snapsearch | gpu-full | yes | 811 | 43 / 226 | 22 fps (37.1 ms) | 54 fps (6.0 ms) | 0 fps (8.8 ms) | 374 of 379 | – | – |
| SM-A065M | snapsearch | auto-1 | yes | 568 | 43 / 194 | 41 fps (19.5 ms) | 54 fps (6.3 ms) | 0 fps (4.8 ms) | 0 of 519 | cpu for now; the gpu is measured next launch (measured: cpu 23.23 ms; budget 16.67 ms) | – |
| SM-A065M | snapsearch | auto-2 | yes | 604 | 44 / 158 | 39 fps (18.3 ms) | 58 fps (6.7 ms) | 0 fps (6.7 ms) | 520 of 520 | gpu (measured: cpu 23.23 ms, gpu 16.97 ms; budget 16.67 ms) | – |
| SM-A065M | snapsearch | auto-3 | yes | 673 | 42 / 165 | 40 fps (18.4 ms) | 58 fps (6.2 ms) | 0 fps (7.3 ms) | 528 of 528 | gpu (calibrated earlier: cpu 23.23 ms, gpu 16.97 ms) | – |
| SM-A065M | upxcale | cpu | yes | 1290 | 26 / 154 | 44 fps (17.9 ms) | 38 fps (0.3 ms) | 0 fps (0.3 ms) | 0 of 465 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/upxcale.png (720x1600, 416286 bytes) |
| SM-A065M | upxcale | gpu | yes | 814 | 29 / 136 | 53 fps (16.5 ms) | 40 fps (0.3 ms) | 0 fps (0.1 ms) | 547 of 548 | – | – |
| SM-A065M | upxcale | gpu-full | yes | 923 | 29 / 172 | 31 fps (24.6 ms) | 34 fps (0.3 ms) | 0 fps (0.2 ms) | 360 of 365 | – | – |
| SM-A065M | upxcale | auto-1 | yes | 591 | 29 / 157 | 56 fps (13.0 ms) | 41 fps (0.5 ms) | 0 fps (0.2 ms) | 0 of 574 | cpu for now; the gpu is measured next launch (measured: cpu 16.32 ms; budget 16.67 ms) | – |
| SM-A065M | upxcale | auto-2 | yes | 583 | 30 / 78 | 44 fps (18.6 ms) | 54 fps (0.3 ms) | 0 fps (0.2 ms) | 543 of 543 | cpu (measured: cpu 16.32 ms, gpu 19.47 ms; budget 16.67 ms) | – |
| SM-A065M | upxcale | auto-3 | yes | 497 | 29 / 174 | 55 fps (14.8 ms) | 39 fps (0.6 ms) | 0 fps (0.3 ms) | 0 of 562 | cpu (calibrated earlier: cpu 16.32 ms, gpu 19.47 ms) | – |
| SM-A065M | soma | cpu | yes | 677 | 42 / 125 | 37 fps (0.4 ms) | 15 fps (68.3 ms) | 0 fps (0.5 ms) | 0 of 329 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/soma.png (720x1600, 267284 bytes) |
| SM-A065M | soma | gpu | yes | 582 | 46 / 104 | 40 fps (0.3 ms) | 33 fps (0.6 ms) | 0 fps (0.2 ms) | 430 of 430 | – | – |
| SM-A065M | soma | gpu-full | yes | 576 | 46 / 136 | 37 fps (0.3 ms) | 22 fps (0.6 ms) | 0 fps (0.4 ms) | 360 of 362 | – | – |
| SM-A065M | soma | auto-1 | yes | 561 | 46 / 122 | 37 fps (0.4 ms) | 15 fps (69.7 ms) | 0 fps (0.3 ms) | 0 of 331 | cpu for now; the gpu is measured next launch (measured: cpu 0.45 ms; budget 16.67 ms) | – |
| SM-A065M | soma | auto-2 | yes | 583 | 47 / 106 | 40 fps (0.3 ms) | 34 fps (0.8 ms) | 0 fps (0.3 ms) | 427 of 427 | gpu (measured: cpu 0.45 ms, gpu 0.32 ms; budget 16.67 ms) | – |
| SM-A065M | soma | auto-3 | yes | 599 | 46 / 111 | 40 fps (0.3 ms) | 34 fps (0.9 ms) | 0 fps (0.3 ms) | 427 of 427 | gpu (calibrated earlier: cpu 0.45 ms, gpu 0.32 ms) | – |
| SM-A065M | three | cpu | yes | 902 | 61 / 85 | 29 fps (11.6 ms) | 35 fps (10.9 ms) | 36 fps (11.3 ms) | 0 of 700 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/three.png (720x1600, 483283 bytes) |
| SM-A065M | three | gpu | yes | 712 | 59 / 70 | 36 fps (4.0 ms) | 47 fps (3.1 ms) | 48 fps (3.1 ms) | 927 of 927 | – | – |
| SM-A065M | three | gpu-full | yes | 695 | 59 / 74 | 34 fps (3.5 ms) | 50 fps (2.6 ms) | 50 fps (2.7 ms) | 945 of 945 | – | – |
| SM-A065M | three | auto-1 | yes | 630 | 58 / 85 | 28 fps (11.8 ms) | 36 fps (11.3 ms) | 35 fps (11.5 ms) | 0 of 703 | cpu for now; the gpu is measured next launch (measured: cpu 9.36 ms; budget 16.67 ms) | – |
| SM-A065M | three | auto-2 | yes | 681 | 59 / 70 | 36 fps (3.9 ms) | 49 fps (2.9 ms) | 50 fps (2.7 ms) | 955 of 955 | gpu (measured: cpu 9.36 ms, gpu 3.86 ms; budget 16.67 ms) | – |
| SM-A065M | three | auto-3 | yes | 643 | 59 / 78 | 36 fps (4.0 ms) | 43 fps (3.5 ms) | 43 fps (3.6 ms) | 866 of 866 | gpu (calibrated earlier: cpu 9.36 ms, gpu 3.86 ms) | – |
| SM-A065M | twin | cpu | yes | 402 | 22 / 58 | 56 fps (6.2 ms) | 60 fps (0.4 ms) | 59 fps (0.4 ms) | 0 of 1253 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/twin.png (720x1600, 55054 bytes) |
| SM-A065M | twin | gpu | yes | 442 | 26 / 51 | 57 fps (11.3 ms) | 60 fps (0.3 ms) | 59 fps (0.3 ms) | 1253 of 1253 | – | – |
| SM-A065M | twin | gpu-full | yes | 462 | 26 / 55 | 55 fps (14.8 ms) | 60 fps (0.3 ms) | 59 fps (0.3 ms) | 1242 of 1242 | – | – |
| SM-A065M | twin | auto-1 | yes | 437 | 26 / 58 | 57 fps (6.2 ms) | 59 fps (0.4 ms) | 59 fps (0.4 ms) | 0 of 1252 | cpu for now; the gpu is measured next launch (measured: cpu 7.43 ms; budget 16.67 ms) | – |
| SM-A065M | twin | auto-2 | yes | 458 | 26 / 49 | 56 fps (11.5 ms) | 60 fps (0.3 ms) | 59 fps (0.3 ms) | 1254 of 1254 | cpu (measured: cpu 7.43 ms, gpu 17.35 ms; budget 16.67 ms) | – |
| SM-A065M | twin | auto-3 | yes | 448 | 25 / 57 | 56 fps (6.2 ms) | 59 fps (0.5 ms) | 59 fps (0.5 ms) | 0 of 1250 | cpu (calibrated earlier: cpu 7.43 ms, gpu 17.35 ms) | – |
| SM-A065M | vavlt | cpu | yes | 463 | 20 / 102 | 54 fps (1.3 ms) | 48 fps (0.6 ms) | 0 fps (0.3 ms) | 0 of 598 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/vavlt.png (720x1600, 148634 bytes) |
| SM-A065M | vavlt | gpu | yes | 410 | 24 / 110 | 60 fps (1.2 ms) | 57 fps (0.4 ms) | 0 fps (0.3 ms) | 671 of 672 | – | – |
| SM-A065M | vavlt | gpu-full | yes | 462 | 24 / 114 | 58 fps (1.3 ms) | 54 fps (0.4 ms) | 0 fps (0.4 ms) | 651 of 652 | – | – |
| SM-A065M | vavlt | auto-1 | yes | 498 | 23 / 104 | 54 fps (1.3 ms) | 49 fps (0.6 ms) | 0 fps (0.4 ms) | 0 of 598 | cpu for now; the gpu is measured next launch (measured: cpu 1.31 ms; budget 16.67 ms) | – |
| SM-A065M | vavlt | auto-2 | yes | 497 | 24 / 110 | 60 fps (1.2 ms) | 56 fps (0.4 ms) | 0 fps (0.6 ms) | 669 of 670 | cpu (measured: cpu 1.31 ms, gpu 1.18 ms; budget 16.67 ms) | – |
| SM-A065M | vavlt | auto-3 | yes | 504 | 24 / 104 | 54 fps (1.3 ms) | 49 fps (0.6 ms) | 0 fps (0.3 ms) | 0 of 597 | cpu (calibrated earlier: cpu 1.31 ms, gpu 1.18 ms) | – |
