## Every scenario

Frames a second are frames presented over the phase's length; in brackets, the median work of a frame.

| phone | app | path | finished | cold start (ms) | PSS at start / end (MB) | scroll | sheet | idle | GPU frames | chose | picture |
|---|---|---|---|---|---|---|---|---|---|---|---|
| SM-A065M | snapsearch | cpu | yes | 1095 | 25 / 96 | 24 fps (35.9 ms) | 52 fps (6.8 ms) | 0 fps (8.1 ms) | 0 of 384 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/snapsearch.png (720x1600, 183384 bytes) |
| SM-A065M | snapsearch | gpu | yes | 2032 | 52 / 180 | 24 fps (28.8 ms) | 57 fps (6.8 ms) | 0 fps (6.7 ms) | 406 of 406 | – | – |
| SM-A065M | snapsearch | gpu-full | yes | 728 | 49 / 219 | 24 fps (33.3 ms) | 54 fps (7.2 ms) | 0 fps (6.6 ms) | 386 of 390 | – | – |
| SM-A065M | snapsearch | auto-1 | yes | 509 | 47 / 199 | 37 fps (22.9 ms) | 54 fps (7.2 ms) | 0 fps (3.8 ms) | 0 of 489 | cpu for now; the gpu is measured next launch (measured: cpu 25.36 ms; budget 16.67 ms) | – |
| SM-A065M | snapsearch | auto-2 | yes | 572 | 56 / 168 | 36 fps (23.5 ms) | 57 fps (7.5 ms) | 0 fps (7.7 ms) | 495 of 495 | cpu (measured: cpu 25.36 ms, gpu 22.20 ms; budget 16.67 ms) | – |
| SM-A065M | snapsearch | auto-3 | yes | 548 | 51 / 198 | 35 fps (23.4 ms) | 53 fps (7.2 ms) | 0 fps (3.8 ms) | 0 of 469 | cpu (calibrated earlier: cpu 25.36 ms, gpu 22.20 ms) | – |
| SM-A065M | upxcale | cpu | yes | 501 | 33 / 179 | 54 fps (15.2 ms) | 38 fps (0.6 ms) | 0 fps (0.3 ms) | 0 of 554 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/upxcale.png (720x1600, 416286 bytes) |
| SM-A065M | upxcale | gpu | yes | 506 | 37 / 94 | 55 fps (16.1 ms) | 51 fps (0.4 ms) | 0 fps (0.3 ms) | 610 of 610 | – | – |
| SM-A065M | upxcale | gpu-full | yes | 664 | 37 / 190 | 38 fps (21.7 ms) | 37 fps (0.4 ms) | 0 fps (0.2 ms) | 427 of 433 | – | – |
| SM-A065M | upxcale | auto-1 | yes | 523 | 36 / 180 | 54 fps (14.7 ms) | 39 fps (0.6 ms) | 0 fps (0.3 ms) | 0 of 559 | cpu for now; the gpu is measured next launch (measured: cpu 16.86 ms; budget 16.67 ms) | – |
| SM-A065M | upxcale | auto-2 | yes | 559 | 37 / 94 | 55 fps (16.4 ms) | 51 fps (0.4 ms) | 0 fps (0.2 ms) | 608 of 608 | cpu (measured: cpu 16.86 ms, gpu 17.30 ms; budget 16.67 ms) | – |
| SM-A065M | upxcale | auto-3 | yes | 528 | 36 / 182 | 54 fps (15.2 ms) | 39 fps (0.6 ms) | 0 fps (0.3 ms) | 0 of 553 | cpu (calibrated earlier: cpu 16.86 ms, gpu 17.30 ms) | – |
| SM-A065M | soma | cpu | yes | 575 | 49 / 128 | 36 fps (0.4 ms) | 14 fps (69.0 ms) | 25 fps (27.6 ms) | 0 of 572 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/soma.png (720x1600, 264897 bytes) |
| SM-A065M | soma | gpu | yes | 540 | 53 / 111 | 40 fps (0.3 ms) | 34 fps (17.1 ms) | 40 fps (17.1 ms) | 832 of 832 | – | – |
| SM-A065M | soma | gpu-full | yes | 606 | 52 / 145 | 38 fps (0.3 ms) | 19 fps (44.7 ms) | 40 fps (17.1 ms) | 746 of 749 | – | – |
| SM-A065M | soma | auto-1 | yes | 564 | 50 / 130 | 36 fps (0.5 ms) | 14 fps (69.9 ms) | 26 fps (26.9 ms) | 0 of 584 | cpu for now; the gpu is measured next launch (measured: cpu 0.46 ms; budget 16.67 ms) | – |
| SM-A065M | soma | auto-2 | yes | 612 | 53 / 111 | 40 fps (0.3 ms) | 34 fps (17.2 ms) | 40 fps (17.1 ms) | 832 of 832 | gpu (measured: cpu 0.46 ms, gpu 0.34 ms; budget 16.67 ms) | – |
| SM-A065M | soma | auto-3 | yes | 579 | 53 / 112 | 40 fps (0.3 ms) | 34 fps (17.1 ms) | 40 fps (17.1 ms) | 835 of 835 | gpu (calibrated earlier: cpu 0.46 ms, gpu 0.34 ms) | – |
| SM-A065M | three | cpu | yes | 863 | 64 / 98 | 28 fps (12.1 ms) | 34 fps (11.9 ms) | 36 fps (11.1 ms) | 0 of 699 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/three.png (720x1600, 480370 bytes) |
| SM-A065M | three | gpu | yes | 783 | 65 / 79 | 35 fps (4.2 ms) | 50 fps (2.8 ms) | 49 fps (2.9 ms) | 935 of 935 | – | – |
| SM-A065M | three | gpu-full | yes | 691 | 65 / 80 | 35 fps (3.4 ms) | 51 fps (2.7 ms) | 51 fps (2.6 ms) | 964 of 964 | – | – |
| SM-A065M | three | auto-1 | yes | 672 | 64 / 92 | 28 fps (11.3 ms) | 36 fps (11.5 ms) | 36 fps (11.6 ms) | 0 of 705 | cpu for now; the gpu is measured next launch (measured: cpu 10.24 ms; budget 16.67 ms) | – |
| SM-A065M | three | auto-2 | yes | 695 | 65 / 80 | 36 fps (4.0 ms) | 50 fps (2.8 ms) | 49 fps (2.8 ms) | 944 of 944 | gpu (measured: cpu 10.24 ms, gpu 4.36 ms; budget 16.67 ms) | – |
| SM-A065M | three | auto-3 | yes | 691 | 65 / 80 | 36 fps (4.0 ms) | 50 fps (2.9 ms) | 49 fps (2.8 ms) | 950 of 950 | gpu (calibrated earlier: cpu 10.24 ms, gpu 4.36 ms) | – |
| SM-A065M | twin | cpu | yes | 432 | 28 / 64 | 56 fps (6.2 ms) | 59 fps (0.4 ms) | 59 fps (0.4 ms) | 0 of 1254 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/twin.png (720x1600, 55050 bytes) |
| SM-A065M | twin | gpu | yes | 480 | 32 / 59 | 57 fps (11.4 ms) | 60 fps (0.4 ms) | 59 fps (0.3 ms) | 1255 of 1255 | – | – |
| SM-A065M | twin | gpu-full | yes | 490 | 32 / 61 | 55 fps (14.7 ms) | 60 fps (0.3 ms) | 59 fps (0.3 ms) | 1240 of 1240 | – | – |
| SM-A065M | twin | auto-1 | yes | 427 | 32 / 63 | 56 fps (6.1 ms) | 59 fps (0.4 ms) | 59 fps (0.4 ms) | 0 of 1252 | cpu for now; the gpu is measured next launch (measured: cpu 13.65 ms; budget 16.67 ms) | – |
| SM-A065M | twin | auto-2 | yes | 418 | 33 / 61 | 56 fps (11.7 ms) | 60 fps (0.3 ms) | 59 fps (0.3 ms) | 1252 of 1252 | cpu (measured: cpu 13.66 ms, gpu 17.22 ms; budget 16.67 ms) | – |
| SM-A065M | twin | auto-3 | yes | 447 | 32 / 63 | 56 fps (6.3 ms) | 59 fps (0.4 ms) | 59 fps (0.4 ms) | 0 of 1251 | cpu (calibrated earlier: cpu 13.66 ms, gpu 17.22 ms) | – |
| SM-A065M | vavlt | cpu | yes | 490 | 26 / 109 | 54 fps (1.3 ms) | 48 fps (0.6 ms) | 0 fps (0.3 ms) | 0 of 598 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/vavlt.png (720x1600, 148634 bytes) |
| SM-A065M | vavlt | gpu | yes | 436 | 30 / 112 | 60 fps (1.3 ms) | 57 fps (0.5 ms) | 0 fps (0.2 ms) | 675 of 676 | – | – |
| SM-A065M | vavlt | gpu-full | yes | 521 | 31 / 121 | 58 fps (1.3 ms) | 55 fps (0.5 ms) | 0 fps (0.2 ms) | 647 of 648 | – | – |
| SM-A065M | vavlt | auto-1 | yes | 490 | 30 / 113 | 54 fps (1.4 ms) | 49 fps (0.6 ms) | 0 fps (0.4 ms) | 0 of 598 | cpu for now; the gpu is measured next launch (measured: cpu 1.35 ms; budget 16.67 ms) | – |
| SM-A065M | vavlt | auto-2 | yes | 425 | 30 / 81 | 60 fps (1.3 ms) | 56 fps (0.5 ms) | 0 fps (0.4 ms) | 671 of 671 | cpu (measured: cpu 1.35 ms, gpu 1.25 ms; budget 16.67 ms) | – |
| SM-A065M | vavlt | auto-3 | yes | 505 | 30 / 110 | 54 fps (1.3 ms) | 48 fps (0.6 ms) | 0 fps (0.4 ms) | 0 of 594 | cpu (calibrated earlier: cpu 1.35 ms, gpu 1.25 ms) | – |
