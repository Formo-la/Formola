"""Render the Formola app icons from apps/mac/Icon/*.svg.

    python3 tools/icon.py OUT [--variant dark|light|development ...] [--preview]

Writes OUT/<variant>.iconset with every size iconutil needs and, with --preview, review
sheets on light and dark backgrounds. The SVGs hold the editable geometry: the slab, the
approved ƒ path and its stroke, colors and the development band. This script adds what a
vector can't hold: the carved light and the one-bit ordered dither (BR-01, M-10). Output is
deterministic. Needs numpy (tools/icon-requirements.txt); PNGs are written with zlib.
"""
import argparse
import re
import struct
import xml.etree.ElementTree as ET
import zlib
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parents[1]
SOURCES = ROOT / "apps/mac/Icon"
VARIANTS = {"dark": "formola-dark.svg", "light": "formola-light.svg", "development": "formola-development.svg"}
# iconutil names and pixel sizes.
ICONSET = [(16, 1), (16, 2), (32, 1), (32, 2), (128, 1), (128, 2), (256, 1), (256, 2), (512, 1), (512, 2)]
# Dither cell (pixels per dot) and the smallest stroke half-width in ƒ space, per pixel size.
# Taken from the approved canvas renders; sizes of 32 px and below are simplified, no dots.
CELL = {1024: 8, 512: 4, 256: 2, 128: 2, 64: 1}
MIN_R = {"stone": {512: 0.064, 256: 0.07, 128: 0.08, 64: 0.1, 32: 0.1, 16: 0.12},
         "paper": {512: 0.06, 256: 0.065, 128: 0.08, 64: 0.1, 32: 0.1, 16: 0.12}}
YAW = 0.22                       # the slab is turned slightly, so the ƒ leans like a carving
LIGHT = np.array([-0.42, -0.58, 0.7]) / np.linalg.norm([-0.42, -0.58, 0.7])
SHADOW = (0.045, 0.06)           # paper: the cast shadow falls down and right, in ƒ space


def color(text):
    text = text.lstrip("#")
    return np.array([int(text[i:i + 2], 16) for i in (0, 2, 4)] + [255], np.uint8)


def element(tree, ident):
    return next((e for e in tree.iter() if e.get("id") == ident), None)


def cubic(a, b, c, d, n=24):
    t = np.linspace(0, 1, n + 1)[1:, None]
    s = 1 - t
    return list(s ** 3 * a + 3 * s * s * t * b + 3 * s * t * t * c + t ** 3 * d)


def segments(d):
    """Line segments of an absolute M, L, C path, with curves sampled finely."""
    tokens = re.findall(r"[MLC]|-?\d*\.?\d+", d)
    out, point, command, i = [], None, None, 0
    while i < len(tokens):
        if tokens[i] in "MLC":
            command, i = tokens[i], i + 1
        take = {"M": 2, "L": 2, "C": 6}[command]
        values = np.array([float(v) for v in tokens[i:i + take]]).reshape(-1, 2)
        i += take
        if command == "M":
            point = values[0]
            continue
        points = cubic(point, *values) if command == "C" else [values[0]]
        for p in points:
            out.append((point, p))
            point = p
    return out


def load(name):
    tree = ET.parse(SOURCES / VARIANTS[name])
    root, slab, mark = tree.getroot(), element(tree, "slab"), element(tree, "mark")
    path = next(mark.iter("{http://www.w3.org/2000/svg}path"))
    move = re.search(r"translate\(([-\d.]+)[ ,]+([-\d.]+)\)\s*scale\(([-\d.]+)\)", mark.get("transform"))
    band = element(tree, "band")
    return {
        "material": root.get("data-material"),
        "x0": float(slab.get("x")), "y0": float(slab.get("y")), "w": float(slab.get("width")),
        "exponent": float(slab.get("data-exponent")), "fill": color(slab.get("fill")),
        "tx": float(move[1]), "ty": float(move[2]), "scale": float(move[3]),
        "ink": color(path.get("stroke")), "r": float(path.get("stroke-width")) / 2 / 16,
        # ƒ space: the canvas convention of the approved renders, (m - 3) / 16 across the mark.
        "segments": [((a - 3) / 16, (b - 3) / 16) for a, b in segments(path.get("d"))],
        "band": None if band is None else (float(band.get("y")), color(band.get("fill")), float(band.get("data-gap"))),
    }


def grid(n, src):
    """Centres of an n x n grid over the 1024 canvas, in canvas, slab and ƒ coordinates."""
    c = (np.mgrid[0:n, 0:n] + 0.5) * 1024 / n
    y, x = c[0], c[1]
    u, v = (x - src["x0"]) / src["w"], (y - src["y0"]) / src["w"]
    fx = ((x - src["tx"]) / src["scale"] - 3) / 16
    fy = ((y - src["ty"]) / src["scale"] - 3) / 16
    return x, y, u, v, fx, fy


def superellipse(u, v, k):
    return ((np.abs(u - 0.5) / 0.5) ** k + (np.abs(v - 0.5) / 0.5) ** k) ** (1 / k)


def distance(src, fx, fy, ox=0.0, oy=0.0):
    c = np.cos(YAW)
    xb = 0.5 + (fx - ox - 0.5) / c
    y = fy - oy
    best = np.full(fx.shape, 9.0)
    bx, by = np.zeros_like(fx), np.zeros_like(fx)
    for a, b in src["segments"]:
        d = b - a
        t = np.clip(((xb - a[0]) * d[0] + (y - a[1]) * d[1]) / (d @ d), 0, 1)
        px, py = a[0] + d[0] * t, a[1] + d[1] * t
        dist = np.hypot(xb - px, y - py)
        m = dist < best
        best[m], bx[m], by[m] = dist[m], px[m], py[m]
    return best, bx, by, xb, y


def lit(src, fx, fy, r, carved):
    """Light on the ƒ's rounded stroke. Carved turns it into a groove whose far wall catches the light."""
    best, bx, by, xb, y = distance(src, fx, fy)
    inside = best < r
    s = np.clip(best / r, 0, 1)
    safe = np.maximum(best, 1e-9)
    dx, dy = np.where(best > 0, (xb - bx) / safe, 0), np.where(best > 0, (y - by) / safe, 0)
    if carved:
        dx, dy = -dx, -dy
    c, sn = np.cos(YAW), np.sin(YAW)
    nx0, ny, nz0 = dx * s * c, dy * s, np.sqrt(np.clip(1 - s * s, 0, 1))
    nx, nz = nx0 * c + nz0 * sn, -nx0 * sn + nz0 * c
    length = np.sqrt(nx ** 2 + ny ** 2 + nz ** 2) + 1e-9
    lam = np.clip((nx * LIGHT[0] + ny * LIGHT[1] + nz * LIGHT[2]) / length, 0, 1)
    spec = np.clip((nx * -0.2 + ny * -0.55 + nz * 0.8) / length, 0, 1) ** 14
    return inside, np.where(inside, 0.03 + 0.9 * lam ** 1.3 + 0.55 * spec, -1)


def bayer(n=8):
    m = np.array([[0, 2], [3, 1]])
    while m.shape[0] < n:
        m = np.block([[4 * m, 4 * m + 2], [4 * m + 3, 4 * m + 1]])
    return (m + 0.5) / m.size


def smooth(g, scale, seed):
    """Low-frequency noise for the stone's grain, bilinear on a seeded coarse grid."""
    coarse = np.random.default_rng(seed).random((g // scale + 3, g // scale + 3))
    at = np.arange(g) / scale
    rows = np.array([np.interp(at, np.arange(coarse.shape[1]), row) for row in coarse])
    return np.array([np.interp(at, np.arange(rows.shape[0]), col) for col in rows.T]).T


def dots(src, n, cell, r):
    """The dithered layers at one size: which dots are lit, dim or in the groove."""
    g = n // cell
    x, y, u, v, fx, fy = grid(g, src)
    rr = superellipse(u, v, src["exponent"])
    body = rr < 1
    # Old canvas coordinates keep the approved light placement: the slab spans 0.03 to 0.97.
    xo, yo = 0.03 + 0.94 * u, 0.03 + 0.94 * v
    B = np.tile(bayer(), (g // 8 + 1, g // 8 + 1))[:g, :g]
    small = n <= 128
    if src["material"] == "stone":
        inside, value = lit(src, fx, fy, r, carved=True)
        value = np.where(inside, value * 0.85, -1)
        key = np.clip(0.19 - 0.30 * np.hypot(xo - 0.12, yo - 0.08), 0, None) if n > 64 else np.zeros_like(x)
        edge = np.clip(1 - np.abs(0.94 * rr - 0.91) / 0.028, 0, 1) * np.clip(1.25 - (xo + yo) * 0.95, 0, 1) * 0.85
        bright = ((np.where(inside, value, key) > B) | (edge > B)) & body
        if small:
            dim = np.zeros_like(body)
        else:
            grain = 0.6 * smooth(g, max(4, g // 6), 11) + 0.4 * smooth(g, max(2, g // 20), 12)
            dim = (np.random.default_rng(5).random(x.shape) < np.clip(0.03 + 0.20 * grain ** 2, 0, None)) & body & ~bright & ~inside
        return {"bright": bright, "dim": dim, "groove": inside & body}
    inside, value = lit(src, fx, fy, r, carved=False)
    shadow_d, *_ = distance(src, fx, fy, *SHADOW)
    shadow = np.clip(1 - (shadow_d - r * 0.4) / (r * 1.3), 0, 1)
    paper = np.zeros_like(x) if small else np.clip((np.hypot(xo - 0.12, yo - 0.08) - 0.62) * 0.12, 0, 0.06) + shadow * 0.42
    return {"bright": (np.where(inside, value, paper) > B) & body, "dim": np.zeros_like(body), "groove": np.zeros_like(body)}


def coverage(src, n, ss=4):
    """Antialiased slab silhouette at pixel resolution, so the edge is smooth at any cell size."""
    _, _, u, v, _, _ = grid(n * ss, src)
    inside = (superellipse(u, v, src["exponent"]) < 1).astype(float)
    return inside.reshape(n, ss, n, ss).mean(axis=(1, 3)), u[::ss, ::ss], v[::ss, ::ss]


def band(src, rgba, v, alpha):
    if src["band"] is None:
        return
    top, fill, gap = src["band"]
    top_v, gap_v = (top - src["y0"]) / src["w"], gap / src["w"]
    n = rgba.shape[0]
    if n <= 32:
        # Keep the band at least three pixels tall so it still reads in the Dock's smallest sizes.
        top_v = min(top_v, 1 - 3 / (n * src["w"] / 1024))
        gap_v = 0
    rgba[(v >= top_v - gap_v) & (alpha > 0)] = src["fill"]
    rgba[(v >= top_v) & (alpha > 0)] = fill


def render(src, n):
    alpha, u, v = coverage(src, n)
    rgba = np.zeros((n, n, 4), np.uint8)
    rgba[alpha > 0] = src["fill"]
    r = max(src["r"], MIN_R[src["material"]].get(n, 0))
    if n <= 32:
        # Simplified mark: a solid stroke, antialiased, no dots.
        ss = 8
        _, _, _, _, fx, fy = grid(n * ss, src)
        best, *_ = distance(src, fx, fy)
        mark = (best < r).astype(float).reshape(n, ss, n, ss).mean(axis=(1, 3))
        mix = rgba[..., :3] * (1 - mark[..., None]) + src["ink"][:3] * mark[..., None]
        rgba[..., :3] = np.where(alpha[..., None] > 0, mix, rgba[..., :3]).astype(np.uint8)
    else:
        cell = CELL[n]
        layers = dots(src, n, cell, r)
        grow = lambda m: np.kron(m, np.ones((cell, cell), bool))
        gap = max(1, cell // 4) if cell >= 3 else 0
        yy, xx = np.mgrid[0:n, 0:n]
        dot = ((yy % cell) < cell - gap) & ((xx % cell) < cell - gap)
        inner = alpha > 0.5
        if src["material"] == "stone":
            rgba[grow(layers["groove"]) & inner] = [4, 4, 4, 255]
            rgba[grow(layers["dim"]) & dot & inner] = [78, 78, 78, 255]
        rgba[grow(layers["bright"]) & dot & inner] = src["ink"]
    band(src, rgba, v, alpha)
    rgba[..., 3] = (alpha * 255).round().astype(np.uint8)
    return rgba


def png(path, rgba):
    h, w, _ = rgba.shape
    raw = b"".join(b"\0" + rgba[i].tobytes() for i in range(h))
    chunk = lambda kind, data: struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0))
                     + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


def over(background, rgba):
    a = rgba[..., 3:4] / 255
    return (rgba[..., :3] * a + np.array(background) * (1 - a)).astype(np.uint8)


def sheet(path, images, background):
    """One row per variant at 16, 32, 128, 512 and 1024 px, at actual pixel size."""
    sizes, pad = [16, 32, 128, 512, 1024], 24
    width = sum(sizes) + pad * (len(sizes) + 1)
    height = len(images) * (1024 + pad) + pad
    out = np.zeros((height, width, 4), np.uint8)
    out[...] = list(background) + [255]
    for row, rendered in enumerate(images):
        x = pad
        for n in sizes:
            y = pad + row * (1024 + pad) + (1024 - n) // 2
            out[y:y + n, x:x + n, :3] = over(background, rendered[n])
            x += n + pad
    png(path, out)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("out", type=Path)
    parser.add_argument("--variant", action="append", choices=sorted(VARIANTS))
    parser.add_argument("--preview", action="store_true")
    args = parser.parse_args()
    chosen = args.variant or list(VARIANTS)
    rendered = {}
    for name in chosen:
        src = load(name)
        rendered[name] = {n: render(src, n) for n in sorted({s * k for s, k in ICONSET} | {1024})}
        iconset = args.out / f"{name}.iconset"
        iconset.mkdir(parents=True, exist_ok=True)
        for size, scale in ICONSET:
            suffix = "" if scale == 1 else "@2x"
            png(iconset / f"icon_{size}x{size}{suffix}.png", rendered[name][size * scale])
    if args.preview:
        preview = args.out / "preview"
        preview.mkdir(parents=True, exist_ok=True)
        for name in chosen:
            for n in [16, 32, 128, 512, 1024]:
                png(preview / f"{name}-{n}.png", rendered[name][n])
        images = [rendered[name] for name in chosen]
        sheet(preview / "on-dark.png", images, (30, 30, 30))
        sheet(preview / "on-light.png", images, (236, 236, 236))
    print(f"rendered {', '.join(chosen)} into {args.out}")


if __name__ == "__main__":
    main()
