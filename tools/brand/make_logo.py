"""Draws the Mobius logo concepts and the wordmark as plain SVG (no fonts, no text elements).

    py tools/brand/make_logo.py out_dir

Every shape is computed here, so the geometry is exact and can be regenerated.
"""
from __future__ import annotations

import math
import sys
from pathlib import Path

INK = "#0f1424"


def fmt(v: float) -> str:
    return f"{v:.2f}".rstrip("0").rstrip(".")


def poly(points, close=False) -> str:
    d = "M" + " L".join(f"{fmt(x)} {fmt(y)}" for x, y in points)
    return d + (" Z" if close else "")


def svg(view_w: float, view_h: float, body: str, title: str) -> str:
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {fmt(view_w)} {fmt(view_h)}" role="img" aria-label="{title}">'
            f"<title>{title}</title>{body}</svg>\n")


def stroke(d: str, w: float, color: str = INK, cap: str = "round", join: str = "round") -> str:
    return (f'<path d="{d}" fill="none" stroke="{color}" stroke-width="{fmt(w)}" '
            f'stroke-linecap="{cap}" stroke-linejoin="{join}"/>')


def _seg_hit(p1, p2, p3, p4) -> bool:
    d = (p2[0] - p1[0]) * (p4[1] - p3[1]) - (p2[1] - p1[1]) * (p4[0] - p3[0])
    if abs(d) < 1e-9:
        return False
    ua = ((p3[0] - p1[0]) * (p4[1] - p3[1]) - (p3[1] - p1[1]) * (p4[0] - p3[0])) / d
    ub = ((p3[0] - p1[0]) * (p2[1] - p1[1]) - (p3[1] - p1[1]) * (p2[0] - p1[0])) / d
    return 0 <= ua <= 1 and 0 <= ub <= 1


# ------------------------------------------------------------------ A: trefoil loop
def trefoil_points(w: float, n: int = 720, margin: float = 24.0):
    ts = [2 * math.pi * i / n for i in range(n + 1)]
    raw = [(math.sin(t) + 2 * math.sin(2 * t), -(math.cos(t) - 2 * math.cos(2 * t))) for t in ts]
    # turn the knot so one lobe points straight up (three-fold symmetry about the vertical axis)
    tip = max(raw, key=lambda p: p[0] ** 2 + p[1] ** 2)
    rot = -math.pi / 2 - math.atan2(tip[1], tip[0])
    c, s_ = math.cos(rot), math.sin(rot)
    raw = [(x * c - y * s_, x * s_ + y * c) for x, y in raw]
    xs, ys = [p[0] for p in raw], [p[1] for p in raw]
    span = max(max(xs) - min(xs), max(ys) - min(ys))
    s = (256 - 2 * margin - w) / span
    cx, cy = (max(xs) + min(xs)) / 2, (max(ys) + min(ys)) / 2
    return [(128 + (x - cx) * s, 128 + (y - cy) * s + 3) for x, y in raw]   # +3: optical centre


def trefoil(color=INK, w=26.0, gap_factor=0.78) -> str:
    """One continuous line with three lobes. At each of the three crossings one strand passes under the other."""
    pts = trefoil_points(w)
    n = len(pts) - 1
    crossings = []
    for i in range(n):
        for j in range(i + 20, n):
            if j - i > n - 20:
                continue
            if _seg_hit(pts[i], pts[i + 1], pts[j], pts[j + 1]):
                crossings.append((i, j))
    params = sorted([c[0] for c in crossings] + [c[1] for c in crossings])
    under = params[1::2]                      # alternate over, under, over... along the curve
    length = sum(math.dist(pts[k], pts[k + 1]) for k in range(n))
    gap = max(1, int(round(w * gap_factor / (length / n))))
    cut = set()
    for u in under:
        for k in range(u - gap, u + gap + 1):
            cut.add(k % n)
    runs, cur = [], []
    start = min(cut)                          # begin inside a gap, so no run is split where the curve closes
    for step in range(n + 1):
        k = (start + step) % n
        if k in cut:
            if cur:
                runs.append(cur)
                cur = []
        else:
            cur.append(pts[k])
    if cur:
        runs.append(cur)
    return "".join(stroke(poly(r[::2] + [r[-1]]), w, color, cap="butt") for r in runs if len(r) > 2)


# ------------------------------------------------------------------ B: linked M
def linked_m(color=INK, w=30.0) -> str:
    top, base = 52, 204
    left = [(44, base), (100, top), (156, base)]
    right = [(100, base), (156, top), (212, base)]
    cxp, cyp = 128, (top + base) / 2
    L = math.dist(right[0], right[1])
    g = w * 0.95
    ux, uy = (right[1][0] - right[0][0]) / L, (right[1][1] - right[0][1]) / L
    lower = (cxp - ux * g, cyp - uy * g)
    upper = (cxp + ux * g, cyp + uy * g)
    body = stroke(poly(left), w, color, cap="butt", join="miter")
    body += stroke(poly([right[0], lower]), w, color, cap="butt", join="miter")
    body += stroke(poly([upper, right[1], right[2]]), w, color, cap="butt", join="miter")
    return body


# ------------------------------------------------------------------ C: handoff ring
def handoff(color=INK, w=24.0) -> str:
    body = ""
    for k in range(3):
        a0 = math.radians(90 + 120 * k)
        pts = []
        for i in range(0, 121):
            f = i / 120
            a = a0 - math.radians(150) * f
            r = 96 - 34 * f
            pts.append((128 + r * math.cos(a), 128 - r * math.sin(a)))
        body += stroke(poly(pts), w, color)
    return body


# ------------------------------------------------------------------ wordmark
def wordmark(color=INK, x0=0.0, cap=110.0, w=20.0, track=26.0, base_y=183.0):
    top = base_y - cap
    t, b, mid = top + w / 2, base_y - w / 2, (top + base_y) / 2
    parts, x = [], x0

    def add(d, cap_style="butt", join="miter"):
        parts.append(stroke(d, w, color, cap=cap_style, join=join))

    # M
    W = 104
    add(poly([(x + w / 2, base_y), (x + w / 2, t), (x + W / 2, mid + 14), (x + W - w / 2, t), (x + W - w / 2, base_y)]))
    x += W + track
    # O
    r = (cap - w) / 2
    parts.append(f'<circle cx="{fmt(x + cap / 2)}" cy="{fmt(mid)}" r="{fmt(r)}" fill="none" stroke="{color}" stroke-width="{fmt(w)}"/>')
    x += cap + track
    # B
    r1 = (mid - t) / 2
    r2 = (b - mid) / 2
    xl = x + w / 2
    d = (f"M{fmt(xl)} {fmt(base_y)} V{fmt(t)} H{fmt(xl + 40)} A{fmt(r1)} {fmt(r1)} 0 0 1 {fmt(xl + 40)} {fmt(mid)} H{fmt(xl)} "
         f"M{fmt(xl)} {fmt(mid)} H{fmt(xl + 46)} A{fmt(r2)} {fmt(r2)} 0 0 1 {fmt(xl + 46)} {fmt(b)} H{fmt(xl - w / 2)}")
    add(d)
    x += 46 + r2 + w + track
    # I
    add(poly([(x + w / 2, top), (x + w / 2, base_y)]))
    x += w + track
    # U
    W = 92
    ru = (W - w) / 2
    d = (f"M{fmt(x + w / 2)} {fmt(top)} V{fmt(b - ru)} A{fmt(ru)} {fmt(ru)} 0 0 0 {fmt(x + W - w / 2)} {fmt(b - ru)} V{fmt(top)}")
    add(d)
    x += W + track
    # S: two stacked circles traced as one line
    rs = (b - t) / 4
    cxs = x + rs + w / 2
    c1, c2 = t + rs, b - rs
    pts = []
    for i in range(0, 61):                                  # top bowl: from upper right, over the top, down to the middle
        a = math.radians(25 + (270 - 25) * i / 60)
        pts.append((cxs + rs * math.cos(a), c1 - rs * math.sin(a)))
    for i in range(1, 61):                                  # bottom bowl: from the middle, round the right, to lower left
        a = math.radians(90 - (90 + 155) * i / 60)
        pts.append((cxs + rs * math.cos(a), c2 - rs * math.sin(a)))
    add(poly(pts), join="round")
    x += 2 * rs + w
    return "".join(parts), x - x0


def lockup(mark_body: str, color=INK, title="Mobius") -> str:
    words, width = wordmark(color, x0=256 + 44)
    return svg(256 + 44 + width + 14, 256, mark_body + words, title)


INDIGO, INDIGO_DARK_BG, WHITE, BLACK = "#4f54e0", "#7b84ff", "#ffffff", "#000000"


def kit(out: Path) -> None:
    """The final logo files: symbol, lockups, one-colour, reversed, app icon, favicon."""
    out.mkdir(parents=True, exist_ok=True)
    files = {
        "mobius-symbol.svg": svg(256, 256, trefoil(INDIGO), "Mobius"),
        "mobius-symbol-black.svg": svg(256, 256, trefoil(BLACK), "Mobius"),
        "mobius-symbol-white.svg": svg(256, 256, trefoil(WHITE), "Mobius"),
        "mobius-symbol-on-dark.svg": svg(256, 256, trefoil(INDIGO_DARK_BG), "Mobius"),
        "mobius-wordmark.svg": svg(wordmark()[1] + 14, 256, wordmark()[0], "Mobius"),
    }
    words, width = wordmark(INK, x0=256 + 44)
    files["mobius-lockup.svg"] = svg(256 + 44 + width + 14, 256, trefoil(INDIGO) + words, "Mobius")
    words_w, _ = wordmark(WHITE, x0=256 + 44)
    files["mobius-lockup-on-dark.svg"] = svg(256 + 44 + width + 14, 256, trefoil(INDIGO_DARK_BG) + words_w, "Mobius")
    words_b, _ = wordmark(BLACK, x0=256 + 44)
    files["mobius-lockup-black.svg"] = svg(256 + 44 + width + 14, 256, trefoil(BLACK) + words_b, "Mobius")
    # app icon and favicon: white knot on an indigo tile; the favicon uses a heavier small-size cut
    tile = lambda size, rx, knot: (f'<rect width="{size}" height="{size}" rx="{rx}" fill="{INDIGO}"/>'
                                   f'<g transform="translate({size * 0.17:.2f} {size * 0.17:.2f}) scale({size * 0.66 / 256:.5f})">{knot}</g>')
    files["mobius-app-icon.svg"] = svg(512, 512, tile(512, 112, trefoil(WHITE)), "Mobius")
    files["favicon.svg"] = svg(256, 256, tile(256, 56, trefoil(WHITE, w=36, gap_factor=0.7)), "Mobius")
    for name, text in files.items():
        (out / name).write_text(text, encoding="utf-8")
    # the console's inline mark follows the text colour
    (out / "console-mark.txt").write_text(
        f'<svg viewBox="0 0 256 256" aria-hidden="true">{trefoil("currentColor", w=30)}</svg>', encoding="utf-8")
    print("kit:", sorted(files))


if __name__ == "__main__":
    if sys.argv[1] == "kit":
        kit(Path(sys.argv[2]))
        sys.exit(0)
    out = Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    for key, fn in (("a-trefoil", trefoil), ("b-linked-m", linked_m), ("c-handoff", handoff)):
        (out / f"{key}-symbol.svg").write_text(svg(256, 256, fn(), "Mobius"), encoding="utf-8")
        (out / f"{key}-lockup.svg").write_text(lockup(fn()), encoding="utf-8")
    words, width = wordmark()
    (out / "wordmark.svg").write_text(svg(width + 4, 256, words, "Mobius"), encoding="utf-8")
    print("wrote", sorted(p.name for p in out.glob("*.svg")))
