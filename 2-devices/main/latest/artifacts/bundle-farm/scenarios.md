## Every scenario

Frames a second are frames presented over the phase's length; in brackets, the median work of a frame.

| phone | app | path | finished | cold start (ms) | PSS at start / end (MB) | scroll | sheet | idle | GPU frames | chose | picture |
|---|---|---|---|---|---|---|---|---|---|---|---|
| SM-A047F | snapsearch | cpu | yes | 1204 | 32 / 189 | 25 fps (33.0 ms) | 56 fps (6.8 ms) | 0 fps (6.8 ms) | 0 of 403 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/snapsearch.png (720x1600, 196100 bytes) |
| SM-A047F | snapsearch | gpu | yes | 2380 | 35 / 212 | 25 fps (18.7 ms) | 84 fps (6.4 ms) | 0 fps (11.7 ms) | 518 of 522 | – | – |
| SM-A047F | snapsearch | gpu-full | yes | 988 | 36 / 198 | 35 fps (18.3 ms) | 59 fps (7.5 ms) | 0 fps (11.4 ms) | 488 of 492 | – | – |
| SM-A047F | snapsearch | auto-1 | yes | 738 | 34 / 188 | 28 fps (29.8 ms) | 79 fps (4.3 ms) | 0 fps (4.8 ms) | 0 of 522 | cpu for now; the gpu is measured next launch (measured: cpu 36.96 ms; budget 11.11 ms) | – |
| SM-A047F | snapsearch | auto-2 | yes | 877 | 35 / 203 | 38 fps (16.5 ms) | 60 fps (8.1 ms) | 0 fps (10.4 ms) | 517 of 521 | gpu (measured: cpu 36.96 ms, gpu 25.61 ms; budget 11.11 ms) | – |
| SM-A047F | snapsearch | auto-3 | yes | 890 | 35 / 161 | 53 fps (14.6 ms) | 59 fps (8.7 ms) | 0 fps (8.5 ms) | 624 of 624 | gpu (calibrated earlier: cpu 36.96 ms, gpu 25.61 ms) | – |
| SM-A047F | upxcale | cpu | yes | 748 | 22 / 155 | 46 fps (22.0 ms) | 37 fps (0.6 ms) | 4 fps (0.6 ms) | 0 of 518 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/upxcale.png (720x1600, 387694 bytes) |
| SM-A047F | upxcale | gpu | yes | 855 | 25 / 158 | 83 fps (10.4 ms) | 33 fps (0.3 ms) | 4 fps (0.3 ms) | 774 of 780 | – | – |
| SM-A047F | upxcale | gpu-full | yes | 650 | 25 / 143 | 85 fps (10.3 ms) | 61 fps (0.3 ms) | 4 fps (0.2 ms) | 902 of 903 | – | – |
| SM-A047F | upxcale | auto-1 | yes | 686 | 24 / 156 | 45 fps (22.1 ms) | 38 fps (0.6 ms) | 4 fps (0.6 ms) | 0 of 522 | cpu for now; the gpu is measured next launch (measured: cpu 10.28 ms; budget 11.11 ms) | – |
| SM-A047F | upxcale | auto-2 | yes | 714 | 25 / 146 | 85 fps (10.2 ms) | 64 fps (0.3 ms) | 4 fps (0.3 ms) | 904 of 905 | cpu (measured: cpu 10.28 ms, gpu 10.95 ms; budget 11.11 ms) | – |
| SM-A047F | upxcale | auto-3 | yes | 659 | 24 / 155 | 45 fps (22.8 ms) | 37 fps (0.5 ms) | 4 fps (0.4 ms) | 0 of 521 | cpu (calibrated earlier: cpu 10.28 ms, gpu 10.95 ms) | – |
| SM-A047F | soma | cpu | yes | 795 | 38 / 115 | 30 fps (0.3 ms) | 6 fps (157.9 ms) | 4 fps (0.6 ms) | 0 of 285 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/soma.png (720x1600, 326122 bytes) |
| SM-A047F | soma | gpu | yes | 810 | 42 / 99 | 36 fps (0.3 ms) | 11 fps (85.0 ms) | 3 fps (0.3 ms) | 336 of 336 | – | – |
| SM-A047F | soma | gpu-full | yes | 815 | 41 / 100 | 36 fps (0.3 ms) | 10 fps (102.2 ms) | 4 fps (0.4 ms) | 339 of 339 | – | – |
| SM-A047F | soma | auto-1 | yes | 783 | 41 / 117 | 30 fps (0.4 ms) | 6 fps (160.6 ms) | 4 fps (0.6 ms) | 0 of 278 | cpu for now; the gpu is measured next launch (measured: cpu 0.48 ms; budget 11.11 ms) | – |
| SM-A047F | soma | auto-2 | yes | 819 | 42 / 98 | 36 fps (0.2 ms) | 10 fps (99.7 ms) | 3 fps (0.3 ms) | 338 of 338 | gpu (measured: cpu 0.48 ms, gpu 0.15 ms; budget 11.11 ms) | – |
| SM-A047F | soma | auto-3 | yes | 802 | 42 / 98 | 36 fps (0.2 ms) | 10 fps (94.1 ms) | 4 fps (0.3 ms) | 344 of 344 | gpu (calibrated earlier: cpu 0.48 ms, gpu 0.15 ms) | – |
| SM-A047F | three | cpu | yes | 1181 | 54 / 87 | 20 fps (19.7 ms) | 22 fps (21.6 ms) | 21 fps (21.6 ms) | 0 of 449 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/three.png (720x1600, 477899 bytes) |
| SM-A047F | three | gpu | yes | 909 | 53 / 64 | 28 fps (3.3 ms) | 33 fps (3.4 ms) | 34 fps (3.4 ms) | 662 of 662 | – | – |
| SM-A047F | three | gpu-full | yes | 866 | 54 / 64 | 27 fps (3.3 ms) | 34 fps (3.3 ms) | 34 fps (3.4 ms) | 665 of 665 | – | – |
| SM-A047F | three | auto-1 | yes | 901 | 53 / 80 | 20 fps (19.9 ms) | 23 fps (21.5 ms) | 23 fps (21.1 ms) | 0 of 459 | cpu for now; the gpu is measured next launch (measured: cpu 18.25 ms; budget 11.11 ms) | – |
| SM-A047F | three | auto-2 | yes | 895 | 54 / 64 | 27 fps (3.5 ms) | 34 fps (3.5 ms) | 34 fps (3.4 ms) | 663 of 663 | gpu (measured: cpu 18.25 ms, gpu 3.39 ms; budget 11.11 ms) | – |
| SM-A047F | three | auto-3 | yes | 943 | 54 / 64 | 26 fps (3.6 ms) | 33 fps (3.3 ms) | 33 fps (3.6 ms) | 644 of 644 | gpu (calibrated earlier: cpu 18.25 ms, gpu 3.39 ms) | – |
| SM-A047F | twin | cpu | yes | 577 | 18 / 53 | 87 fps (5.0 ms) | 90 fps (0.3 ms) | 88 fps (0.3 ms) | 0 of 1895 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/twin.png (720x1600, 54571 bytes) |
| SM-A047F | twin | gpu | yes | 549 | 22 / 40 | 89 fps (10.6 ms) | 91 fps (0.3 ms) | 90 fps (0.3 ms) | 1915 of 1915 | – | – |
| SM-A047F | twin | gpu-full | yes | 556 | 22 / 45 | 89 fps (5.8 ms) | 91 fps (0.3 ms) | 90 fps (0.3 ms) | 1916 of 1916 | – | – |
| SM-A047F | twin | auto-1 | yes | 546 | 20 / 50 | 86 fps (5.1 ms) | 90 fps (0.4 ms) | 90 fps (0.3 ms) | 0 of 1894 | cpu for now; the gpu is measured next launch (measured: cpu 4.96 ms; budget 11.11 ms) | – |
| SM-A047F | twin | auto-2 | yes | 564 | 22 / 38 | 89 fps (6.1 ms) | 91 fps (0.3 ms) | 90 fps (0.3 ms) | 1915 of 1915 | cpu (measured: cpu 4.96 ms, gpu 10.77 ms; budget 11.11 ms) | – |
| SM-A047F | twin | auto-3 | yes | 577 | 20 / 50 | 87 fps (5.1 ms) | 90 fps (0.4 ms) | 90 fps (0.4 ms) | 0 of 1893 | cpu (calibrated earlier: cpu 4.96 ms, gpu 10.77 ms) | – |
| SM-A047F | vavlt | cpu | yes | 638 | 17 / 106 | 65 fps (0.9 ms) | 50 fps (0.5 ms) | 0 fps (0.4 ms) | 0 of 679 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/vavlt.png (720x1600, 147146 bytes) |
| SM-A047F | vavlt | gpu | yes | 607 | 20 / 75 | 86 fps (0.8 ms) | 75 fps (0.3 ms) | 0 fps (0.5 ms) | 937 of 937 | – | – |
| SM-A047F | vavlt | gpu-full | yes | 628 | 20 / 72 | 85 fps (0.8 ms) | 73 fps (0.3 ms) | 0 fps (0.3 ms) | 920 of 920 | – | – |
| SM-A047F | vavlt | auto-1 | yes | 605 | 19 / 89 | 68 fps (0.7 ms) | 44 fps (0.5 ms) | 0 fps (0.3 ms) | 0 of 685 | cpu for now; the gpu is measured next launch (measured: cpu 0.53 ms; budget 11.11 ms) | – |
| SM-A047F | vavlt | auto-2 | yes | 584 | 20 / 62 | 86 fps (0.8 ms) | 77 fps (0.3 ms) | 0 fps (0.2 ms) | 944 of 944 | cpu (measured: cpu 0.53 ms, gpu 0.51 ms; budget 11.11 ms) | – |
| SM-A047F | vavlt | auto-3 | yes | 583 | 19 / 118 | 64 fps (1.0 ms) | 51 fps (0.5 ms) | 0 fps (0.3 ms) | 0 of 680 | cpu (calibrated earlier: cpu 0.53 ms, gpu 0.51 ms) | – |
| SM-A047F | u | cpu | yes | 635 | 20 / 112 | 14 fps (23.6 ms) | 4 fps (215.8 ms) | 5 fps (173.0 ms) | 0 of 179 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/u.png (720x1600, 364895 bytes) |
| SM-A047F | u | gpu | yes | 612 | 23 / 64 | 29 fps (6.9 ms) | 13 fps (83.1 ms) | 13 fps (82.6 ms) | 392 of 392 | – | – |
| SM-A047F | u | gpu-full | yes | 637 | 23 / 136 | 14 fps (76.5 ms) | 6 fps (119.2 ms) | 10 fps (102.5 ms) | 221 of 225 | – | – |
| SM-A047F | u | auto-1 | yes | 644 | 22 / 106 | 14 fps (23.6 ms) | 4 fps (212.9 ms) | 6 fps (172.8 ms) | 0 of 179 | cpu for now; the gpu is measured next launch (measured: cpu 22.77 ms; budget 11.11 ms) | – |
| SM-A047F | u | auto-2 | yes | 612 | 23 / 76 | 29 fps (6.8 ms) | 13 fps (81.8 ms) | 13 fps (82.4 ms) | 395 of 395 | gpu (measured: cpu 22.77 ms, gpu 0.15 ms; budget 11.11 ms) | – |
| SM-A047F | u | auto-3 | yes | 641 | 23 / 77 | 29 fps (6.9 ms) | 12 fps (84.6 ms) | 13 fps (82.9 ms) | 389 of 389 | gpu (calibrated earlier: cpu 22.77 ms, gpu 0.15 ms) | – |
| SM-A047F | travelnn | cpu | yes | 620 | 18 / 78 | 86 fps (5.6 ms) | 73 fps (0.7 ms) | 4 fps (0.6 ms) | 0 of 965 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/travelnn.png (720x1600, 112674 bytes) |
| SM-A047F | travelnn | gpu | yes | 580 | 21 / 78 | 82 fps (7.9 ms) | 85 fps (0.4 ms) | 4 fps (0.4 ms) | 984 of 984 | – | – |
| SM-A047F | travelnn | gpu-full | yes | 561 | 21 / 82 | 82 fps (7.6 ms) | 85 fps (0.4 ms) | 4 fps (0.3 ms) | 981 of 981 | – | – |
| SM-A047F | travelnn | auto-1 | yes | 575 | 20 / 78 | 86 fps (5.8 ms) | 85 fps (0.7 ms) | 3 fps (0.6 ms) | 0 of 1005 | cpu for now; the gpu is measured next launch (measured: cpu 8.20 ms; budget 11.11 ms) | – |
| SM-A047F | travelnn | auto-2 | yes | 558 | 21 / 80 | 82 fps (8.8 ms) | 85 fps (0.4 ms) | 4 fps (0.4 ms) | 983 of 983 | cpu (measured: cpu 8.19 ms, gpu 10.94 ms; budget 11.11 ms) | – |
| SM-A047F | travelnn | auto-3 | yes | 567 | 20 / 72 | 86 fps (5.6 ms) | 85 fps (0.6 ms) | 3 fps (0.5 ms) | 0 of 1007 | cpu (calibrated earlier: cpu 8.19 ms, gpu 10.94 ms) | – |
