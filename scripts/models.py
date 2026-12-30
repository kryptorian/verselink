#!/usr/bin/env python3
"""Builds the solid model of the space map (web/trip/models/*.bin): a broken ship.
Our own shapes, made here from numbers; nothing is taken from the game. Needs numpy, trimesh and embreex.

    python3 scripts/models.py web/trip/models

A file: "VLM1", vertex count, index count (u32), then per vertex x, y, z (i16, 30000 = 1), material (u8), soot (u8),
u, v (i16, 100 = one unit of the model), normal (i8 x 3), light from around (u8); then the indices (u16)."""
import sys
import numpy as np

HULL, DARK, PAINT, BURNT = 0, 1, 2, 4
TAU = 2 * np.pi


class Mesh:
    def __init__(self, seed):
        self.v, self.n, self.uv, self.m, self.s, self.f = [], [], [], [], [], []
        self.count, self.rnd = 0, np.random.default_rng(seed)
        self.at = [np.eye(4)]

    def add(self, v, n, uv, f, mat, soot=0.0):
        v, n, uv, f = np.asarray(v, float), np.asarray(n, float), np.asarray(uv, float), np.asarray(f, int)
        t = self.at[-1]
        self.v.append(v @ t[:3, :3].T + t[:3, 3])
        n = n @ t[:3, :3].T
        self.n.append(n / np.maximum(1e-9, np.linalg.norm(n, axis=1, keepdims=True)))
        self.uv.append(uv); self.m.append(np.full(len(v), mat)); self.s.append(np.broadcast_to(soot, len(v)).astype(float))
        self.f.append(f + self.count); self.count += len(v)

    def push(self, t): self.at.append(self.at[-1] @ t)
    def pop(self): self.at.pop()

    def quad(self, a, b, c, d, mat, size=6.0, soot=0.0):
        """A flat face, cut finely enough for soft shadows in the corners."""
        a, b, c, d = map(np.asarray, (a, b, c, d))
        lu, lv = np.linalg.norm(b - a), np.linalg.norm(d - a)
        nu, nv = max(1, int(np.ceil(lu / size))), max(1, int(np.ceil(lv / size)))
        u, v = np.meshgrid(np.linspace(0, 1, nu + 1), np.linspace(0, 1, nv + 1))
        u, v = u.ravel()[:, None], v.ravel()[:, None]
        p = (a * (1 - u) + b * u) * (1 - v) + (d * (1 - u) + c * u) * v
        n = np.cross(b - a, d - a)
        off = self.rnd.random(2) * 40
        i = (np.arange(nu)[None, :] + np.arange(nv)[:, None] * (nu + 1)).ravel()
        f = np.concatenate([np.stack([i, i + 1, i + nu + 2], 1), np.stack([i, i + nu + 2, i + nu + 1], 1)])
        self.add(p, np.broadcast_to(n, p.shape), np.concatenate([u * lu, v * lv], 1) + off, f, mat, soot)

    def box(self, x, y, z, w, d, h, mat, size=6.0, side=None, bevel=0.0, soot=0.0):
        """`side`: another material for the walls; `bevel`: cut edges."""
        side = mat if side is None else side
        X, Y, Z = w / 2, d / 2, h / 2
        b = min(bevel, X * .6, Y * .6, Z * .6)
        o = np.array([x, y, z])
        for ax in range(3):
            for s in (-1, 1):
                e = [X, Y, Z]; i, j = [(1, 2), (2, 0), (0, 1)][ax]
                c = np.zeros((4, 3)); c[:, ax] = s * e[ax]
                for k, (p, q) in enumerate([(-1, -1), (1, -1), (1, 1), (-1, 1)]):
                    c[k, i], c[k, j] = p * (e[i] - b), q * (e[j] - b)
                if s < 0: c = c[::-1]
                if ax < 2 and s < 0: c = np.roll(c, 1, 0)
                self.quad(*(c + o), mat if ax == 2 else side, size, soot)
        if b:
            for ax in range(3):
                i, j = (ax + 1) % 3, (ax + 2) % 3; e = [X, Y, Z]
                for p in (-1, 1):
                    for q in (-1, 1):
                        a = np.zeros((4, 3)); a[:, i], a[:, j] = [p * e[i], p * (e[i] - b), p * (e[i] - b), p * e[i]], [q * (e[j] - b), q * e[j], q * e[j], q * (e[j] - b)]
                        a[:, ax] = [-(e[ax] - b), -(e[ax] - b), e[ax] - b, e[ax] - b]
                        self.quad(*((a if p * q > 0 else a[::-1]) + o), mat, size, soot)

            for p in (-1, 1):  # the corners
                for q in (-1, 1):
                    for r in (-1, 1):
                        c = np.array([[p * X, q * (Y - b), r * (Z - b)], [p * (X - b), q * Y, r * (Z - b)], [p * (X - b), q * (Y - b), r * Z]])
                        c = (c if p * q * r > 0 else c[::-1]) + o; n = np.cross(c[1] - c[0], c[2] - c[0])
                        self.add(c, [n] * 3, c[:, :2], [[0, 1, 2]], mat, soot)

    def lathe(self, prof, n, mat, x=0, y=0, smooth=True, mats=None, cap=True):
        """Turned around the third axis: `prof` is [(radius, height)…] from below."""
        for k in range(1, len(prof)):
            (r0, z0), (r1, z1) = prof[k - 1], prof[k]
            if abs(r0 - r1) + abs(z0 - z1) < 1e-6: continue
            cuts = max(1, int(np.ceil(np.hypot(r1 - r0, z1 - z0) / 6)))
            t = np.linspace(0, 1, cuts + 1)
            a = np.linspace(0, TAU, n + 1)
            A, T = np.meshgrid(a, t); A, T = A.ravel(), T.ravel()
            r, z = r0 + (r1 - r0) * T, z0 + (z1 - z0) * T
            nz, nr = -(r1 - r0), (z1 - z0)
            rr = max(r0, r1)
            i = (np.arange(n)[None, :] + np.arange(cuts)[:, None] * (n + 1)).ravel()
            f = np.concatenate([np.stack([i, i + 1, i + n + 2], 1), np.stack([i, i + n + 2, i + n + 1], 1)])
            self.add(np.stack([x + np.cos(A) * r, y + np.sin(A) * r, z], 1), np.stack([np.cos(A) * nr, np.sin(A) * nr, np.full_like(A, nz)], 1),
                     np.stack([A * rr, T * np.hypot(r1 - r0, z1 - z0) + k * 7], 1), f, mats[k - 1] if mats else mat)

    def rod(self, a, b, r, mat, n=6, soot=0.0):
        a, b = np.asarray(a, float), np.asarray(b, float); d = b - a; l = np.linalg.norm(d)
        if l < 1e-6: return
        d /= l; u = np.cross(d, [0, 0, 1] if abs(d[2]) < .9 else [1, 0, 0]); u /= np.linalg.norm(u); w = np.cross(d, u)
        A = np.linspace(0, TAU, n + 1); ring = np.outer(np.cos(A), u) + np.outer(np.sin(A), w)
        i = np.arange(n)
        self.add(np.concatenate([a + ring * r, b + ring * r]), np.concatenate([ring, ring]), np.concatenate([np.stack([A * r, 0 * A], 1), np.stack([A * r, 0 * A + l], 1)]),
                 np.concatenate([np.stack([i, i + 1, i + n + 2], 1), np.stack([i, i + n + 2, i + n + 1], 1)]), mat, soot)

    def truss(self, a, b, w, mat=DARK, r=.35, step=None, soot=0.0):
        """Four rails with crossed struts."""
        a, b = np.asarray(a, float), np.asarray(b, float); d = b - a; l = np.linalg.norm(d); d /= l
        u = np.cross(d, [0, 0, 1] if abs(d[2]) < .9 else [1, 0, 0]); u /= np.linalg.norm(u); v = np.cross(d, u)
        c = [(u * p + v * q) * w / 2 for p, q in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
        for o in c: self.rod(a + o, b + o, r, mat, 5, soot)
        k = max(1, int(round(l / (step or w * 1.2))))
        for i in range(k):
            p, q = a + d * l * i / k, a + d * l * (i + 1) / k
            for j in range(4): self.rod(p + c[j], (q if i % 2 else p) + c[(j + 1) % 4], r * .6, mat, 4, soot); self.rod(p + c[(j + i) % 4], q + c[(j + i + 1) % 4], r * .6, mat, 4, soot)

    def clutter(self, x, y, z, w, d, n, tall=1.2, mats=(DARK, HULL, DARK, PAINT), size=(.4, 2.2)):
        """Small boxes, pipes and tanks on a roof."""
        R = self.rnd
        for _ in range(n):
            a, b, h = R.uniform(*size), R.uniform(*size), R.uniform(.15, 1) ** 1.6 * tall
            px, py = x + R.uniform(-1, 1) * max(0, w - a) / 2, y + R.uniform(-1, 1) * max(0, d - b) / 2
            if R.random() < .2: self.rod([px - a, py, z + .15], [px + a, py, z + .15], .13 + .12 * R.random(), DARK, 6)
            else: self.box(px, py, z + h / 2, a, b, h, mats[R.integers(len(mats))], 9)


def shift(x, y, z): t = np.eye(4); t[:3, 3] = x, y, z; return t
def turned(a, ax):
    t = np.eye(4); i, j = (ax + 1) % 3, (ax + 2) % 3
    t[i, i] = t[j, j] = np.cos(a); t[i, j], t[j, i] = -np.sin(a), np.sin(a)
    return t


def wreck(m):
    """A freighter torn in two behind its bridge, with ribs, decks and pipes in the open and plates drifting around it."""
    R = m.rnd
    pz = np.random.default_rng(5).random((32, 32, 32))
    def noise(x, y, z, f):
        p = np.stack([np.asarray(x), np.asarray(y), np.asarray(z)], -1) * f + 100; i = np.floor(p).astype(int); t = p - i; t = t * t * (3 - 2 * t); o = 0
        for a in (0, 1):
            for b in (0, 1):
                for c in (0, 1): o = o + pz[(i[..., 0] + a) % 32, (i[..., 1] + b) % 32, (i[..., 2] + c) % 32] * (t[..., 0] if a else 1 - t[..., 0]) * (t[..., 1] if b else 1 - t[..., 1]) * (t[..., 2] if c else 1 - t[..., 2])
        return o
    def section(x, prof):
        """Half width, half height above, below, and how boxy, at x."""
        k = np.array(prof, float); return [np.interp(x, k[:, 0], k[:, i]) for i in range(1, 5)]
    def skin(prof, x0, x1, torn, holes, step=1.3, around=64):
        """The hull between x0 and x1. `torn`: where it broke (x); `holes`: [(x, angle, size)…]."""
        nx = int(abs(x1 - x0) / step); X = np.linspace(x0, x1, nx + 1); A = np.linspace(0, TAU, around + 1)
        XX, AA = np.meshgrid(X, A, indexing="ij"); w, up, dn, sq = section(XX, prof)
        ca, sa = np.cos(AA), np.sin(AA); e = 2 / sq
        def place(thin):
            y = np.sign(ca) * np.abs(ca) ** e * (w - thin); z = np.sign(sa) * np.abs(sa) ** e * (np.where(sa > 0, up, dn) - thin); return y, z
        # Whole plates are gone where it broke and around the holes: plates of 4 by 4 cells.
        pi, pj = np.meshgrid(np.arange(nx) // 4, np.arange(around) // 4, indexing="ij"); cx, ca2 = X[0] + (pi * 4 + 2) * (X[1] - X[0]), (pj * 4 + 2) / around * TAU
        rough = noise(pi * 1.0, pj * 1.0, pi * 0 + 3.3, .83); ii, jj = np.meshgrid(np.arange(nx) * .5, np.arange(around) * .5, indexing="ij"); ragged = noise(ii, jj, 0 * ii + 7.7, .9)
        gone = np.abs(cx - torn) < 2 + 9 * rough ** 1.4 + 3 * ragged
        for hx, ha, hs in holes: gone |= np.hypot(cx - hx, np.abs(np.angle(np.exp(1j * (ca2 - ha)))) * 8) < hs * (.55 + .7 * rough) + 1.4 * ragged
        gone |= rough > .9
        near = np.exp(-np.abs(XX - torn) / 7.0)
        for hx, ha, hs in holes: near = np.maximum(near, np.exp(-np.maximum(0, np.hypot(XX - hx, np.abs(np.angle(np.exp(1j * (AA - ha)))) * 8) - hs) / 3.0))
        soot = np.clip(near * (.5 + .9 * noise(XX, ca * 9, sa * 9, .35)), 0, 1)
        dent = (noise(XX, ca * 8, sa * 8, .22) - .5) * (.5 + 2.4 * near)
        for inner in (False, True):
            y, z = place(.55 if inner else 0.0); y, z = y + ca * dent, z + sa * dent
            P = np.stack([XX + dent * .5, y, z], -1); du = np.gradient(P, axis=0); dv = np.gradient(P, axis=1); N = np.cross(du, dv)
            if (N[..., 1] * ca + N[..., 2] * sa).mean() < 0: N = -N
            idx = np.arange((nx + 1) * (around + 1)).reshape(nx + 1, around + 1); q = ~gone
            a, b, c, d = idx[:-1, :-1][q], idx[1:, :-1][q], idx[1:, 1:][q], idx[:-1, 1:][q]
            f = np.concatenate([np.stack([a, b, c], 1), np.stack([a, c, d], 1)])
            n0 = np.cross(P.reshape(-1, 3)[f[:, 1]] - P.reshape(-1, 3)[f[:, 0]], P.reshape(-1, 3)[f[:, 2]] - P.reshape(-1, 3)[f[:, 0]])
            if inner: N = -N
            flip = (n0 * N.reshape(-1, 3)[f[:, 0]]).sum(1) < 0; f[flip] = f[flip][:, ::-1]
            used = np.unique(f); back = np.zeros(idx.size, int); back[used] = np.arange(len(used))
            uv = np.stack([XX, AA / TAU * 60], -1).reshape(-1, 2)
            m.add(P.reshape(-1, 3)[used], N.reshape(-1, 3)[used], uv[used], back[f], BURNT if inner else HULL, np.clip(soot + (.35 if inner else 0), 0, 1).ravel()[used])
        # Ribs and rails under the skin.
        for x in np.arange(min(x0, x1) + 1.5, max(x0, x1), 3.3):
            if abs(x - torn) < 1.2: continue
            w, up, dn, sq = section(x, prof); a = np.linspace(0, TAU, 33); far = abs(x - torn) < 9
            y = np.sign(np.cos(a)) * np.abs(np.cos(a)) ** (2 / sq) * (w - .95); z = np.sign(np.sin(a)) * np.abs(np.sin(a)) ** (2 / sq) * (np.where(np.sin(a) > 0, up, dn) - .95)
            for i in range(32):
                if far and R.random() < .22: continue
                j = R.normal(0, .12 if far else 0, 6); m.rod([x + j[0], y[i] + j[1], z[i] + j[2]], [x + j[3], y[i + 1] + j[4], z[i + 1] + j[5]], .24, BURNT if far else DARK, 5, .7 if far else .2)
        s = np.sign(torn - (x0 + x1) / 2)
        for a in np.linspace(0, TAU, 14, endpoint=False):
            end = torn + s * R.uniform(-1, 4.5); pts = []
            for x in np.linspace(torn - s * 16, end, 7):
                w, up, dn, sq = section(x, prof); over = max(0, s * (x - torn)); pts.append([x, np.sign(np.cos(a)) * abs(np.cos(a)) ** (2 / sq) * (w - 1) + R.normal(0, .12 + over * .3), np.sign(np.sin(a)) * abs(np.sin(a)) ** (2 / sq) * ((up if np.sin(a) > 0 else dn) - 1) + R.normal(0, .12 + over * .3)])
            for p, q in zip(pts, pts[1:]): m.rod(p, q, .2, BURNT, 5, .8)
        # Decks, walls and machines inside, seen through the break.
        for z in (-2.4, 1.6):
            for k in range(9):
                x = torn - s * (1.5 + k * 3.1); w, up, dn, sq = section(x, prof)
                for q in range(-2, 3):
                    if R.random() < (.35 if k < 2 else .1): continue
                    m.push(shift(x, q * w * .34, z) @ turned(R.normal(0, .16 if k < 2 else .01), 1) @ turned(R.normal(0, .14 if k < 2 else .01), 0)); m.box(0, 0, 0, 3.0, w * .33, .22, BURNT, 2, soot=max(.2, .85 - k * .1)); m.pop()
        for _ in range(60):
            x = torn - s * R.uniform(2, 24); w, up, dn, sq = section(x, prof); z = R.choice([-2.2, 1.8, -dn + 1.2]); h = R.uniform(.4, 2.2)
            m.box(x, R.uniform(-.72, .72) * w, z + h / 2, R.uniform(.5, 2.4), R.uniform(.5, 2.2), h, (DARK, BURNT, PAINT, DARK)[R.integers(4)], 4, bevel=.1, soot=R.uniform(.3, .9))
        for _ in range(26):
            y, z = R.uniform(-.7, .7) * section(torn, prof)[0], R.uniform(-.7, .75) * section(torn, prof)[1]; p = np.array([torn - s * R.uniform(5, 18), y, z]); r = R.uniform(.06, .2)
            for _ in range(6): q = p + [s * R.uniform(1.6, 4), R.normal(0, .5), R.normal(0, .45)]; m.rod(p, q, r, DARK, 5, .7); p = q
    body = [(-46, 8.5, 6.5, 6, 3.4), (-34, 11.5, 8.4, 7, 4), (-12, 12, 8, 7.4, 4.6), (6, 11, 7.6, 7, 4.2), (18, 9.6, 8.6, 6, 3.4), (30, 6.5, 6.2, 4.6, 2.8), (40, 3.2, 2.8, 2.6, 2.3), (44, .9, .8, .8, 2)]
    # ---- the stern
    m.push(shift(-6, 0, 0) @ turned(.1, 2) @ turned(-.08, 1))
    skin(body, -46, 2, 2, [(-22, 1.2, 4.2), (-32, 4.4, 3), (-12, 2.9, 2.6)])
    for y in (-5.2, 0, 5.2):  # engines
        m.push(shift(-46, y, 0 if y else .8) @ turned(-np.pi / 2, 1)); m.lathe([(2.4, -3), (2.7, 0), (2.4, 2), (1.8, 3), (2.3, 6), (2.9, 8.4), (2.7, 8.4), (2.0, 6), (1.3, 3.4), (0, 3.2)], 28, DARK, mats=[HULL, DARK, DARK, DARK, DARK, DARK, BURNT, BURNT, BURNT]); m.pop()
    m.box(-46, 0, 0, 1.2, 15, 10, DARK, 3, bevel=.4)
    for s in (-1, 1):  # nacelles on stubs; one is half gone
        n = 26 if s > 0 else 14
        m.box(-27, s * 14, -1, 10, 8, 1.7, HULL, 2, bevel=.3, soot=.15 if s > 0 else .6); m.push(shift(-39, s * 20, -1) @ turned(np.pi / 2, 1))
        m.lathe([(1.9, -5), (2.7, -4), (2.5, 0), (3.9, 2), (4.2, 8), (4.2, n - 6), (3.6, n)], 30, HULL, mats=[DARK, DARK, DARK, HULL, HULL, HULL if s > 0 else BURNT]); m.lathe([(0, -3), (1.6, -3.4), (1.9, -5)], 24, BURNT)
        if s < 0:
            for i in range(20): a = i / 20 * TAU; m.rod([np.cos(a) * 3.6, np.sin(a) * 3.6, n - 1], [np.cos(a) * (3.3 + R.uniform(-1, .8)), np.sin(a) * (3.3 + R.uniform(-1, .8)), n + R.uniform(1, 6)], .16, BURNT, 4, .9)
            m.lathe([(2.2, n - 4), (2.2, n + 3), (0, n + 3.2)], 18, DARK)
        else: m.lathe([(3.6, n), (1.4, n + 3.5), (0, n + 3.6)], 30, DARK)
        m.pop()
    m.clutter(-30, 0, 8.0, 18, 8, 34, 1.5); m.clutter(-10, 0, 7.6, 10, 8, 16, 1.1)
    m.box(-36, 0, 10, 9, 1.0, 8, HULL, 2, bevel=.25, soot=.3); m.box(-24, 0, 9, 5, 6, 2.2, HULL, 3, bevel=.5, soot=.2)
    m.pop()
    # ---- the bow, drifted off and turned
    m.push(shift(9, 4.5, 3.5) @ turned(-.34, 2) @ turned(.2, 1) @ turned(.45, 0))
    skin(body, 6, 44, 6, [(24, 5.0, 2.8), (17, .5, 2.2)])
    m.box(26, 0, 6.6, 7, 6, 2.6, DARK, 2, bevel=.8, soot=.3); m.box(28.6, 0, 6.9, 2.2, 5.4, 1.2, DARK, bevel=.3); m.clutter(18, 0, 8.2, 8, 7, 16, 1.1)
    for s in (-1, 1): m.box(20, s * 9.4, 0, 9, 1.1, 2.2, PAINT, 2, bevel=.3, soot=.3)
    m.pop()
    # ---- what drifts around it
    for i in range(90):
        d = R.uniform(6, 52) ; a = R.uniform(0, TAU); at = [R.normal(0, 16) + 2, np.cos(a) * d * .75, np.sin(a) * d * .5]; s = R.uniform(.3, 1) ** 2 * 3.4 + .25
        m.push(shift(*at) @ turned(R.uniform(0, 6), 0) @ turned(R.uniform(0, 6), 1) @ turned(R.uniform(0, 6), 2)); k = i % 5
        if k < 3:  # a bent plate with a torn edge
            n = 6; g = np.linspace(-1, 1, n + 1); U, V = np.meshgrid(g, g, indexing="ij"); bend = R.uniform(-.5, .5); j = R.normal(0, .07, U.shape + (2,)); edge = (np.abs(U) == 1) | (np.abs(V) == 1)
            P = np.stack([(U + j[..., 0] * (1 + 2 * edge)) * s, (V + j[..., 1] * (1 + 2 * edge)) * s * .7, bend * s * U * U + R.normal(0, .02 * s, U.shape)], -1); keep = R.random((n, n)) > .12 * edge[1:, 1:]
            I = np.arange((n + 1) ** 2).reshape(n + 1, n + 1); a, b, c, d2 = I[:-1, :-1][keep], I[1:, :-1][keep], I[1:, 1:][keep], I[:-1, 1:][keep]; f = np.concatenate([np.stack([a, b, c], 1), np.stack([a, c, d2], 1)])
            nn = np.cross(np.gradient(P, axis=0), np.gradient(P, axis=1)).reshape(-1, 3); uv = P[..., :2].reshape(-1, 2) + R.random(2) * 30; so = np.clip(R.uniform(.1, .7) + .5 * edge.ravel(), 0, 1); th = .08 * s
            nn /= np.linalg.norm(nn, axis=1, keepdims=True); m.add(P.reshape(-1, 3) + nn * th, nn, uv, f, HULL if k else PAINT, so); m.add(P.reshape(-1, 3) - nn * th, -nn, uv, f[:, ::-1], BURNT, so)
        elif k == 3: m.truss([-s * 1.6, 0, 0], [s * 1.6, 0, 0], .5 * s ** .5, BURNT, .07 * s ** .5, soot=.6)
        else: m.box(0, 0, 0, s, s * .7, s * .5, (DARK, HULL, PAINT)[R.integers(3)], 3, bevel=.12, soot=R.uniform(.2, .8))
        m.pop()


def save(m, path):
    import trimesh
    from trimesh.ray.ray_pyembree import RayMeshIntersector
    v, n, uv, mat, soot, f = (np.concatenate(x) for x in (m.v, m.n, m.uv, m.m, m.s, m.f))
    size = np.linalg.norm(v, axis=1).max(); v = v / size
    # Drop flat triangles.
    a = np.linalg.norm(np.cross(v[f[:, 1]] - v[f[:, 0]], v[f[:, 2]] - v[f[:, 0]]), axis=1); f = f[a > 1e-9]
    ray = RayMeshIntersector(trimesh.Trimesh(v, f, process=False)); rnd = np.random.default_rng(1); light = np.zeros(len(v)); K = 96
    for _ in range(K):
        d = rnd.normal(size=v.shape); d /= np.linalg.norm(d, axis=1, keepdims=True); d = d + n * 1.001; d /= np.linalg.norm(d, axis=1, keepdims=True)
        i, p = hit(ray, v + n * 6e-4, d)
        far = np.ones(len(v)); far[i] = np.clip(p / .28, 0, 1) ** .7; light += far
    light /= K
    out = np.zeros(len(v), dtype=[("p", "<i2", 3), ("m", "u1"), ("s", "u1"), ("uv", "<i2", 2), ("n", "i1", 3), ("l", "u1")])
    out["p"] = np.round(v * 30000); out["m"] = mat; out["s"] = np.round(soot * 255); out["uv"] = np.round(np.clip(uv, -320, 320) * 100); out["n"] = np.round(n * 127); out["l"] = np.round(light * 255)
    assert len(v) < 65536, f"{path}: {len(v)} vertices are too many"
    with open(path, "wb") as o: o.write(b"VLM1" + np.array([len(v), f.size], "<u4").tobytes() + out.tobytes() + f.astype("<u2").tobytes())
    print(path, len(v), "vertices", len(f), "faces, a unit is", round(1 / size, 5))


def hit(ray, o, d):
    tri = ray.intersects_first(o, d); i = np.nonzero(tri >= 0)[0]
    t = ray.mesh.triangles[tri[i]]; nn = np.cross(t[:, 1] - t[:, 0], t[:, 2] - t[:, 0])
    dist = np.abs(((t[:, 0] - o[i]) * nn).sum(1) / np.where(np.abs((d[i] * nn).sum(1)) < 1e-12, 1e-12, (d[i] * nn).sum(1)))
    return i, dist


if __name__ == "__main__":
    to = sys.argv[1] if len(sys.argv) > 1 else "web/trip/models"
    m = Mesh(5); wreck(m); save(m, f"{to}/wreck1.bin")
