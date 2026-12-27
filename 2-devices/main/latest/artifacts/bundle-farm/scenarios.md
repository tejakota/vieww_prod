## Every scenario

Frames a second are frames presented over the phase's length; in brackets, the median work of a frame.

| phone | app | path | finished | cold start (ms) | PSS at start / end (MB) | scroll | sheet | idle | GPU frames | chose | picture |
|---|---|---|---|---|---|---|---|---|---|---|---|
| SM-A047F | snapsearch | cpu | yes | 2163 | 59 / 186 | 21 fps (33.0 ms) | 59 fps (6.9 ms) | 0 fps (12.7 ms) | 0 of 376 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/snapsearch.png (720x1600, 170978 bytes) |
| SM-A047F | snapsearch | gpu | yes | 2977 | 35 / 162 | 21 fps (27.7 ms) | 82 fps (6.3 ms) | 0 fps (6.3 ms) | 472 of 472 | – | – |
| SM-A047F | snapsearch | gpu-full | yes | 1045 | 35 / 204 | 17 fps (43.7 ms) | 74 fps (6.2 ms) | 0 fps (9.2 ms) | 419 of 424 | – | – |
| SM-A047F | snapsearch | auto-1 | yes | 918 | 34 / 194 | 28 fps (30.0 ms) | 75 fps (5.9 ms) | 0 fps (5.0 ms) | 0 of 503 | cpu for now; the gpu is measured next launch (measured: cpu 36.64 ms; budget 11.11 ms) | – |
| SM-A047F | snapsearch | auto-2 | yes | 1117 | 42 / 155 | 29 fps (26.9 ms) | 84 fps (5.9 ms) | 0 fps (9.9 ms) | 544 of 544 | gpu (measured: cpu 36.64 ms, gpu 26.93 ms; budget 11.11 ms) | – |
| SM-A047F | snapsearch | auto-3 | yes | 950 | 35 / 149 | 29 fps (26.9 ms) | 63 fps (6.9 ms) | 0 fps (8.6 ms) | 467 of 467 | gpu (calibrated earlier: cpu 36.64 ms, gpu 26.93 ms) | – |
| SM-A047F | upxcale | cpu | yes | 744 | 21 / 154 | 45 fps (22.5 ms) | 37 fps (0.5 ms) | 4 fps (0.5 ms) | 0 of 519 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/upxcale.png (720x1600, 408201 bytes) |
| SM-A047F | upxcale | gpu | yes | 754 | 24 / 75 | 46 fps (17.1 ms) | 48 fps (0.3 ms) | 4 fps (0.2 ms) | 563 of 563 | – | – |
| SM-A047F | upxcale | gpu-full | yes | 937 | 25 / 145 | 24 fps (30.4 ms) | 37 fps (0.2 ms) | 4 fps (0.2 ms) | 358 of 364 | – | – |
| SM-A047F | upxcale | auto-1 | yes | 674 | 23 / 155 | 45 fps (22.2 ms) | 38 fps (0.5 ms) | 4 fps (0.4 ms) | 0 of 520 | cpu for now; the gpu is measured next launch (measured: cpu 8.36 ms; budget 11.11 ms) | – |
| SM-A047F | upxcale | auto-2 | yes | 686 | 24 / 78 | 46 fps (18.0 ms) | 52 fps (0.3 ms) | 5 fps (0.3 ms) | 587 of 587 | cpu (measured: cpu 8.36 ms, gpu 13.83 ms; budget 11.11 ms) | – |
| SM-A047F | upxcale | auto-3 | yes | 696 | 23 / 155 | 45 fps (22.5 ms) | 37 fps (0.6 ms) | 4 fps (0.5 ms) | 0 of 517 | cpu (calibrated earlier: cpu 8.36 ms, gpu 13.83 ms) | – |
| SM-A047F | soma | cpu | yes | 1008 | 38 / 116 | 30 fps (0.3 ms) | 6 fps (170.4 ms) | 4 fps (0.6 ms) | 0 of 278 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/soma.png (720x1600, 326122 bytes) |
| SM-A047F | soma | gpu | yes | 943 | 41 / 99 | 36 fps (0.3 ms) | 12 fps (89.7 ms) | 4 fps (0.3 ms) | 344 of 344 | – | – |
| SM-A047F | soma | gpu-full | yes | 1002 | 41 / 121 | 33 fps (0.3 ms) | 6 fps (144.1 ms) | 4 fps (0.3 ms) | 304 of 305 | – | – |
| SM-A047F | soma | auto-1 | yes | 914 | 39 / 119 | 30 fps (0.3 ms) | 6 fps (166.3 ms) | 4 fps (0.6 ms) | 0 of 281 | cpu for now; the gpu is measured next launch (measured: cpu 0.33 ms; budget 11.11 ms) | – |
| SM-A047F | soma | auto-2 | yes | 953 | 41 / 102 | 36 fps (0.3 ms) | 12 fps (90.9 ms) | 4 fps (0.4 ms) | 354 of 354 | cpu (measured: cpu 0.33 ms, gpu 0.35 ms; budget 11.11 ms) | – |
| SM-A047F | soma | auto-3 | yes | 1005 | 40 / 120 | 30 fps (0.3 ms) | 6 fps (168.3 ms) | 5 fps (0.4 ms) | 0 of 286 | cpu (calibrated earlier: cpu 0.33 ms, gpu 0.35 ms) | – |
| SM-A047F | three | cpu | yes | 1240 | 53 / 86 | 19 fps (20.5 ms) | 22 fps (21.1 ms) | 22 fps (20.9 ms) | 0 of 448 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/three.png (720x1600, 476892 bytes) |
| SM-A047F | three | gpu | yes | 941 | 54 / 63 | 26 fps (3.6 ms) | 33 fps (3.4 ms) | 33 fps (3.4 ms) | 652 of 652 | – | – |
| SM-A047F | three | gpu-full | yes | 907 | 53 / 70 | 28 fps (3.2 ms) | 35 fps (3.7 ms) | 36 fps (3.7 ms) | 696 of 696 | – | – |
| SM-A047F | three | auto-1 | yes | 900 | 52 / 79 | 20 fps (19.5 ms) | 22 fps (21.8 ms) | 23 fps (21.1 ms) | 0 of 462 | cpu for now; the gpu is measured next launch (measured: cpu 16.67 ms; budget 11.11 ms) | – |
| SM-A047F | three | auto-2 | yes | 963 | 53 / 64 | 27 fps (3.5 ms) | 35 fps (3.3 ms) | 33 fps (3.5 ms) | 661 of 661 | gpu (measured: cpu 16.67 ms, gpu 3.20 ms; budget 11.11 ms) | – |
| SM-A047F | three | auto-3 | yes | 925 | 53 / 63 | 27 fps (3.7 ms) | 34 fps (3.5 ms) | 34 fps (3.5 ms) | 664 of 664 | gpu (calibrated earlier: cpu 16.67 ms, gpu 3.20 ms) | – |
| SM-A047F | twin | cpu | yes | 561 | 18 / 54 | 87 fps (5.1 ms) | 90 fps (0.4 ms) | 88 fps (0.3 ms) | 0 of 1894 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/twin.png (720x1600, 55048 bytes) |
| SM-A047F | twin | gpu | yes | 599 | 21 / 46 | 88 fps (10.4 ms) | 91 fps (0.3 ms) | 90 fps (0.2 ms) | 1910 of 1910 | – | – |
| SM-A047F | twin | gpu-full | yes | 677 | 21 / 46 | 80 fps (4.9 ms) | 91 fps (0.3 ms) | 90 fps (0.2 ms) | 1848 of 1848 | – | – |
| SM-A047F | twin | auto-1 | yes | 560 | 20 / 52 | 86 fps (5.1 ms) | 90 fps (0.4 ms) | 90 fps (0.3 ms) | 0 of 1890 | cpu for now; the gpu is measured next launch (measured: cpu 3.52 ms; budget 11.11 ms) | – |
| SM-A047F | twin | auto-2 | yes | 619 | 20 / 41 | 88 fps (10.6 ms) | 91 fps (0.3 ms) | 90 fps (0.2 ms) | 1908 of 1908 | cpu (measured: cpu 3.52 ms, gpu 10.90 ms; budget 11.11 ms) | – |
| SM-A047F | twin | auto-3 | yes | 543 | 20 / 51 | 87 fps (5.1 ms) | 90 fps (0.3 ms) | 90 fps (0.3 ms) | 0 of 1893 | cpu (calibrated earlier: cpu 3.52 ms, gpu 10.90 ms) | – |
| SM-A047F | vavlt | cpu | yes | 651 | 16 / 101 | 72 fps (0.8 ms) | 57 fps (0.5 ms) | 0 fps (0.5 ms) | 0 of 765 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/vavlt.png (720x1600, 133992 bytes) |
| SM-A047F | vavlt | gpu | yes | 602 | 19 / 58 | 85 fps (0.8 ms) | 80 fps (0.3 ms) | 0 fps (0.2 ms) | 951 of 951 | – | – |
| SM-A047F | vavlt | gpu-full | yes | 643 | 19 / 71 | 82 fps (0.9 ms) | 73 fps (0.3 ms) | 0 fps (0.2 ms) | 897 of 897 | – | – |
| SM-A047F | vavlt | auto-1 | yes | 599 | 18 / 118 | 64 fps (0.8 ms) | 51 fps (0.5 ms) | 0 fps (0.2 ms) | 0 of 679 | cpu for now; the gpu is measured next launch (measured: cpu 0.53 ms; budget 11.11 ms) | – |
| SM-A047F | vavlt | auto-2 | yes | 591 | 19 / 67 | 85 fps (0.9 ms) | 80 fps (0.3 ms) | 0 fps (0.2 ms) | 948 of 948 | cpu (measured: cpu 0.53 ms, gpu 0.48 ms; budget 11.11 ms) | – |
| SM-A047F | vavlt | auto-3 | yes | 609 | 18 / 116 | 73 fps (0.7 ms) | 56 fps (0.4 ms) | 0 fps (0.6 ms) | 0 of 766 | cpu (calibrated earlier: cpu 0.53 ms, gpu 0.48 ms) | – |
