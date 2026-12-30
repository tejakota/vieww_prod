## Every scenario

Frames a second are frames presented over the phase's length; in brackets, the median work of a frame.

| phone | app | path | finished | cold start (ms) | PSS at start / end (MB) | scroll | sheet | idle | GPU frames | chose | picture |
|---|---|---|---|---|---|---|---|---|---|---|---|
| SM-A047F | snapsearch | cpu | yes | 1361 | 35 / 188 | 24 fps (33.8 ms) | 59 fps (6.2 ms) | 0 fps (6.2 ms) | 0 of 412 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/snapsearch.png (720x1600, 188345 bytes) |
| SM-A047F | snapsearch | gpu | yes | 2596 | 36 / 164 | 34 fps (15.8 ms) | 61 fps (6.4 ms) | 0 fps (7.1 ms) | 489 of 489 | – | – |
| SM-A047F | snapsearch | gpu-full | yes | 876 | 36 / 155 | 45 fps (16.2 ms) | 58 fps (7.0 ms) | 0 fps (8.0 ms) | 562 of 562 | – | – |
| SM-A047F | snapsearch | auto-1 | yes | 695 | 34 / 188 | 28 fps (28.9 ms) | 83 fps (4.9 ms) | 0 fps (4.4 ms) | 0 of 539 | cpu for now; the gpu is measured next launch (measured: cpu 36.39 ms; budget 11.11 ms) | – |
| SM-A047F | snapsearch | auto-2 | yes | 807 | 36 / 155 | 43 fps (17.2 ms) | 59 fps (5.9 ms) | 0 fps (4.9 ms) | 548 of 548 | gpu (measured: cpu 36.39 ms, gpu 17.54 ms; budget 11.11 ms) | – |
| SM-A047F | snapsearch | auto-3 | yes | 748 | 35 / 155 | 42 fps (17.4 ms) | 57 fps (5.2 ms) | 0 fps (5.1 ms) | 541 of 541 | gpu (calibrated earlier: cpu 36.39 ms, gpu 17.54 ms) | – |
| SM-A047F | upxcale | cpu | yes | 679 | 22 / 168 | 44 fps (24.4 ms) | 19 fps (0.4 ms) | 5 fps (0.4 ms) | 0 of 443 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/upxcale.png (720x1600, 414410 bytes) |
| SM-A047F | upxcale | gpu | yes | 875 | 25 / 64 | 84 fps (10.6 ms) | 52 fps (0.3 ms) | 4 fps (0.2 ms) | 863 of 863 | – | – |
| SM-A047F | upxcale | gpu-full | yes | 660 | 25 / 55 | 86 fps (10.2 ms) | 51 fps (0.3 ms) | 5 fps (0.2 ms) | 883 of 883 | – | – |
| SM-A047F | upxcale | auto-1 | yes | 664 | 24 / 170 | 44 fps (24.3 ms) | 18 fps (0.4 ms) | 5 fps (0.3 ms) | 0 of 443 | cpu for now; the gpu is measured next launch (measured: cpu 8.26 ms; budget 11.11 ms) | – |
| SM-A047F | upxcale | auto-2 | yes | 661 | 25 / 71 | 86 fps (10.1 ms) | 50 fps (0.3 ms) | 5 fps (0.2 ms) | 874 of 874 | gpu (measured: cpu 8.26 ms, gpu 10.73 ms; budget 11.11 ms) | – |
| SM-A047F | upxcale | auto-3 | yes | 671 | 25 / 72 | 71 fps (11.3 ms) | 39 fps (0.3 ms) | 5 fps (0.2 ms) | 720 of 720 | gpu (calibrated earlier: cpu 8.26 ms, gpu 10.73 ms) | – |
| SM-A047F | soma | cpu | yes | 736 | 37 / 118 | 48 fps (0.3 ms) | 7 fps (129.0 ms) | 5 fps (0.5 ms) | 0 of 428 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/soma.png (720x1600, 325024 bytes) |
| SM-A047F | soma | gpu | yes | 746 | 40 / 93 | 51 fps (0.2 ms) | 35 fps (0.6 ms) | 5 fps (0.3 ms) | 555 of 555 | – | – |
| SM-A047F | soma | gpu-full | yes | 766 | 40 / 95 | 51 fps (0.2 ms) | 36 fps (0.6 ms) | 5 fps (0.4 ms) | 558 of 558 | – | – |
| SM-A047F | soma | auto-1 | yes | 729 | 39 / 118 | 47 fps (0.3 ms) | 7 fps (127.0 ms) | 5 fps (0.4 ms) | 0 of 418 | cpu for now; the gpu is measured next launch (measured: cpu 0.18 ms; budget 11.11 ms) | – |
| SM-A047F | soma | auto-2 | yes | 739 | 40 / 101 | 51 fps (0.2 ms) | 34 fps (0.7 ms) | 4 fps (0.3 ms) | 553 of 553 | gpu (measured: cpu 0.18 ms, gpu 0.14 ms; budget 11.11 ms) | – |
| SM-A047F | soma | auto-3 | yes | 751 | 40 / 96 | 51 fps (0.3 ms) | 35 fps (0.7 ms) | 5 fps (0.2 ms) | 553 of 553 | gpu (calibrated earlier: cpu 0.18 ms, gpu 0.14 ms) | – |
| SM-A047F | three | cpu | yes | 1222 | 54 / 87 | 18 fps (21.9 ms) | 19 fps (24.6 ms) | 18 fps (24.5 ms) | 0 of 399 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/three.png (720x1600, 473886 bytes) |
| SM-A047F | three | gpu | yes | 904 | 54 / 63 | 23 fps (3.9 ms) | 30 fps (3.8 ms) | 30 fps (3.8 ms) | 585 of 585 | – | – |
| SM-A047F | three | gpu-full | yes | 923 | 54 / 67 | 23 fps (4.1 ms) | 30 fps (3.7 ms) | 30 fps (3.8 ms) | 584 of 584 | – | – |
| SM-A047F | three | auto-1 | yes | 859 | 53 / 80 | 19 fps (20.6 ms) | 19 fps (25.3 ms) | 20 fps (24.5 ms) | 0 of 412 | cpu for now; the gpu is measured next launch (measured: cpu 15.48 ms; budget 11.11 ms) | – |
| SM-A047F | three | auto-2 | yes | 940 | 54 / 63 | 26 fps (3.5 ms) | 31 fps (3.6 ms) | 30 fps (3.7 ms) | 612 of 612 | gpu (measured: cpu 15.48 ms, gpu 3.10 ms; budget 11.11 ms) | – |
| SM-A047F | three | auto-3 | yes | 977 | 54 / 63 | 27 fps (3.4 ms) | 31 fps (3.5 ms) | 30 fps (3.7 ms) | 621 of 621 | gpu (calibrated earlier: cpu 15.48 ms, gpu 3.10 ms) | – |
| SM-A047F | twin | cpu | yes | 566 | 18 / 53 | 87 fps (5.3 ms) | 90 fps (0.3 ms) | 4 fps (0.3 ms) | 0 of 1042 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/twin.png (720x1600, 53353 bytes) |
| SM-A047F | twin | gpu | yes | 593 | 21 / 43 | 81 fps (4.9 ms) | 91 fps (0.3 ms) | 5 fps (0.2 ms) | 1003 of 1003 | – | – |
| SM-A047F | twin | gpu-full | yes | 637 | 21 / 43 | 80 fps (4.8 ms) | 89 fps (0.3 ms) | 5 fps (0.3 ms) | 988 of 988 | – | – |
| SM-A047F | twin | auto-1 | yes | 531 | 20 / 51 | 86 fps (5.3 ms) | 90 fps (0.4 ms) | 5 fps (0.4 ms) | 0 of 1042 | cpu for now; the gpu is measured next launch (measured: cpu 7.66 ms; budget 11.11 ms) | – |
| SM-A047F | twin | auto-2 | yes | 630 | 22 / 43 | 80 fps (4.9 ms) | 91 fps (0.2 ms) | 5 fps (0.2 ms) | 1006 of 1006 | gpu (measured: cpu 7.66 ms, gpu 10.75 ms; budget 11.11 ms) | – |
| SM-A047F | twin | auto-3 | yes | 672 | 21 / 42 | 80 fps (5.0 ms) | 91 fps (0.3 ms) | 5 fps (0.3 ms) | 1000 of 1000 | gpu (calibrated earlier: cpu 7.66 ms, gpu 10.76 ms) | – |
| SM-A047F | vavlt | cpu | yes | 570 | 16 / 108 | 85 fps (0.7 ms) | 63 fps (0.4 ms) | 0 fps (0.5 ms) | 0 of 884 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/vavlt.png (720x1600, 107391 bytes) |
| SM-A047F | vavlt | gpu | yes | 582 | 19 / 46 | 85 fps (0.7 ms) | 68 fps (0.3 ms) | 0 fps (0.2 ms) | 897 of 897 | – | – |
| SM-A047F | vavlt | gpu-full | yes | 636 | 20 / 43 | 85 fps (0.7 ms) | 67 fps (0.3 ms) | 0 fps (0.4 ms) | 897 of 897 | – | – |
| SM-A047F | vavlt | auto-1 | yes | 603 | 18 / 109 | 85 fps (0.7 ms) | 64 fps (0.4 ms) | 0 fps (0.3 ms) | 0 of 882 | cpu for now; the gpu is measured next launch (measured: cpu 0.48 ms; budget 11.11 ms) | – |
| SM-A047F | vavlt | auto-2 | yes | 566 | 19 / 45 | 85 fps (0.7 ms) | 68 fps (0.3 ms) | 0 fps (0.2 ms) | 899 of 899 | gpu (measured: cpu 0.48 ms, gpu 0.46 ms; budget 11.11 ms) | – |
| SM-A047F | vavlt | auto-3 | yes | 617 | 20 / 46 | 85 fps (0.7 ms) | 68 fps (0.3 ms) | 0 fps (0.3 ms) | 893 of 893 | gpu (calibrated earlier: cpu 0.48 ms, gpu 0.46 ms) | – |
| SM-A047F | u | cpu | yes | 681 | 20 / 115 | 12 fps (25.9 ms) | 3 fps (308.2 ms) | 4 fps (267.2 ms) | 0 of 144 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/u.png (720x1600, 403781 bytes) |
| SM-A047F | u | gpu | yes | 598 | 23 / 57 | 38 fps (18.8 ms) | 24 fps (39.0 ms) | 26 fps (37.9 ms) | 632 of 632 | – | – |
| SM-A047F | u | gpu-full | yes | 606 | 23 / 56 | 36 fps (26.5 ms) | 24 fps (38.6 ms) | 26 fps (37.9 ms) | 619 of 619 | – | – |
| SM-A047F | u | auto-1 | yes | 619 | 22 / 108 | 12 fps (25.9 ms) | 3 fps (318.7 ms) | 4 fps (267.5 ms) | 0 of 141 | cpu for now; the gpu is measured next launch (measured: cpu 26.05 ms; budget 11.11 ms) | – |
| SM-A047F | u | auto-2 | yes | 624 | 23 / 57 | 39 fps (16.8 ms) | 24 fps (39.0 ms) | 26 fps (37.8 ms) | 642 of 642 | gpu (measured: cpu 26.05 ms, gpu 6.46 ms; budget 11.11 ms) | – |
| SM-A047F | u | auto-3 | yes | 651 | 23 / 57 | 38 fps (17.7 ms) | 24 fps (38.7 ms) | 26 fps (37.9 ms) | 632 of 632 | gpu (calibrated earlier: cpu 26.05 ms, gpu 6.46 ms) | – |
| SM-A047F | travelnn | cpu | yes | 580 | 18 / 75 | 86 fps (5.7 ms) | 84 fps (0.6 ms) | 5 fps (0.5 ms) | 0 of 1019 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/travelnn.png (720x1600, 109039 bytes) |
| SM-A047F | travelnn | gpu | yes | 624 | 21 / 69 | 79 fps (7.6 ms) | 88 fps (0.4 ms) | 4 fps (0.3 ms) | 973 of 973 | – | – |
| SM-A047F | travelnn | gpu-full | yes | 613 | 21 / 72 | 79 fps (7.8 ms) | 88 fps (0.3 ms) | 5 fps (0.3 ms) | 978 of 978 | – | – |
| SM-A047F | travelnn | auto-1 | yes | 601 | 20 / 79 | 85 fps (5.8 ms) | 84 fps (0.6 ms) | 4 fps (0.6 ms) | 0 of 1008 | cpu for now; the gpu is measured next launch (measured: cpu 10.07 ms; budget 11.11 ms) | – |
| SM-A047F | travelnn | auto-2 | yes | 657 | 22 / 69 | 79 fps (7.8 ms) | 88 fps (0.4 ms) | 5 fps (0.3 ms) | 975 of 975 | gpu (measured: cpu 10.07 ms, gpu 10.54 ms; budget 11.11 ms) | – |
| SM-A047F | travelnn | auto-3 | yes | 563 | 22 / 70 | 79 fps (7.9 ms) | 88 fps (0.4 ms) | 5 fps (0.4 ms) | 981 of 981 | gpu (calibrated earlier: cpu 10.07 ms, gpu 10.53 ms) | – |
| SM-A356E | snapsearch | cpu | yes | 646 | 66 / 414 | 42 fps (17.5 ms) | 68 fps (1.2 ms) | 1 fps (3.2 ms) | 0 of 593 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/snapsearch.png (1080x2340, 287306 bytes) |
| SM-A356E | snapsearch | gpu | yes | 671 | 60 / 312 | 70 fps (8.6 ms) | 60 fps (1.3 ms) | 1 fps (3.0 ms) | 763 of 763 | – | – |
| SM-A356E | snapsearch | gpu-full | yes | 464 | 95 / 302 | 53 fps (17.4 ms) | 59 fps (1.4 ms) | 1 fps (4.4 ms) | 636 of 636 | – | – |
| SM-A356E | snapsearch | auto-1 | yes | 355 | 76 / 416 | 52 fps (15.9 ms) | 57 fps (1.5 ms) | 2 fps (7.4 ms) | 0 of 624 | cpu for now; the gpu is measured next launch (measured: cpu 20.02 ms; budget 8.33 ms) | – |
| SM-A356E | snapsearch | auto-2 | yes | 383 | 56 / 306 | 82 fps (8.8 ms) | 67 fps (1.5 ms) | 1 fps (3.7 ms) | 886 of 886 | gpu (measured: cpu 20.02 ms, gpu 8.97 ms; budget 8.33 ms) | – |
| SM-A356E | snapsearch | auto-3 | yes | 465 | 61 / 305 | 80 fps (9.0 ms) | 67 fps (1.5 ms) | 1 fps (4.7 ms) | 874 of 874 | gpu (calibrated earlier: cpu 20.02 ms, gpu 8.97 ms) | – |
| SM-A356E | upxcale | cpu | yes | 324 | 31 / 196 | 75 fps (11.5 ms) | 47 fps (0.4 ms) | 1 fps (0.4 ms) | 0 of 760 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/upxcale.png (1080x2340, 558688 bytes) |
| SM-A356E | upxcale | gpu | yes | 304 | 33 / 70 | 119 fps (7.0 ms) | 95 fps (0.2 ms) | 2 fps (0.3 ms) | 1275 of 1275 | – | – |
| SM-A356E | upxcale | gpu-full | yes | 307 | 34 / 79 | 120 fps (6.5 ms) | 90 fps (0.2 ms) | 1 fps (0.3 ms) | 1260 of 1260 | – | – |
| SM-A356E | upxcale | auto-1 | yes | 320 | 33 / 190 | 76 fps (11.8 ms) | 48 fps (0.4 ms) | 2 fps (0.4 ms) | 0 of 768 | cpu for now; the gpu is measured next launch (measured: cpu 7.53 ms; budget 8.33 ms) | – |
| SM-A356E | upxcale | auto-2 | yes | 318 | 34 / 71 | 120 fps (7.0 ms) | 94 fps (0.3 ms) | 1 fps (0.6 ms) | 1274 of 1274 | gpu (measured: cpu 7.53 ms, gpu 7.98 ms; budget 8.33 ms) | – |
| SM-A356E | upxcale | auto-3 | yes | 307 | 33 / 71 | 119 fps (6.3 ms) | 94 fps (0.2 ms) | 1 fps (0.4 ms) | 1266 of 1266 | gpu (calibrated earlier: cpu 7.53 ms, gpu 7.97 ms) | – |
| SM-A356E | soma | cpu | yes | 331 | 47 / 144 | 78 fps (0.2 ms) | 53 fps (0.4 ms) | 1 fps (0.2 ms) | 0 of 801 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/soma.png (1080x2340, 567053 bytes) |
| SM-A356E | soma | gpu | yes | 329 | 49 / 130 | 86 fps (0.2 ms) | 68 fps (0.6 ms) | 1 fps (0.5 ms) | 921 of 921 | – | – |
| SM-A356E | soma | gpu-full | yes | 332 | 49 / 137 | 86 fps (0.2 ms) | 68 fps (0.6 ms) | 1 fps (0.3 ms) | 926 of 926 | – | – |
| SM-A356E | soma | auto-1 | yes | 322 | 48 / 274 | 77 fps (0.1 ms) | 52 fps (0.4 ms) | 1 fps (0.4 ms) | 0 of 793 | cpu for now; the gpu is measured next launch (measured: cpu 0.12 ms; budget 8.33 ms) | – |
| SM-A356E | soma | auto-2 | yes | 332 | 49 / 124 | 86 fps (0.2 ms) | 68 fps (0.6 ms) | 1 fps (0.4 ms) | 915 of 915 | gpu (measured: cpu 0.12 ms, gpu 0.11 ms; budget 8.33 ms) | – |
| SM-A356E | soma | auto-3 | yes | 378 | 49 / 203 | 86 fps (0.2 ms) | 68 fps (0.6 ms) | 1 fps (0.4 ms) | 922 of 922 | gpu (calibrated earlier: cpu 0.12 ms, gpu 0.11 ms) | – |
| SM-A356E | three | cpu | yes | 496 | 68 / 129 | 46 fps (11.6 ms) | 52 fps (11.8 ms) | 50 fps (11.7 ms) | 0 of 1067 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/three.png (1080x2340, 842692 bytes) |
| SM-A356E | three | gpu | yes | 391 | 66 / 74 | 78 fps (1.2 ms) | 61 fps (1.2 ms) | 118 fps (1.1 ms) | 1989 of 1989 | – | – |
| SM-A356E | three | gpu-full | yes | 392 | 66 / 76 | 78 fps (1.2 ms) | 57 fps (1.5 ms) | 75 fps (1.5 ms) | 1553 of 1553 | – | – |
| SM-A356E | three | auto-1 | yes | 378 | 65 / 115 | 48 fps (11.4 ms) | 53 fps (11.8 ms) | 53 fps (11.7 ms) | 0 of 1090 | cpu for now; the gpu is measured next launch (measured: cpu 9.10 ms; budget 8.33 ms) | – |
| SM-A356E | three | auto-2 | yes | 398 | 66 / 74 | 78 fps (1.2 ms) | 61 fps (1.2 ms) | 119 fps (1.1 ms) | 2001 of 2001 | gpu (measured: cpu 9.10 ms, gpu 1.24 ms; budget 8.33 ms) | – |
| SM-A356E | three | auto-3 | yes | 394 | 66 / 73 | 78 fps (1.2 ms) | 62 fps (1.2 ms) | 117 fps (1.1 ms) | 1992 of 1992 | gpu (calibrated earlier: cpu 9.10 ms, gpu 1.24 ms) | – |
| SM-A356E | twin | cpu | yes | 288 | 28 / 98 | 117 fps (3.5 ms) | 118 fps (0.3 ms) | 1 fps (0.7 ms) | 0 of 1357 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/twin.png (1080x2340, 79037 bytes) |
| SM-A356E | twin | gpu | yes | 319 | 30 / 67 | 119 fps (3.1 ms) | 115 fps (0.2 ms) | 1 fps (0.3 ms) | 1356 of 1356 | – | – |
| SM-A356E | twin | gpu-full | yes | 310 | 30 / 67 | 119 fps (3.6 ms) | 115 fps (0.2 ms) | 1 fps (0.4 ms) | 1354 of 1354 | – | – |
| SM-A356E | twin | auto-1 | yes | 293 | 30 / 89 | 117 fps (3.5 ms) | 118 fps (0.3 ms) | 1 fps (0.4 ms) | 0 of 1352 | cpu for now; the gpu is measured next launch (measured: cpu 5.73 ms; budget 8.33 ms) | – |
| SM-A356E | twin | auto-2 | yes | 374 | 30 / 67 | 119 fps (2.2 ms) | 116 fps (0.2 ms) | 1 fps (0.3 ms) | 1357 of 1357 | gpu (measured: cpu 5.73 ms, gpu 7.88 ms; budget 8.33 ms) | – |
| SM-A356E | twin | auto-3 | yes | 324 | 30 / 67 | 119 fps (2.4 ms) | 115 fps (0.2 ms) | 1 fps (0.3 ms) | 1358 of 1358 | gpu (calibrated earlier: cpu 5.73 ms, gpu 7.88 ms) | – |
| SM-A356E | vavlt | cpu | yes | 306 | 26 / 140 | 107 fps (0.4 ms) | 94 fps (0.3 ms) | 0 fps (0.3 ms) | 0 of 1178 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/vavlt.png (1080x2340, 163477 bytes) |
| SM-A356E | vavlt | gpu | yes | 314 | 28 / 70 | 115 fps (0.9 ms) | 108 fps (0.2 ms) | 0 fps (0.6 ms) | 1290 of 1290 | – | – |
| SM-A356E | vavlt | gpu-full | yes | 341 | 28 / 56 | 113 fps (0.9 ms) | 95 fps (0.2 ms) | 0 fps (0.2 ms) | 1221 of 1221 | – | – |
| SM-A356E | vavlt | auto-1 | yes | 303 | 27 / 168 | 105 fps (0.5 ms) | 94 fps (0.3 ms) | 0 fps (0.2 ms) | 0 of 1167 | cpu for now; the gpu is measured next launch (measured: cpu 0.29 ms; budget 8.33 ms) | – |
| SM-A356E | vavlt | auto-2 | yes | 319 | 28 / 70 | 115 fps (0.9 ms) | 109 fps (0.3 ms) | 0 fps (0.1 ms) | 1295 of 1295 | gpu (measured: cpu 0.29 ms, gpu 0.49 ms; budget 8.33 ms) | – |
| SM-A356E | vavlt | auto-3 | yes | 299 | 28 / 70 | 115 fps (0.9 ms) | 108 fps (0.2 ms) | 0 fps (0.3 ms) | 1291 of 1291 | gpu (calibrated earlier: cpu 0.29 ms, gpu 0.49 ms) | – |
| SM-A356E | u | cpu | yes | 330 | 30 / 287 | 28 fps (15.5 ms) | 10 fps (100.4 ms) | 10 fps (93.3 ms) | 0 of 355 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/u.png (1080x2340, 767087 bytes) |
| SM-A356E | u | gpu | yes | 303 | 32 / 70 | 87 fps (0.2 ms) | 70 fps (0.3 ms) | 72 fps (0.3 ms) | 1645 of 1645 | – | – |
| SM-A356E | u | gpu-full | yes | 316 | 32 / 70 | 78 fps (0.2 ms) | 59 fps (7.1 ms) | 75 fps (0.3 ms) | 1563 of 1563 | – | – |
| SM-A356E | u | auto-1 | yes | 310 | 31 / 252 | 27 fps (17.2 ms) | 9 fps (101.8 ms) | 11 fps (93.0 ms) | 0 of 349 | cpu for now; the gpu is measured next launch (measured: cpu 0.07 ms; budget 8.33 ms) | – |
| SM-A356E | u | auto-2 | yes | 313 | 32 / 70 | 85 fps (0.2 ms) | 67 fps (1.5 ms) | 73 fps (0.3 ms) | 1636 of 1636 | gpu (measured: cpu 0.07 ms, gpu 0.17 ms; budget 8.33 ms) | – |
| SM-A356E | u | auto-3 | yes | 335 | 32 / 70 | 87 fps (0.2 ms) | 68 fps (0.5 ms) | 73 fps (0.3 ms) | 1646 of 1646 | gpu (calibrated earlier: cpu 0.07 ms, gpu 0.17 ms) | – |
| SM-A356E | travelnn | cpu | yes | 296 | 28 / 134 | 117 fps (3.8 ms) | 115 fps (0.5 ms) | 2 fps (0.6 ms) | 0 of 1350 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/travelnn.png (1080x2340, 168345 bytes) |
| SM-A356E | travelnn | gpu | yes | 284 | 30 / 69 | 119 fps (4.2 ms) | 116 fps (0.3 ms) | 2 fps (0.4 ms) | 1368 of 1368 | – | – |
| SM-A356E | travelnn | gpu-full | yes | 292 | 30 / 68 | 119 fps (4.1 ms) | 117 fps (0.3 ms) | 2 fps (0.4 ms) | 1372 of 1372 | – | – |
| SM-A356E | travelnn | auto-1 | yes | 289 | 30 / 134 | 117 fps (3.9 ms) | 114 fps (0.5 ms) | 1 fps (0.6 ms) | 0 of 1341 | cpu for now; the gpu is measured next launch (measured: cpu 4.08 ms; budget 8.33 ms) | – |
| SM-A356E | travelnn | auto-2 | yes | 275 | 30 / 69 | 119 fps (3.4 ms) | 117 fps (0.3 ms) | 2 fps (0.4 ms) | 1373 of 1373 | gpu (measured: cpu 4.08 ms, gpu 7.87 ms; budget 8.33 ms) | – |
| SM-A356E | travelnn | auto-3 | yes | 308 | 30 / 70 | 119 fps (3.4 ms) | 117 fps (0.3 ms) | 2 fps (0.4 ms) | 1375 of 1375 | gpu (calibrated earlier: cpu 4.08 ms, gpu 7.87 ms) | – |
