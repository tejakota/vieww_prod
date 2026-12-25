// Which triangles of a mesh can be seen from outside.
//
//   visible IN OUT PIXELS_PER_METRE DIRECTIONS
//
// IN: int32 vertices, int32 triangles, float32 xyz per vertex, int32 abc per
// triangle. OUT: one byte per triangle, 1 when it is the nearest surface at
// some pixel of an orthographic view from one of DIRECTIONS directions spread
// evenly over the sphere.
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(int argc, char **argv) {
    if (argc < 5) return 2;
    FILE *f = fopen(argv[1], "rb");
    int nv, nt;
    if (!f || fread(&nv, 4, 1, f) != 1 || fread(&nt, 4, 1, f) != 1) return 3;
    float *p = malloc(sizeof(float) * 3 * nv);
    int *t = malloc(sizeof(int) * 3 * nt);
    if (fread(p, 12, nv, f) != (size_t)nv || fread(t, 12, nt, f) != (size_t)nt) return 3;
    fclose(f);
    float res = atof(argv[3]);
    int dirs = atoi(argv[4]);
    unsigned char *seen = calloc(nt, 1);
    float *sx = malloc(sizeof(float) * nv), *sy = malloc(sizeof(float) * nv), *sz = malloc(sizeof(float) * nv);
    float *depth = NULL;
    int *id = NULL;
    size_t cap = 0;
    for (int k = 0; k < dirs; k++) {
        // Fibonacci sphere.
        double z = 1.0 - 2.0 * (k + 0.5) / dirs, r = sqrt(1.0 - z * z), a = k * 2.399963229728653;
        double d[3] = {r * cos(a), z, r * sin(a)};
        double up[3] = {0, 1, 0};
        if (fabs(d[1]) > 0.95) { up[0] = 1; up[1] = 0; }
        double u[3] = {up[1] * d[2] - up[2] * d[1], up[2] * d[0] - up[0] * d[2], up[0] * d[1] - up[1] * d[0]};
        double ul = sqrt(u[0] * u[0] + u[1] * u[1] + u[2] * u[2]);
        for (int i = 0; i < 3; i++) u[i] /= ul;
        double v[3] = {d[1] * u[2] - d[2] * u[1], d[2] * u[0] - d[0] * u[2], d[0] * u[1] - d[1] * u[0]};
        float minx = 1e30f, miny = 1e30f, maxx = -1e30f, maxy = -1e30f;
        for (int i = 0; i < nv; i++) {
            const float *q = p + 3 * i;
            sx[i] = (float)(q[0] * u[0] + q[1] * u[1] + q[2] * u[2]) * res;
            sy[i] = (float)(q[0] * v[0] + q[1] * v[1] + q[2] * v[2]) * res;
            sz[i] = (float)(q[0] * d[0] + q[1] * d[1] + q[2] * d[2]);
            if (sx[i] < minx) minx = sx[i];
            if (sx[i] > maxx) maxx = sx[i];
            if (sy[i] < miny) miny = sy[i];
            if (sy[i] > maxy) maxy = sy[i];
        }
        int w = (int)(maxx - minx) + 3, h = (int)(maxy - miny) + 3;
        if ((size_t)w * h > cap) {
            cap = (size_t)w * h;
            depth = realloc(depth, sizeof(float) * cap);
            id = realloc(id, sizeof(int) * cap);
        }
        for (size_t i = 0; i < (size_t)w * h; i++) { depth[i] = 1e30f; id[i] = -1; }
        for (int i = 0; i < nt; i++) {
            int a0 = t[3 * i], b0 = t[3 * i + 1], c0 = t[3 * i + 2];
            float ax = sx[a0] - minx + 1, ay = sy[a0] - miny + 1, bx = sx[b0] - minx + 1, by = sy[b0] - miny + 1;
            float cx = sx[c0] - minx + 1, cy = sy[c0] - miny + 1;
            float area = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
            int x0 = (int)floorf(fminf(ax, fminf(bx, cx))), x1 = (int)ceilf(fmaxf(ax, fmaxf(bx, cx)));
            int y0 = (int)floorf(fminf(ay, fminf(by, cy))), y1 = (int)ceilf(fmaxf(ay, fmaxf(by, cy)));
            int hit = 0;
            if (fabsf(area) > 1e-12f) {
                for (int y = y0; y <= y1; y++) {
                    for (int x = x0; x <= x1; x++) {
                        float px = x + 0.5f, py = y + 0.5f;
                        float w0 = ((bx - px) * (cy - py) - (by - py) * (cx - px)) / area;
                        float w1 = ((cx - px) * (ay - py) - (cy - py) * (ax - px)) / area;
                        float w2 = 1 - w0 - w1;
                        if (w0 < 0 || w1 < 0 || w2 < 0) continue;
                        float zz = w0 * sz[a0] + w1 * sz[b0] + w2 * sz[c0];
                        size_t at = (size_t)y * w + x;
                        hit = 1;
                        if (zz < depth[at]) { depth[at] = zz; id[at] = i; }
                    }
                }
            }
            if (!hit) {
                // Smaller than a pixel: sample it at its middle.
                int x = (int)((ax + bx + cx) / 3), y = (int)((ay + by + cy) / 3);
                float zz = (sz[a0] + sz[b0] + sz[c0]) / 3;
                size_t at = (size_t)y * w + x;
                if (zz < depth[at]) { depth[at] = zz; id[at] = i; }
            }
        }
        for (size_t i = 0; i < (size_t)w * h; i++)
            if (id[i] >= 0) seen[id[i]] = 1;
    }
    f = fopen(argv[2], "wb");
    fwrite(seen, 1, nt, f);
    fclose(f);
    return 0;
}
