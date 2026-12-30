## Every scenario

Frames a second are frames presented over the phase's length; in brackets, the median work of a frame.

| phone | app | path | finished | cold start (ms) | PSS at start / end (MB) | scroll | sheet | idle | GPU frames | chose | picture |
|---|---|---|---|---|---|---|---|---|---|---|---|
| SM-S918B | snapsearch | cpu | yes | 214 | 58 / 479 | 73 fps (10.9 ms) | 58 fps (2.3 ms) | 1 fps (1.6 ms) | 0 of 784 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/snapsearch.png (1080x2316, 316680 bytes) |
| SM-S918B | snapsearch | gpu | yes | 404 | 61 / 569 | 104 fps (4.8 ms) | 112 fps (2.3 ms) | 2 fps (3.3 ms) | 1197 of 1246 | – | – |
| SM-S918B | snapsearch | gpu-full | yes | 264 | 73 / 549 | 108 fps (5.0 ms) | 112 fps (2.0 ms) | 3 fps (2.6 ms) | 1248 of 1291 | – | – |
| SM-S918B | snapsearch | auto-1 | yes | 228 | 68 / 461 | 75 fps (10.2 ms) | 58 fps (2.5 ms) | 3 fps (3.2 ms) | 0 of 820 | cpu for now; the gpu is measured next launch (measured: cpu 12.72 ms; budget 8.33 ms) | – |
| SM-S918B | snapsearch | auto-2 | yes | 236 | 57 / 578 | 110 fps (4.9 ms) | 115 fps (1.8 ms) | 2 fps (2.6 ms) | 1263 of 1305 | gpu (measured: cpu 12.72 ms, gpu 8.26 ms; budget 8.33 ms) | – |
| SM-S918B | snapsearch | auto-3 | yes | 233 | 57 / 569 | 107 fps (4.9 ms) | 111 fps (2.3 ms) | 3 fps (3.1 ms) | 1222 of 1274 | gpu (calibrated earlier: cpu 12.72 ms, gpu 8.26 ms) | – |
| SM-S918B | upxcale | cpu | yes | 186 | 27 / 329 | 114 fps (6.9 ms) | 87 fps (0.1 ms) | 2 fps (0.2 ms) | 0 of 1218 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/upxcale.png (1080x2316, 554803 bytes) |
| SM-S918B | upxcale | gpu | yes | 207 | 29 / 436 | 119 fps (2.6 ms) | 62 fps (0.0 ms) | 1 fps (0.1 ms) | 1101 of 1146 | – | – |
| SM-S918B | upxcale | gpu-full | yes | 206 | 29 / 430 | 119 fps (2.6 ms) | 63 fps (0.0 ms) | 3 fps (0.1 ms) | 1120 of 1164 | – | – |
| SM-S918B | upxcale | auto-1 | yes | 184 | 28 / 324 | 115 fps (6.7 ms) | 88 fps (0.1 ms) | 3 fps (0.2 ms) | 0 of 1244 | cpu for now; the gpu is measured next launch (measured: cpu 4.01 ms; budget 8.33 ms) | – |
| SM-S918B | upxcale | auto-2 | yes | 200 | 29 / 427 | 119 fps (2.8 ms) | 62 fps (0.0 ms) | 3 fps (0.1 ms) | 1117 of 1160 | cpu (measured: cpu 4.01 ms, gpu 8.19 ms; budget 8.33 ms) | – |
| SM-S918B | upxcale | auto-3 | yes | 186 | 29 / 328 | 115 fps (6.8 ms) | 89 fps (0.1 ms) | 3 fps (0.2 ms) | 0 of 1246 | cpu (calibrated earlier: cpu 4.01 ms, gpu 8.19 ms) | – |
| SM-S918B | soma | cpu | yes | 177 | 43 / 163 | 74 fps (0.1 ms) | 49 fps (13.5 ms) | 11 fps (12.8 ms) | 0 of 862 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/soma.png (1080x2316, 580626 bytes) |
| SM-S918B | soma | gpu | yes | 204 | 48 / 256 | 79 fps (0.0 ms) | 59 fps (0.1 ms) | 1 fps (0.1 ms) | 837 of 840 | – | – |
| SM-S918B | soma | gpu-full | yes | 199 | 48 / 249 | 80 fps (0.0 ms) | 60 fps (0.1 ms) | 2 fps (0.2 ms) | 847 of 849 | – | – |
| SM-S918B | soma | auto-1 | yes | 188 | 48 / 176 | 75 fps (0.1 ms) | 55 fps (12.6 ms) | 2 fps (0.1 ms) | 0 of 791 | cpu for now; the gpu is measured next launch (measured: cpu 0.03 ms; budget 8.33 ms) | – |
| SM-S918B | soma | auto-2 | yes | 202 | 45 / 252 | 79 fps (0.0 ms) | 60 fps (0.1 ms) | 3 fps (0.1 ms) | 852 of 855 | cpu (measured: cpu 0.03 ms, gpu 0.03 ms; budget 8.33 ms) | – |
| SM-S918B | soma | auto-3 | yes | 201 | 46 / 163 | 75 fps (0.1 ms) | 52 fps (12.8 ms) | 4 fps (0.2 ms) | 0 of 806 | cpu (calibrated earlier: cpu 0.03 ms, gpu 0.03 ms) | – |
| SM-S918B | three | cpu | yes | 314 | 65 / 133 | 39 fps (8.8 ms) | 32 fps (19.3 ms) | 30 fps (19.5 ms) | 0 of 731 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/three.png (1080x2316, 1059590 bytes) |
| SM-S918B | three | gpu | yes | 267 | 61 / 79 | 58 fps (1.1 ms) | 60 fps (1.0 ms) | 69 fps (1.0 ms) | 1357 of 1357 | – | – |
| SM-S918B | three | gpu-full | yes | 281 | 62 / 82 | 58 fps (1.1 ms) | 60 fps (1.1 ms) | 69 fps (1.0 ms) | 1361 of 1361 | – | – |
| SM-S918B | three | auto-1 | yes | 252 | 63 / 120 | 40 fps (8.9 ms) | 44 fps (9.6 ms) | 45 fps (9.1 ms) | 0 of 922 | cpu for now; the gpu is measured next launch (measured: cpu 8.09 ms; budget 8.33 ms) | – |
| SM-S918B | three | auto-2 | yes | 269 | 63 / 83 | 60 fps (1.1 ms) | 60 fps (1.1 ms) | 69 fps (1.0 ms) | 1371 of 1371 | gpu (measured: cpu 8.09 ms, gpu 1.20 ms; budget 8.33 ms) | – |
| SM-S918B | three | auto-3 | yes | 279 | 64 / 88 | 59 fps (1.1 ms) | 59 fps (1.1 ms) | 68 fps (1.0 ms) | 1354 of 1354 | gpu (calibrated earlier: cpu 8.09 ms, gpu 1.20 ms) | – |
| SM-S918B | twin | cpu | yes | 168 | 23 / 98 | 118 fps (2.7 ms) | 120 fps (0.0 ms) | 4 fps (0.1 ms) | 0 of 1399 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/twin.png (1080x2316, 78551 bytes) |
| SM-S918B | twin | gpu | yes | 184 | 24 / 79 | 120 fps (0.9 ms) | 122 fps (0.0 ms) | 4 fps (0.1 ms) | 1419 of 1419 | – | – |
| SM-S918B | twin | gpu-full | yes | 190 | 26 / 74 | 120 fps (0.9 ms) | 122 fps (0.0 ms) | 1 fps (0.1 ms) | 1397 of 1397 | – | – |
| SM-S918B | twin | auto-1 | yes | 168 | 24 / 89 | 118 fps (2.7 ms) | 120 fps (0.1 ms) | 1 fps (0.1 ms) | 0 of 1374 | cpu for now; the gpu is measured next launch (measured: cpu 3.09 ms; budget 8.33 ms) | – |
| SM-S918B | twin | auto-2 | yes | 199 | 26 / 81 | 120 fps (0.9 ms) | 122 fps (0.0 ms) | 1 fps (0.1 ms) | 1392 of 1392 | cpu (measured: cpu 3.09 ms, gpu 8.12 ms; budget 8.33 ms) | – |
| SM-S918B | twin | auto-3 | yes | 175 | 26 / 91 | 118 fps (2.8 ms) | 120 fps (0.0 ms) | 2 fps (0.1 ms) | 0 of 1378 | cpu (calibrated earlier: cpu 3.09 ms, gpu 8.12 ms) | – |
| SM-S918B | vavlt | cpu | yes | 198 | 21 / 146 | 108 fps (0.2 ms) | 69 fps (0.1 ms) | 0 fps (0.1 ms) | 0 of 1087 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/vavlt.png (1080x2316, 195154 bytes) |
| SM-S918B | vavlt | gpu | yes | 202 | 23 / 104 | 122 fps (0.2 ms) | 120 fps (0.0 ms) | 0 fps (0.1 ms) | 1396 of 1396 | – | – |
| SM-S918B | vavlt | gpu-full | yes | 192 | 24 / 108 | 123 fps (0.2 ms) | 120 fps (0.0 ms) | 0 fps (0.1 ms) | 1398 of 1398 | – | – |
| SM-S918B | vavlt | auto-1 | yes | 197 | 22 / 134 | 109 fps (0.2 ms) | 103 fps (0.1 ms) | 0 fps (0.1 ms) | 0 of 1223 | cpu for now; the gpu is measured next launch (measured: cpu 0.22 ms; budget 8.33 ms) | – |
| SM-S918B | vavlt | auto-2 | yes | 196 | 22 / 106 | 122 fps (0.2 ms) | 120 fps (0.0 ms) | 0 fps (0.1 ms) | 1397 of 1397 | cpu (measured: cpu 0.21 ms, gpu 1.32 ms; budget 8.33 ms) | – |
| SM-S918B | vavlt | auto-3 | yes | 195 | 26 / 158 | 108 fps (0.2 ms) | 102 fps (0.1 ms) | 0 fps (0.2 ms) | 0 of 1219 | cpu (calibrated earlier: cpu 0.21 ms, gpu 1.32 ms) | – |
| SM-S918B | u | cpu | yes | 193 | 24 / 176 | 36 fps (25.8 ms) | 20 fps (48.2 ms) | 21 fps (47.1 ms) | 0 of 567 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/u.png (1080x2316, 668961 bytes) |
| SM-S918B | u | gpu | yes | 218 | 28 / 128 | 115 fps (0.1 ms) | 120 fps (0.1 ms) | 121 fps (0.1 ms) | 2546 of 2546 | – | – |
| SM-S918B | u | gpu-full | yes | 204 | 30 / 123 | 117 fps (0.1 ms) | 119 fps (0.1 ms) | 120 fps (0.1 ms) | 2550 of 2550 | – | – |
| SM-S918B | u | auto-1 | yes | 182 | 26 / 165 | 39 fps (18.7 ms) | 20 fps (47.7 ms) | 22 fps (47.2 ms) | 0 of 588 | cpu for now; the gpu is measured next launch (measured: cpu 0.04 ms; budget 8.33 ms) | – |
| SM-S918B | u | auto-2 | yes | 195 | 27 / 129 | 117 fps (0.1 ms) | 123 fps (0.1 ms) | 121 fps (0.1 ms) | 2573 of 2573 | cpu (measured: cpu 0.04 ms, gpu 0.05 ms; budget 8.33 ms) | – |
| SM-S918B | u | auto-3 | yes | 210 | 26 / 179 | 39 fps (18.8 ms) | 20 fps (47.9 ms) | 22 fps (47.1 ms) | 0 of 586 | cpu (calibrated earlier: cpu 0.04 ms, gpu 0.05 ms) | – |
| SM-S918B | travelnn | cpu | yes | 149 | 23 / 141 | 118 fps (2.7 ms) | 117 fps (0.1 ms) | 4 fps (0.1 ms) | 0 of 1389 | – | saved /storage/emulated/0/Android/data/dev.vieww.bundle/files/farm/travelnn.png (1080x2316, 168110 bytes) |
| SM-S918B | travelnn | gpu | yes | 179 | 25 / 100 | 120 fps (2.7 ms) | 119 fps (0.0 ms) | 5 fps (0.1 ms) | 1423 of 1423 | – | – |
| SM-S918B | travelnn | gpu-full | yes | 167 | 26 / 107 | 120 fps (2.7 ms) | 119 fps (0.0 ms) | 6 fps (0.1 ms) | 1432 of 1432 | – | – |
| SM-S918B | travelnn | auto-1 | yes | 164 | 25 / 137 | 118 fps (3.2 ms) | 118 fps (0.1 ms) | 6 fps (0.2 ms) | 0 of 1412 | cpu for now; the gpu is measured next launch (measured: cpu 5.33 ms; budget 8.33 ms) | – |
| SM-S918B | travelnn | auto-2 | yes | 176 | 26 / 104 | 120 fps (2.5 ms) | 119 fps (0.0 ms) | 4 fps (0.1 ms) | 1411 of 1411 | cpu (measured: cpu 5.33 ms, gpu 8.24 ms; budget 8.33 ms) | – |
| SM-S918B | travelnn | auto-3 | yes | 175 | 24 / 133 | 117 fps (3.2 ms) | 118 fps (0.1 ms) | 2 fps (0.2 ms) | 0 of 1370 | cpu (calibrated earlier: cpu 5.33 ms, gpu 8.24 ms) | – |
