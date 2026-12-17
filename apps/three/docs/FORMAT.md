# `.3` version 2

One post's 3D media in one file. The source of truth is the module
documentation in `crates/three-format/src/lib.rs`.

```text
magic   "3D3\x02"           4 bytes
count   u32 LE              number of sections
section × count:
  tag   4 ASCII bytes
  len   u64 LE
  crc   u32 LE              CRC-32 (IEEE) of the body
  body  len bytes
```

| tag | required | body |
|---|---|---|
| `META` | yes | UTF-8 `key=value`: capture mode, depth source (`synthetic-test` says so for good), frames fused, coverage, voxel size, home view |
| `MESH` | yes | zstd: the indexed mesh (f32 positions, i16×3 normals, u16×2 atlas coordinates per corner) |
| `ATLS` | yes | the texture atlas, JPEG |
| `POST` | yes | a still for grids and notifications, JPEG |
| `LOOP` | no | the moment: its camera pose and intrinsics, frames (JPEG), and the model's depth from that view (u16 mm, zstd) |
| `ENVM` + `ENVA` | no, but always together | the surroundings: an open mesh in the same model space and its atlas, encoded like `MESH` / `ATLS` |

Writing is deterministic. Reading rejects bad magic, an unknown version, a
CRC mismatch, truncation, data that decodes to the wrong size, and one of
`ENVM` / `ENVA` without the other. A reader skips sections it doesn't know.

Typical sizes: 4–5 MB for a fast-settings capture (30 000 triangles, 2048²
atlas), 7.4 MB for full quality (60 000 triangles, 4096² atlas, 40 000
triangles of surroundings).
