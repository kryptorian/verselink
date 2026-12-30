#!/usr/bin/env python3
"""Builds the suited pilot of the Body scan: web/suit.bin, a 3D shape made from the measurements below.
Afterwards run make_suit_still.mjs, which takes the still picture of it.

The shape is our own. It is described with distance functions (rounded limbs, plates that follow the limb
under them, tubes, boxes), sampled on a grid, turned into triangles and stored with small numbers. Metres,
y up, z towards the viewer, feet on y = 0. Everything is mirrored left to right unless it says otherwise.

    python3 -m venv ve && ve/bin/pip install numpy scipy scikit-image fast-simplification
    ve/bin/python tools/make_suit.py            (about a minute)

suit.bin, little endian: "SUIT", version, vertices, triangles of the suit, of lungs, stomach and water, and of the
heart (u32 each);
per vertex position 3 x i16 (units of 1/16000 m, y minus 0.93), normal 3 x i8, material u8, open to the light
u8, edge u8 (12 bytes); then 3 x u16 per triangle.
"""
import multiprocessing as mp
import struct
import sys
from pathlib import Path

import fast_simplification
import numpy as np
from scipy.ndimage import map_coordinates
from skimage.measure import marching_cubes

STEP = float(sys.argv[1]) if len(sys.argv) > 1 else 0.0034
TRIANGLES = 62000
LO, HI = np.array([-0.52, -0.03, -0.34]), np.array([0.52, 1.93, 0.30])
CLOTH, PLATE, VISOR, LIGHT, METAL = range(5)
HEART, LUNGS, STOMACH, WATER = range(10, 14)
V = lambda *a: np.array(a, np.float32)


# ---- distance functions on arrays x, y, z

def smin(a, b, k):
    h = np.maximum(k - np.abs(a - b), 0) / k
    return np.minimum(a, b) - h * h * k * 0.25


def smax(a, b, k):
    return -smin(-a, -b, k)


def ell(p, c, r):
    q = [(p[i] - c[i]) / r[i] for i in range(3)]
    k0 = np.sqrt(q[0] ** 2 + q[1] ** 2 + q[2] ** 2)
    k1 = np.sqrt((q[0] / r[0]) ** 2 + (q[1] / r[1]) ** 2 + (q[2] / r[2]) ** 2)
    return k0 * (k0 - 1) / np.maximum(k1, 1e-6)


def along(p, a, b):
    """How far along a line (0..1), and the distance from it."""
    a, b = V(*a), V(*b)
    d = b - a
    q = [p[i] - a[i] for i in range(3)]
    t = (q[0] * d[0] + q[1] * d[1] + q[2] * d[2]) / float(d @ d)
    h = np.clip(t, 0, 1)
    return t, np.sqrt(sum((q[i] - d[i] * h) ** 2 for i in range(3)))


def cone(p, a, b, ra, rb):
    t, d = along(p, a, b)
    return d - (ra + (rb - ra) * np.clip(t, 0, 1))


def line(p, pts, r):
    return np.minimum.reduce([cone(p, pts[i], pts[i + 1], r, r) for i in range(len(pts) - 1)])


def curve(a, b, c, d, n=9):
    t = np.linspace(0, 1, n)[:, None]
    a, b, c, d = (np.array(q, float) for q in (a, b, c, d))
    return ((1 - t) ** 3 * a + 3 * (1 - t) ** 2 * t * b + 3 * (1 - t) * t * t * c + t ** 3 * d).tolist()


def frame(p, o, ax):
    """Coordinates in a turned frame: ax = three unit rows."""
    q = [p[i] - o[i] for i in range(3)]
    return [sum(q[i] * a[i] for i in range(3)) for a in ax]


def turn(rx=0, ry=0, rz=0):
    rx, ry, rz = np.radians([rx, ry, rz])
    X = np.array([[1, 0, 0], [0, np.cos(rx), -np.sin(rx)], [0, np.sin(rx), np.cos(rx)]])
    Y = np.array([[np.cos(ry), 0, np.sin(ry)], [0, 1, 0], [-np.sin(ry), 0, np.cos(ry)]])
    Z = np.array([[np.cos(rz), -np.sin(rz), 0], [np.sin(rz), np.cos(rz), 0], [0, 0, 1]])
    return (Z @ Y @ X).T


def box(p, c, h, r, rot=None):
    q = frame(p, c, rot if rot is not None else np.eye(3))
    q = [np.abs(q[i]) - (h[i] - r) for i in range(3)]
    return np.sqrt(sum(np.maximum(v, 0) ** 2 for v in q)) + np.minimum(np.maximum.reduce(q), 0) - r


def disc(p, c, r, h, axis, e=0.004):
    """A short round slab along x, y or z with a rounded edge."""
    o = [i for i in range(3) if i != axis]
    a = np.sqrt((p[o[0]] - c[o[0]]) ** 2 + (p[o[1]] - c[o[1]]) ** 2) - (r - e)
    b = np.abs(p[axis] - c[axis]) - (h - e)
    return np.sqrt(np.maximum(a, 0) ** 2 + np.maximum(b, 0) ** 2) + np.minimum(np.maximum(a, b), 0) - e


def ring(p, c, R, r, rot=None, squash=1.0):
    q = frame(p, c, rot if rot is not None else np.eye(3))
    return np.sqrt((np.sqrt(q[0] ** 2 + (q[2] * squash) ** 2) - R) ** 2 + q[1] ** 2) - r


def poly(u, v, pts):
    """Distance to an outline drawn in two of the coordinates (negative inside)."""
    pts = np.array(pts, np.float32)
    d = np.full_like(u, 1e9)
    s = np.ones_like(u)
    for i in range(len(pts)):
        a, b = pts[i], pts[i - 1]
        e, wu, wv = b - a, u - a[0], v - a[1]
        t = np.clip((wu * e[0] + wv * e[1]) / float(e @ e), 0, 1)
        d = np.minimum(d, (wu - e[0] * t) ** 2 + (wv - e[1] * t) ** 2)
        c1, c2, c3 = v >= a[1], v < b[1], e[0] * wv > e[1] * wu
        flip = (c1 & c2 & c3) | (~c1 & ~c2 & ~c3)
        s = np.where(flip, -s, s)
    return s * np.sqrt(d)


def band(t, a, b, length):
    return np.maximum(a - t, t - b) * length


class Shape:
    def __init__(self, like):
        self.d = np.full_like(like, 1e3)
        self.m = np.zeros(like.shape, np.uint8)

    def add(self, d, m):
        self.m = np.where(d < self.d, np.uint8(m), self.m)
        self.d = np.minimum(self.d, d)

    def cut(self, d, k=0.003):
        self.d = smax(self.d, -d, k)


HIP, KNEE, ANKLE = (0.094, 0.93, 0.0), (0.120, 0.535, 0.012), (0.138, 0.12, -0.014)
SHOULDER, ELBOW, WRIST = (0.212, 1.452, -0.012), (0.290, 1.200, -0.026), (0.345, 0.965, 0.022)


def suit(x0, y, z):
    x = np.abs(x0)
    p = (x, y, z)
    S = Shape(x)

    # The body in its cloth suit.
    torso = smin(ell(p, (0, 1.355, -0.004), (0.172, 0.185, 0.112)), ell(p, (0, 1.445, -0.014), (0.188, 0.098, 0.098)), 0.06)
    torso = smin(torso, ell(p, (0, 1.14, 0.0), (0.130, 0.180, 0.095)), 0.08)
    torso = smin(torso, ell(p, (0, 0.985, -0.004), (0.156, 0.112, 0.106)), 0.07)
    torso = smin(torso, cone(p, (0.03, 1.545, -0.02), (0.19, 1.475, -0.014), 0.052, 0.054), 0.05)
    torso = smin(torso, ell(p, (0.068, 0.950, -0.045), (0.088, 0.092, 0.082)), 0.05)
    tt, _ = along(p, HIP, KNEE)
    thigh = cone(p, HIP, KNEE, 0.091, 0.058)
    thigh = smin(thigh, ell(p, (0.112, 0.80, 0.012), (0.082, 0.160, 0.086)), 0.05)
    tc, _ = along(p, KNEE, ANKLE)
    calf = smin(cone(p, KNEE, ANKLE, 0.055, 0.043), ell(p, (0.127, 0.400, -0.022), (0.056, 0.125, 0.062)), 0.05)
    tu, _ = along(p, SHOULDER, ELBOW)
    upper = smin(cone(p, SHOULDER, ELBOW, 0.054, 0.043), ell(p, (0.212, 1.455, -0.012), (0.062, 0.066, 0.064)), 0.04)
    upper = smin(upper, ell(p, (0.244, 1.335, -0.006), (0.047, 0.085, 0.052)), 0.03)
    tf, _ = along(p, ELBOW, WRIST)
    fore = smin(cone(p, ELBOW, WRIST, 0.044, 0.031), ell(p, (0.302, 1.140, -0.012), (0.045, 0.085, 0.049)), 0.03)
    folds = 0.0022 * np.sin(y * 2 * np.pi / 0.021) * np.exp(-((y - 1.13) / 0.075) ** 2)
    leg = smin(thigh, calf, 0.03) + 0.0028 * np.sin(y * 2 * np.pi / 0.020 + z * 14) * (np.exp(-((y - 0.535) / 0.055) ** 2) + np.exp(-((y - 0.215) / 0.03) ** 2))
    arm = smin(upper, fore, 0.025) + 0.0024 * np.sin(tu * 0.26 * 2 * np.pi / 0.018) * np.exp(-((tu - 1.0) / 0.20) ** 2)
    body = smin(smin(torso + folds, leg, 0.035), arm, 0.028)
    S.add(body, CLOTH)

    # Plates: the limb under them made a little bigger, kept inside an outline.
    def plate(base, thick, inside, m=PLATE, k=0.007):
        S.add(smax(base - thick, inside, k), m)

    front, back = 0.012 - z, z + 0.012
    chest = poly(x, y, [(0.0065, 1.500), (0.066, 1.524), (0.132, 1.503), (0.158, 1.435), (0.150, 1.372), (0.0065, 1.350)])
    lower = poly(x, y, [(0.0065, 1.342), (0.148, 1.363), (0.140, 1.305), (0.092, 1.262), (0.0065, 1.252)])
    plate(torso, 0.021, np.maximum(chest, front))
    plate(torso, 0.016, np.maximum(lower, front))
    inset = poly(x, y, [(0.040, 1.478), (0.092, 1.488), (0.128, 1.462), (0.132, 1.408), (0.040, 1.392)])
    S.cut(np.maximum(np.abs(inset) - 0.0016, np.maximum(front, -(torso - 0.0185))), 0.002)
    for a, w0, w1 in ((1.243, 0.088, 0.095), (1.196, 0.094, 0.099), (1.149, 0.098, 0.101)):
        plate(torso, 0.012, np.maximum(poly(x, y, [(0.005, a), (w0, a + 0.006), (w1, a - 0.034), (0.005, a - 0.041)]), front), k=0.005)
    side = poly(z, y, [(-0.050, 1.275), (0.045, 1.258), (0.050, 1.165), (0.0, 1.130), (-0.055, 1.150)])
    plate(torso, 0.012, np.maximum(side, 0.107 - x), k=0.005)
    S.cut(np.maximum(np.abs(np.abs(y - 1.205) - 0.018) - 0.0018, np.maximum(side, 0.107 - x)), 0.002)
    plate(torso, 0.018, np.maximum(poly(x, y, [(0.0, 1.520), (0.120, 1.500), (0.160, 1.42), (0.150, 1.30), (0.09, 1.20), (0.0, 1.17)]), back))

    # Belt with pouches, hip and groin plates.
    S.add(smax(torso - 0.017, np.abs(y - 1.055 + 0.10 * np.maximum(z, 0)) - 0.019, 0.005), METAL)
    S.add(box(p, (0, 1.045, 0.117), (0.030, 0.021, 0.012), 0.005), PLATE)
    S.add(box(p, (0, 1.045, 0.128), (0.014, 0.008, 0.004), 0.002), LIGHT)
    for c, a, h in (((0.082, 1.040, 0.106), 28, (0.026, 0.030, 0.017)), ((0.139, 1.035, 0.064), 62, (0.025, 0.034, 0.018)), ((0.150, 1.035, -0.030), 100, (0.028, 0.034, 0.018))):
        rot = turn(ry=a)
        S.add(box(p, c, h, 0.007), METAL) if a == 0 else S.add(box(p, c, h, 0.007, rot), METAL)
        q = frame(p, c, rot)
        S.add(box(q, (0, h[1] * 0.42, h[2] * 0.62), (h[0] * 1.04, h[1] * 0.5, h[2] * 0.55), 0.004), PLATE)
    plate(torso, 0.016, np.maximum(poly(x, y, [(0, 1.018), (0.064, 1.012), (0.040, 0.915), (0.018, 0.868), (0, 0.862)]), front), k=0.006)

    # Thighs, knees, shins.
    hipside = np.maximum(band(tt, 0.02, 0.34, 0.40), 0.118 - x + 0.35 * np.abs(z))
    plate(smin(thigh, torso, 0.03), 0.022, hipside)
    th = poly(x, y, [(0.066, 0.835), (0.110, 0.868), (0.168, 0.850), (0.182, 0.770), (0.160, 0.665), (0.120, 0.632), (0.082, 0.668)])
    plate(thigh, 0.019, np.maximum(th, front))
    S.cut(np.maximum(np.abs(poly(x, y, [(0.096, 0.815), (0.150, 0.820), (0.156, 0.760), (0.138, 0.690), (0.105, 0.690)])) - 0.0015, np.maximum(front, -(thigh - 0.0165))), 0.002)
    S.add(smax(thigh - 0.008, band(tt, 0.60, 0.65, 0.40), 0.003), METAL)
    plate(thigh, 0.015, np.maximum(poly(x, y, [(0.075, 0.82), (0.165, 0.83), (0.158, 0.67), (0.090, 0.67)]), back))
    joint = smin(thigh, calf, 0.03)
    plate(joint, 0.022, np.maximum(poly(x, y, [(0.086, 0.600), (0.121, 0.618), (0.158, 0.600), (0.170, 0.545), (0.152, 0.492), (0.124, 0.478), (0.094, 0.492), (0.076, 0.545)]), front), k=0.012)
    plate(joint, 0.031, np.maximum(poly(x, y, [(0.099, 0.578), (0.122, 0.590), (0.147, 0.578), (0.154, 0.545), (0.140, 0.512), (0.123, 0.504), (0.106, 0.512), (0.094, 0.545)]), front), k=0.010)
    S.cut(np.maximum(np.abs(y - 0.545) - 0.0016, np.maximum(front, -(joint - 0.0285))), 0.002)
    S.add(disc(p, (0.181, 0.540, 0.012), 0.022, 0.009, 0), METAL)
    S.add(disc(p, (0.189, 0.540, 0.012), 0.010, 0.005, 0, 0.002), LIGHT)
    shin = poly(x, y, [(0.090, 0.455), (0.128, 0.478), (0.168, 0.455), (0.176, 0.380), (0.164, 0.250), (0.137, 0.226), (0.108, 0.250), (0.086, 0.370)])
    plate(calf, 0.019, np.maximum(shin, front))
    ridge = poly(x, y, [(0.116, 0.440), (0.140, 0.440), (0.146, 0.262), (0.128, 0.262)])
    plate(calf, 0.027, np.maximum(ridge, front), k=0.006)
    plate(calf, 0.015, np.maximum(poly(x, y, [(0.09, 0.46), (0.17, 0.46), (0.17, 0.27), (0.105, 0.27)]), back))

    # Boots.
    ry = turn(ry=9)
    q = frame(p, (0.140, 0, 0.020), ry)
    foot = smin(cone(q, (0, 0.085, -0.045), (0, 0.044, 0.095), 0.050, 0.034), ell(q, (0.002, 0.040, 0.095), (0.045, 0.034, 0.072)), 0.03)
    foot = smin(foot, cone(p, ANKLE, (0.140, 0.07, -0.020), 0.055, 0.053), 0.03)
    foot = smax(foot, 0.012 - y, 0.006)
    S.add(foot, CLOTH)
    outline = poly(q[0], q[2], [(-0.030, -0.100), (0.030, -0.100), (0.042, -0.070), (0.043, -0.02), (0.049, 0.08), (0.038, 0.142), (0.010, 0.170), (-0.016, 0.168), (-0.038, 0.130), (-0.043, 0.07), (-0.038, -0.02), (-0.040, -0.070)])
    S.add(smax(outline - 0.006, np.abs(y - 0.014) - 0.0145, 0.006), METAL)
    S.cut(np.maximum(np.abs(np.mod(q[2] + 0.2, 0.026) - 0.013) - 0.0035, np.maximum(y - 0.012, -outline - 0.004)), 0.002)
    plate(foot, 0.007, np.maximum(0.098 - q[2] - 0.25 * (y - 0.05), 0.024 - y), k=0.006)
    plate(foot, 0.008, np.maximum(q[2] + 0.042 - 0.2 * (y - 0.05), np.maximum(0.024 - y, y - 0.120)), k=0.006)
    S.add(smax(foot - 0.007, np.abs(q[1] - 0.092 + 0.55 * (q[2] - 0.03)) - 0.011, 0.003), METAL)
    shaft = cone(p, (0.137, 0.22, -0.014), (0.139, 0.11, -0.014), 0.058, 0.060)
    S.add(smax(shaft, np.maximum(y - 0.212, 0.120 - y), 0.006), PLATE)
    S.cut(np.maximum(np.abs(y - 0.168) - 0.0022, -(shaft + 0.004)), 0.002)
    S.add(smax(shaft - 0.006, np.abs(y - 0.206) - 0.009, 0.004), METAL)

    # Arms.
    pad = np.abs(ell(p, (0.212, 1.458, -0.012), (0.080, 0.084, 0.086))) - 0.006
    keep = np.maximum(1.440 - y + 0.55 * (0.24 - x), 0.150 - x)
    S.add(smax(pad, keep, 0.006), PLATE)
    S.cut(np.maximum(np.abs(keep + 0.014) - 0.0016, np.maximum(-(ell(p, (0.212, 1.458, -0.012), (0.080, 0.084, 0.086)) - 0.003), 0.200 - x)), 0.002)
    S.add(smax(np.abs(ell(p, (0.213, 1.463, -0.012), (0.086, 0.093, 0.066))) - 0.005, np.maximum(keep - 0.004, 1.488 - y - 0.5 * (x - 0.2)), 0.005), PLATE)
    out = 0.222 + tu * 0.074 - x
    plate(upper, 0.015, np.maximum(band(tu, 0.30, 0.52, 0.264), out))
    plate(upper, 0.013, np.maximum(band(tu, 0.545, 0.74, 0.264), out))
    S.add(smax(upper - 0.007, band(tu, 0.76, 0.80, 0.264), 0.003), METAL)
    S.add(smax(ell(p, (0.292, 1.200, -0.045), (0.043, 0.054, 0.046)), z + 0.030, 0.006), PLATE)
    S.add(disc(p, (0.334, 1.198, -0.026), 0.018, 0.008, 0), METAL)
    plate(fore, 0.016, band(tf, 0.22, 0.80, 0.24))
    S.cut(np.maximum(np.abs(np.abs(z - 0.0 - (tf - 0.5) * 0.045) - 0.021) - 0.0018, np.maximum(-(fore - 0.012), np.maximum(band(tf, 0.27, 0.80, 0.24), 0.30 - x))), 0.002)
    S.cut(np.maximum(np.abs(tf - 0.70) * 0.24 - 0.0018, -(fore - 0.0125)), 0.002)
    S.add(smax(fore - 0.020, band(tf, 0.86, 0.95, 0.24), 0.005), METAL)
    S.add(smax(fore - 0.0265, band(tf, 0.89, 0.92, 0.24), 0.003), LIGHT)

    # Hands, relaxed: palm towards the leg.
    d = np.array([0.10, -1, 0.16]); d /= np.linalg.norm(d)
    fwd = np.array([-0.18, 0.10, 1.0]); fwd -= d * (fwd @ d); fwd /= np.linalg.norm(fwd)
    lat = np.cross(d, fwd); lat *= np.sign(lat[0])
    h = frame(p, WRIST, (lat, d, fwd))  # outwards, down, forwards
    glove = smin(box(h, (0, 0.050, 0.002), (0.0165, 0.044, 0.039), 0.015), cone(h, (0, -0.01, 0), (0, 0.03, 0.001), 0.031, 0.030), 0.02)
    knuckles = Shape(x)
    for i, (f, l) in enumerate(((-0.029, 0.80), (-0.010, 0.95), (0.0095, 1.0), (0.0285, 0.92))):
        a, b, c, e = (0, 0.088, f), (-0.004, 0.088 + 0.036 * l, f * 1.02), (-0.016, 0.088 + 0.062 * l, f * 1.02), (-0.029, 0.088 + 0.079 * l, f)
        r = 0.0100 if i else 0.0090
        glove = smin(glove, np.minimum(cone(h, a, b, r, r * 0.97), np.minimum(cone(h, b, c, r * 0.97, r * 0.9), cone(h, c, e, r * 0.9, r * 0.82))), 0.006)
        knuckles.add(box(h, (0.0135, 0.084, f), (0.006, 0.010, 0.0082), 0.004), PLATE)
        knuckles.add(box(h, (0.0085, 0.105 * (0.9 + 0.1 * l), f * 1.02), (0.0045, 0.010 * l, 0.0065), 0.003), PLATE)
    glove = smin(glove, np.minimum(cone(h, (-0.004, 0.022, 0.030), (-0.010, 0.052, 0.053), 0.0145, 0.0115), cone(h, (-0.010, 0.052, 0.053), (-0.018, 0.082, 0.054), 0.0112, 0.0092)), 0.010)
    S.add(glove, CLOTH)
    S.add(knuckles.d, PLATE)
    S.add(smax(glove - 0.007, np.maximum(poly(h[2], h[1], [(-0.030, 0.022), (0.030, 0.022), (0.034, 0.066), (-0.034, 0.066)]), 0.006 - h[0]), 0.004), PLATE)

    # Neck, collar and helmet.
    S.add(cone(p, (0, 1.52, -0.012), (0, 1.62, -0.006), 0.064, 0.062) + 0.0025 * np.sin(y * 2 * np.pi / 0.016), CLOTH)
    tilt = turn(rx=12)
    S.add(ring(p, (0, 1.555, -0.008), 0.092, 0.018, tilt), PLATE)
    S.add(ring(p, (0, 1.580, -0.005), 0.080, 0.011, tilt), METAL)
    H = smin(ell(p, (0, 1.722, -0.010), (0.116, 0.130, 0.134)), ell(p, (0, 1.652, 0.028), (0.082, 0.068, 0.094)), 0.05)
    H = smin(H, ell(p, (0, 1.700, -0.050), (0.108, 0.105, 0.095)), 0.03)
    helm = Shape(x)
    helm.add(H, PLATE)
    glass = poly(x, y, [(0, 1.778), (0.050, 1.776), (0.092, 1.756), (0.108, 1.722), (0.098, 1.690), (0.058, 1.660), (0, 1.652)])
    zf = 0.018 - z
    helm.cut(np.maximum(glass - 0.004, np.maximum(zf, -(H + 0.007))), 0.003)
    helm.add(smax(smax(H - 0.010, glass - 0.013, 0.004), np.maximum(zf - 0.006, -(glass - 0.002)), 0.004), METAL)
    helm.add(smax(H - 0.0045 + 0.10 * np.maximum(glass + 0.012, 0), np.maximum(glass, zf), 0.003), VISOR)
    helm.add(smax(H - 0.013, np.maximum(x - 0.013 - 0.010 * np.clip((y - 1.78) / 0.08, 0, 1), np.maximum(1.792 - y, -1.0 - z)), 0.005), PLATE)
    helm.cut(np.maximum(np.abs(np.abs(z + 0.052) - 0.0) - 0.0018, np.maximum(-(H + 0.004), 0.030 - x)), 0.002)
    helm.cut(np.maximum(np.abs(poly(x, y, [(0.034, 1.800), (0.074, 1.795), (0.060, 1.830), (0.032, 1.838)])) - 0.0014, np.maximum(-(H + 0.0035), front)), 0.002)
    for yy, w in ((1.634, 0.030), (1.622, 0.026), (1.610, 0.020)):
        helm.cut(box(p, (0, yy, 0.118), (w, 0.0028, 0.03), 0.002), 0.002)
    helm.add(smax(H - 0.012, np.maximum(poly(x, y, [(0.046, 1.648), (0.074, 1.662), (0.080, 1.630), (0.056, 1.606)]), 0.03 - z), 0.004), METAL)
    helm.add(disc(p, (0.119, 1.702, -0.018), 0.040, 0.014, 0), PLATE)
    helm.add(disc(p, (0.132, 1.702, -0.018), 0.027, 0.008, 0), METAL)
    helm.add(disc(p, (0.139, 1.702, -0.018), 0.011, 0.004, 0, 0.002), LIGHT)
    S.add(helm.d, 0)
    S.m = np.where(helm.d <= S.d + 1e-6, helm.m, S.m)

    # Life support on the back, with two bottles and a hose round each side.
    bp = smax(box(p, (0, 1.350, -0.158), (0.132, 0.172, 0.052), 0.028), 1.18 - y + 0.4 * (x - 0.10), 0.02)
    S.add(bp, PLATE)
    S.cut(np.maximum(np.abs(box(p, (0, 1.400, -0.21), (0.085, 0.075, 0.03), 0.01)) - 0.0016, -(bp + 0.004)), 0.002)
    S.add(cone(p, (0.070, 1.235, -0.215), (0.070, 1.385, -0.215), 0.036, 0.036), METAL)
    for yy in (1.262, 1.360):
        S.add(smax(cone(p, (0.070, 1.2, -0.215), (0.070, 1.42, -0.215), 0.041, 0.041), np.abs(y - yy) - 0.008, 0.002), PLATE)
    S.add(disc(p, (0.070, 1.428, -0.215), 0.013, 0.012, 1), METAL)
    S.add(box(p, (0, 1.300, -0.215), (0.020, 0.090, 0.022), 0.006), METAL)
    S.add(box(p, (0, 1.455, -0.212), (0.034, 0.006, 0.006), 0.003), LIGHT)
    S.add(smin(cone(p, (0.095, 1.185, -0.160), (0.102, 1.145, -0.165), 0.020, 0.030), 9, 0.01), METAL)
    hose = curve((0.050, 1.318, 0.128), (0.105, 1.265, 0.150), (0.190, 1.250, 0.060), (0.130, 1.260, -0.130))
    S.add(line(p, hose, 0.0105) + 0.0012 * np.sin((x + z) * 2 * np.pi / 0.0085), METAL)
    hose = curve((0.060, 1.620, 0.098), (0.108, 1.585, 0.130), (0.120, 1.520, 0.100), (0.098, 1.500, 0.082))
    S.add(line(p, hose, 0.0088) + 0.0010 * np.sin(y * 2 * np.pi / 0.0085), METAL)
    S.add(disc(p, (0.098, 1.497, 0.098), 0.017, 0.012, 2), METAL)

    # Control box on the chest.
    S.add(box(p, (0, 1.322, 0.122), (0.050, 0.031, 0.017), 0.006), METAL)
    S.add(box(p, (0, 1.330, 0.137), (0.040, 0.015, 0.005), 0.003), PLATE)

    # Not mirrored: a screen on the left forearm, a lamp and a radio.
    p1 = (x0, y, z)
    q = frame(p1, (0.350, 1.085, 0.012), turn(rz=12, ry=90 - 12))
    S.add(box(q, (0, 0, 0), (0.028, 0.044, 0.012), 0.005), METAL)
    S.add(box(q, (0, 0.002, 0.011), (0.020, 0.032, 0.004), 0.002), LIGHT)
    S.add(box(p1, (-0.018, 1.331, 0.142), (0.014, 0.007, 0.004), 0.002), LIGHT)
    for i in range(3):
        S.add(disc(p1, (0.010 + i * 0.012, 1.331, 0.142), 0.004, 0.004, 2, 0.001), LIGHT)
    S.add(box(p1, (-0.104, 1.785, 0.040), (0.014, 0.012, 0.026), 0.005, turn(ry=-14)), METAL)
    S.add(disc(p1, (-0.110, 1.785, 0.067), 0.009, 0.004, 2, 0.002), LIGHT)
    S.add(box(p1, (0.118, 1.430, 0.112), (0.017, 0.030, 0.012), 0.005, turn(ry=30)), METAL)
    S.add(cone(p1, (0.127, 1.455, 0.112), (0.131, 1.520, 0.105), 0.0035, 0.0025), METAL)
    return S.d, S.m


def organs(x0, y, z):
    p = (x0, y, z)
    S = Shape(x0)
    heart = smin(ell(p, (0.020, 1.352, 0.035), (0.036, 0.040, 0.032)), cone(p, (0.030, 1.335, 0.042), (0.048, 1.305, 0.050), 0.030, 0.014), 0.02)
    heart = smin(heart, ell(p, (-0.004, 1.374, 0.026), (0.024, 0.026, 0.024)), 0.012)
    heart = smin(heart, line(p, curve((0.012, 1.375, 0.03), (0.010, 1.425, 0.03), (0.035, 1.43, 0.012), (0.034, 1.385, -0.01)), 0.0085), 0.01)
    S.add(heart, HEART)
    x = np.abs(x0)
    q = (x, y, z)
    lung = smin(ell(q, (0.066, 1.425, -0.010), (0.034, 0.062, 0.046)), ell(q, (0.084, 1.345, -0.012), (0.050, 0.078, 0.066)), 0.07)
    lung = smax(lung, 0.024 - x, 0.012)  # flat towards the middle
    lung = smax(lung, -ell(q, (0.064, 1.235, -0.005), (0.080, 0.072, 0.090)), 0.012)  # the dome under them
    lung = smax(lung, -ell(p, (0.024, 1.345, 0.036), (0.058, 0.064, 0.061)), 0.012)  # room for the heart
    pipe = line(q, [(0, 1.515, 0.0), (0, 1.440, -0.004)], 0.0085)
    pipe = smin(pipe, line(q, [(0, 1.440, -0.004), (0.036, 1.410, -0.004)], 0.0065), 0.006)
    S.add(np.minimum(lung, pipe), LUNGS)
    path = curve((0.014, 1.268, 0.012), (0.060, 1.262, 0.022), (0.082, 1.165, 0.040), (-0.020, 1.176, 0.038), 14)
    width = [0.011, 0.016, 0.022, 0.026, 0.029, 0.031, 0.031, 0.030, 0.028, 0.025, 0.021, 0.017, 0.014, 0.012]
    st = np.minimum.reduce([cone(p, path[i], path[i + 1], width[i], width[i + 1]) for i in range(13)])
    S.add(smin(st, line(p, [(0.012, 1.300, 0.008), (0.014, 1.268, 0.012)], 0.0085), 0.006), STOMACH)
    r = np.sqrt(x0 ** 2 + (z - 0.035) ** 2)
    drop = smin(np.sqrt(r ** 2 + (y - 1.062) ** 2) - 0.032, cone(p, (0, 1.070, 0.035), (0, 1.122, 0.035), 0.024, 0.002), 0.012)
    S.add(drop, WATER)
    return S.d, S.m


# ---- grid to triangles

BLOCK = 24


def block(job):
    f, o, n = job
    ax = [LO[i] + STEP * np.arange(o[i], o[i] + n[i], dtype=np.float32) for i in range(3)]
    c = [np.array([[[a.mean()]]], np.float32) for a in ax]
    reach = 0.5 * STEP * np.sqrt(sum(k * k for k in n))
    d, _ = f(*c)
    if abs(float(d[0, 0, 0])) > reach * 1.5 + 0.03:
        return o, float(d[0, 0, 0]), None
    x, y, z = np.meshgrid(*[a.astype(np.float32) for a in ax], indexing="ij")
    d, m = f(x, y, z)
    return o, d.astype(np.float32), m


def build(f, target, pool):
    size = np.ceil((HI - LO) / STEP).astype(int) + 1
    grid, mats = np.ones(size, np.float32), np.zeros(size, np.uint8)
    jobs = [(f, (i, j, k), tuple(min(BLOCK, size[a] - v) for a, v in enumerate((i, j, k)))) for i in range(0, size[0], BLOCK) for j in range(0, size[1], BLOCK) for k in range(0, size[2], BLOCK)]
    for o, d, m in pool.imap_unordered(block, jobs, 8):
        s = tuple(slice(v, v + BLOCK) for v in o)
        grid[s] = d
        if m is not None:
            mats[s] = m
    v, t, _, _ = marching_cubes(grid, 0.0)
    v, t = fast_simplification.simplify(v.astype(np.float32), t.astype(np.int32), target_count=target, agg=7)
    used = np.unique(t)
    at = np.zeros(len(v), int); at[used] = np.arange(len(used))
    v, t = v[used], at[t]
    look = lambda q, a=grid: map_coordinates(a, q.T, order=1, mode="nearest")
    e = 0.7
    g = np.stack([look(v + e * np.eye(3)[i]) - look(v - e * np.eye(3)[i]) for i in range(3)], 1)
    g /= np.linalg.norm(g, axis=1, keepdims=True) + 1e-9
    open_ = np.ones(len(v))
    for h, w in ((0.006, 0.30), (0.014, 0.26), (0.030, 0.22), (0.055, 0.18)):
        open_ -= w * np.clip(1 - look(v + g * h / STEP) / h, 0, 1)
    r = 1.6
    bend = (sum(look(v + r * s * np.eye(3)[i]) for i in range(3) for s in (1, -1)) - 6 * look(v)) / (r * r * STEP)
    edge = np.clip(0.5 + bend * 0.9, 0, 1)
    # Triangles face outwards.
    n = np.cross(v[t[:, 1]] - v[t[:, 0]], v[t[:, 2]] - v[t[:, 0]])
    flip = (n * (g[t].sum(1))).sum(1) < 0
    t[flip] = t[flip][:, ::-1]
    n[flip] *= -1
    n /= np.linalg.norm(n, axis=1, keepdims=True) + 1e-9
    # The material of each triangle, looked up just under its middle; corners shared by two get a copy for each.
    votes = np.zeros((len(t), 16), int)
    for w in ((1, 1, 1), (4, 1, 1), (1, 4, 1), (1, 1, 4)):
        mid = sum(v[t[:, i]] * w[i] for i in range(3)) / sum(w) - n * 0.8
        votes[np.arange(len(t)), map_coordinates(mats, mid.T, order=0, mode="nearest")] += 1
    key, t = np.unique(t * 16 + votes.argmax(1)[:, None], return_inverse=True)
    t = t.reshape(-1, 3)
    at, m = key // 16, key % 16
    v, g, open_, edge = v[at], g[at], open_[at], edge[at]
    return LO + v * STEP, t, g, m, open_, edge


def main():
    with mp.Pool() as pool:
        a = build(suit, TRIANGLES, pool)
        b = build(organs, 9000, pool)
    nv = len(a[0]) + len(b[0])
    assert nv < 65536, nv
    v = np.concatenate([a[0], b[0]]) - [0, 0.93, 0]
    g, m, o, e = (np.concatenate([a[i], b[i]]) for i in (2, 3, 4, 5))
    rec = np.zeros(nv, np.dtype([("p", "<i2", 3), ("n", "i1", 3), ("m", "u1"), ("o", "u1"), ("e", "u1")]))
    rec["p"] = np.round(v * 16000); rec["n"] = np.round(g * 127); rec["m"] = m
    rec["o"] = np.round(np.clip(o, 0, 1) * 255); rec["e"] = np.round(e * 255)
    # The heart last: it lies in front of the lungs.
    first = b[3][b[1][:, 0]] != HEART
    b = (b[0], np.concatenate([b[1][first], b[1][~first]]), *b[2:])
    tris = np.concatenate([a[1], b[1] + len(a[0])]).astype("<u2")
    out = Path(__file__).resolve().parent.parent / "web" / "suit.bin"
    out.write_bytes(b"SUIT" + struct.pack("<5I", 1, nv, len(a[1]), first.sum(), (~first).sum()) + rec.tobytes() + tris.tobytes())
    print(f"{out}: {nv} vertices, {len(a[1])} + {len(b[1])} triangles, {out.stat().st_size / 1024:.0f} KB")


if __name__ == "__main__":
    main()
