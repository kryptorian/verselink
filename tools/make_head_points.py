"""Turn the Lee Perry-Smith head scan (CC BY 3.0, see web/vendor/head-LICENSE.txt) into the
point cloud used by web/holohead.js.

Usage: python3 tools/make_head_points.py LeePerrySmith.glb web/vendor/head-points.bin

Changes made to the scan: shoulders cut off below the neck, surface resampled into points,
a "detail" value per point (how sharply the surface bends: eyes, nose, lips, ears) and a
"jaw" weight per point (how much it moves when the mouth opens) and a "lip" value (lip outline).
Output: little-endian int16 records of 9 values: x, y, z, nx, ny, nz, detail, jaw, lip.
Positions are scaled so the head is about 2 units tall and centred; the others are 0..1 or -1..1
times 32767.
"""
import json, struct, sys
import numpy as np

COUNT = 36000          # points sampled evenly over the surface
NECK_Y = -1.35         # cut below here (scan units)
MOUTH_Y = 0.43         # mouth line at the front of the face (centre)
MOUTH_X = -0.07        # mouth centre and half width
MOUTH_W = 0.52
HINGE = (1.2, 0.2)     # jaw hinge (y, z), in front of the ear

def load(path):
    d = open(path, "rb").read()
    n = struct.unpack("<I", d[12:16])[0]
    j = json.loads(d[20:20 + n])
    b = d[20 + n + 8:]
    def acc(i, dt, w):
        a = j["accessors"][i]; v = j["bufferViews"][a["bufferView"]]
        o = v.get("byteOffset", 0) + a.get("byteOffset", 0)
        return np.frombuffer(b[o:o + a["count"] * w * np.dtype(dt).itemsize], dtype=dt).reshape(-1, w)
    prim = j["meshes"][0]["primitives"][0]
    return (acc(prim["attributes"]["POSITION"], np.float32, 3).astype(np.float64),
            acc(prim["attributes"]["NORMAL"], np.float32, 3).astype(np.float64),
            acc(prim["indices"], np.uint16, 1).reshape(-1, 3).astype(np.int64))

def main(src, out):
    P, N, T = load(src)
    # Weld vertices that sit at the same place (the scan splits them along texture seams),
    # so seams don't show up as false detail.
    _, weld = np.unique(np.round(P, 4), axis=0, return_inverse=True)
    weld = weld.reshape(-1)
    W = weld[T]
    # Smooth normal per welded vertex.
    fn = np.cross(P[T[:, 1]] - P[T[:, 0]], P[T[:, 2]] - P[T[:, 0]])
    wn = np.zeros((weld.max() + 1, 3))
    for k in range(3):
        np.add.at(wn, W[:, k], fn)
    wn /= np.maximum(np.linalg.norm(wn, axis=1), 1e-9)[:, None]
    # Detail: how far each vertex's normal is from its neighbours' average.
    acc = np.zeros_like(wn); cnt = np.zeros(len(wn))
    for k in range(3):
        for m in range(3):
            if k != m:
                np.add.at(acc, W[:, k], wn[W[:, m]]); np.add.at(cnt, W[:, k], 1)
    avg = acc / np.maximum(cnt, 1)[:, None]
    avg /= np.maximum(np.linalg.norm(avg, axis=1), 1e-9)[:, None]
    wdet = 1 - np.clip((wn * avg).sum(1), -1, 1)
    # Smooth it over neighbours a few times so skin texture (stubble, pores) fades and the
    # big shapes (eyes, nose, lips, ears) stay.
    for _ in range(3):
        sm = np.zeros(len(wdet)); sc = np.zeros(len(wdet))
        for k in range(3):
            for m in range(3):
                np.add.at(sm, W[:, k], wdet[W[:, m]]); np.add.at(sc, W[:, k], 1)
        wdet = sm / np.maximum(sc, 1)
    wdet = np.clip(wdet / np.percentile(wdet, 97), 0, 1)
    det = wdet[weld]
    N = wn[weld]
    # Keep triangles above the neck cut.
    keep = (P[T][:, :, 1].min(1) > NECK_Y)
    T = T[keep]
    a, b, c = P[T[:, 0]], P[T[:, 1]], P[T[:, 2]]
    area = np.linalg.norm(np.cross(b - a, c - a), axis=1) / 2
    rng = np.random.default_rng(7)
    def sample(n):
        tri = rng.choice(len(T), n, p=area / area.sum())
        u, v = rng.random(n), rng.random(n)
        flip = u + v > 1; u[flip], v[flip] = 1 - u[flip], 1 - v[flip]
        return T[tri], np.stack([1 - u - v, u, v], 1)
    idx, w = sample(COUNT * 3)
    pos = (P[idx] * w[:, :, None]).sum(1)
    # The scan has a closed mouth bag inside the head. Drop points no outside view can see:
    # a dense sample of the surface acts as a depth buffer from 80 directions around the head.
    di, dw = sample(1500000)
    dense = (P[di] * dw[:, :, None]).sum(1)
    seen = np.zeros(len(pos), bool)
    g = np.random.default_rng(3).normal(size=(80, 3)); g /= np.linalg.norm(g, axis=1)[:, None]
    span = np.abs(dense).max() * 1.05; R = 512; cell = 2 * span / R
    for d in g:
        a = np.cross(d, [0, 1, 0] if abs(d[1]) < 0.9 else [1, 0, 0]); a /= np.linalg.norm(a)
        b = np.cross(d, a)
        def bins(x):
            return (np.clip(((x @ a + span) / cell).astype(int), 0, R - 1) * R
                    + np.clip(((x @ b + span) / cell).astype(int), 0, R - 1))
        depth = np.full(R * R, -1e9)
        np.maximum.at(depth, bins(dense), dense @ d)
        seen |= pos @ d >= depth[bins(pos)] - 1.5 * cell
    keep_pts = np.flatnonzero(seen)[:COUNT]
    idx, w, pos = idx[keep_pts], w[keep_pts], pos[keep_pts]
    nor = (N[idx] * w[:, :, None]).sum(1)
    dd = (det[idx] * w).sum(1)
    nor /= np.maximum(np.linalg.norm(nor, axis=1), 1e-9)[:, None]
    # Normals must point outwards (the scan's winding gives inward ones).
    if ((pos - pos.mean(0)) * nor).sum(1).mean() < 0:
        nor = -nor
    # Jaw weight: below the line from the hinge to the mouth, towards the front, above the neck.
    y, z = pos[:, 1], pos[:, 2]
    hy, hz = HINGE
    x = pos[:, 0]
    mouth_y = MOUTH_Y - 0.06 * np.clip(((x - MOUTH_X) / MOUTH_W) ** 2, 0, 1.5)
    line_y = hy + (mouth_y - hy) * np.clip((z - hz) / (2.1 - hz), 0, 1.2)
    # A clean split between the lips (so the mouth opens), soft everywhere else (cheeks stretch).
    lips = np.clip((z - 1.75) / 0.3, 0, 1) * np.clip((MOUTH_W + 0.1 - np.abs(x - MOUTH_X)) / 0.2, 0, 1)
    width = 0.3 - 0.28 * lips
    below = np.clip((line_y - y) / width, 0, 1)
    front = np.clip((z - (hz - 0.6)) / 0.9, 0, 1)
    neck = np.clip((y - (-1.0)) / 0.45, 0, 1) + np.clip((z - 0.9) / 0.5, 0, 1)
    jaw = below * front * np.clip(neck, 0, 1)
    # Lip outline: points close to the mouth line at the front.
    lip = np.exp(-((y - mouth_y) / 0.09) ** 2) * lips
    # Centre and scale: about 2 units tall.
    lo, hi = pos.min(0), pos.max(0)
    centre = (lo + hi) / 2; centre[2] = 0
    s = 2.0 / (hi[1] - lo[1])
    pos = (pos - centre) * s
    q = lambda x, k: np.clip(np.round(x * k), -32767, 32767).astype("<i2")
    rec = np.stack([q(pos[:, 0], 16000), q(pos[:, 1], 16000), q(pos[:, 2], 16000),
                    q(nor[:, 0], 32767), q(nor[:, 1], 32767), q(nor[:, 2], 32767),
                    q(dd, 32767), q(jaw, 32767), q(lip, 32767)], 1)
    rec.tofile(out)
    print(f"{len(rec)} points, scale {s:.4f}, hinge {((hy - centre[1]) * s):.3f},{((hz) * s):.3f}")

if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
