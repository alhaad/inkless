#!/usr/bin/env python3
"""
Extract official Survey of India 1:16M state/UT vector polygons from
`pdf2svg` output of Survey of India's `1_16-state boundary.pdf` into a clean,
ISO 3166-2:IN tagged base SVG for `library/maps/india_political.svg`.
"""
import json
import math
import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

SRC_SVG = Path(sys.argv[1]) if len(sys.argv) > 1 else Path("/tmp/soi/india_1_16_boundary.svg")
OUT_SVG = Path(sys.argv[2]) if len(sys.argv) > 2 else Path("library/maps/india_political.svg")

# Official 36 States & Union Territories of India with ISO 3166-2:IN codes,
# official Survey of India 1:16M index ranges (verified against pdftotext labels),
# and administrative metadata.
REGIONS = [
    # (iso_id, code, name, kind, capital, start_idx, end_idx_inclusive)
    # Note: indices are in the 0.36 stroke-width body path array of india_1_16_boundary.svg
    ("IN-AN", "AN", "Andaman and Nicobar Islands", "ut", "Sri Vijaya Puram", 361, 625),
    ("IN-AP", "AP", "Andhra Pradesh", "state", "Amaravati", 626, 630),
    ("IN-AR", "AR", "Arunachal Pradesh", "state", "Itanagar", 631, 631),
    ("IN-AS", "AS", "Assam", "state", "Dispur", 632, 633),
    ("IN-BR", "BR", "Bihar", "state", "Patna", 634, 634),
    ("IN-CH", "CH", "Chandigarh", "ut", "Chandigarh", 635, 635),
    ("IN-CT", "CT", "Chhattisgarh", "state", "Raipur", 636, 636),
    ("IN-DH", "DH", "Dadra and Nagar Haveli and Daman and Diu", "ut", "Daman", 637, 637),
    ("IN-DL", "DL", "Delhi", "ut", "New Delhi", 638, 638),
    ("IN-GA", "GA", "Goa", "state", "Panaji", 643, 643),
    ("IN-GJ", "GJ", "Gujarat", "state", "Gandhinagar", 644, 659),
    ("IN-HR", "HR", "Haryana", "state", "Chandigarh", 660, 661),
    ("IN-HP", "HP", "Himachal Pradesh", "state", "Shimla", 662, 662),
    ("IN-JK", "JK", "Jammu and Kashmir", "ut", "Srinagar / Jammu", 663, 663),
    ("IN-JH", "JH", "Jharkhand", "state", "Ranchi", 664, 664),
    ("IN-KA", "KA", "Karnataka", "state", "Bengaluru", 665, 672),
    ("IN-KL", "KL", "Kerala", "state", "Thiruvananthapuram", 674, 674),
    ("IN-LA", "LA", "Ladakh", "ut", "Leh", 676, 676),
    ("IN-LD", "LD", "Lakshadweep", "ut", "Kavaratti", 677, 677),
    ("IN-MP", "MP", "Madhya Pradesh", "state", "Bhopal", 678, 682),
    ("IN-MH", "MH", "Maharashtra", "state", "Mumbai", 684, 688),
    ("IN-MN", "MN", "Manipur", "state", "Imphal", 689, 689),
    ("IN-ML", "ML", "Meghalaya", "state", "Shillong", 690, 690),
    ("IN-MZ", "MZ", "Mizoram", "state", "Aizawl", 691, 691),
    ("IN-NL", "NL", "Nagaland", "state", "Kohima", 692, 692),
    ("IN-OR", "OR", "Odisha", "state", "Bhubaneswar", 693, 710),
    ("IN-PY", "PY", "Puducherry", "ut", "Puducherry", 711, 711),
    ("IN-PB", "PB", "Punjab", "state", "Chandigarh", 712, 712),
    ("IN-RJ", "RJ", "Rajasthan", "state", "Jaipur", 713, 715),
    ("IN-SK", "SK", "Sikkim", "state", "Gangtok", 716, 716),
    ("IN-TN", "TN", "Tamil Nadu", "state", "Chennai", 717, 756),
    ("IN-TG", "TG", "Telangana", "state", "Hyderabad", 757, 757),
    ("IN-TR", "TR", "Tripura", "state", "Agartala", 758, 758),
    ("IN-UT", "UT", "Uttarakhand", "state", "Dehradun", 759, 759),
    ("IN-UP", "UP", "Uttar Pradesh", "state", "Lucknow", 760, 762),
    ("IN-WB", "WB", "West Bengal", "state", "Kolkata", 763, 801),
]


def parse_matrix(s):
    m = re.search(r"matrix\(([^)]+)\)", s or "")
    if not m:
        return (1.0, 0.0, 0.0, 1.0, 0.0, 0.0)
    return tuple(float(v) for v in re.split(r"[,\s]+", m.group(1).strip()))


def apply_m(m, x, y):
    a, b, c, d, e, f = m
    return (a * x + c * y + e, b * x + d * y + f)


def split_subpaths(d, mat):
    subs = []
    for chunk in re.split(r"(?=[Mm])", d.strip()):
        chunk = chunk.strip()
        if not chunk:
            continue
        nums = [float(x) for x in re.findall(r"-?\d+(?:\.\d+)?", chunk)]
        if len(nums) >= 6:
            pts = [apply_m(mat, nums[i], nums[i + 1]) for i in range(0, len(nums) - 1, 2)]
            # Drop duplicate closing vertex if equal to start
            if len(pts) > 2 and math.hypot(pts[0][0] - pts[-1][0], pts[0][1] - pts[-1][1]) < 1e-4:
                pts.pop()
            if len(pts) >= 3:
                subs.append(pts)
    return subs


def poly_area(pts):
    n = len(pts)
    return abs(sum(pts[i][0] * pts[(i + 1) % n][1] - pts[(i + 1) % n][0] * pts[i][1] for i in range(n))) / 2.0


def rdp_open(pts, tol):
    if len(pts) <= 2:
        return pts
    tol_sq = tol * tol
    stack = [(0, len(pts) - 1)]
    keep = [False] * len(pts)
    keep[0] = True
    keep[-1] = True
    while stack:
        i0, i1 = stack.pop()
        ax, ay = pts[i0]
        bx, by = pts[i1]
        dx, dy = bx - ax, by - ay
        len_sq = dx * dx + dy * dy
        max_d = -1.0
        idx = i0
        for k in range(i0 + 1, i1):
            px, py = pts[k]
            if len_sq < 1e-12:
                d = (px - ax) ** 2 + (py - ay) ** 2
            else:
                t = max(0.0, min(1.0, ((px - ax) * dx + (py - ay) * dy) / len_sq))
                cx, cy = ax + t * dx, ay + t * dy
                d = (px - cx) ** 2 + (py - cy) ** 2
            if d > max_d:
                max_d = d
                idx = k
        if max_d > tol_sq and idx != i0:
            keep[idx] = True
            stack.append((i0, idx))
            stack.append((idx, i1))
    return [pts[i] for i, k in enumerate(keep) if k]


def rdp_closed(pts, tol):
    if len(pts) <= 4:
        return pts
    # Split ring at farthest point from pts[0] so seam doesn't drift
    p0 = pts[0]
    far = max(range(1, len(pts)), key=lambda i: (pts[i][0] - p0[0]) ** 2 + (pts[i][1] - p0[1]) ** 2)
    a = rdp_open(pts[: far + 1], tol)
    b = rdp_open(pts[far:] + [pts[0]], tol)
    out = a[:-1] + b[:-1]
    return out if len(out) >= 3 else pts


def fmt(v):
    s = f"{v:.1f}"
    return s[:-2] if s.endswith(".0") else s


def subpaths_to_d(subpaths, sx, sy, ox, oy):
    parts = []
    for pts in subpaths:
        cmds = []
        for idx, (x, y) in enumerate(pts):
            nx = (x - ox) * sx
            ny = (y - oy) * sy
            prefix = "M" if idx == 0 else "L"
            cmds.append(f"{prefix}{fmt(nx)},{fmt(ny)}")
        parts.append(" ".join(cmds) + " Z")
    return " ".join(parts)


def main():
    tree = ET.parse(SRC_SVG)
    root = tree.getroot()
    defs = root.find("{http://www.w3.org/2000/svg}defs")
    defs_paths = set(defs.iter("{http://www.w3.org/2000/svg}path")) if defs is not None else set()
    body_paths = [
        p for p in root.iter("{http://www.w3.org/2000/svg}path")
        if p not in defs_paths and p.attrib.get("stroke-width") == "0.36"
    ]
    print(f"Loaded {len(body_paths)} official 0.36-stroke paths from {SRC_SVG}")

    # Extract all regions and compute global bounding box
    region_subpaths = {}
    all_xs, all_ys = [], []

    for iso_id, code, name, kind, capital, i0, i1 in REGIONS:
        subs = []
        seen_rings = set()
        for idx in range(i0, min(i1 + 1, len(body_paths))):
            p = body_paths[idx]
            mat = parse_matrix(p.attrib.get("transform"))
            for ring in split_subpaths(p.attrib.get("d", ""), mat):
                area = poly_area(ring)
                # Filter microscopic noise specks (<0.08 sq pt) unless it's a tiny UT
                min_area = 0.015 if code in ("LD", "PY", "DH", "CH") else 0.25
                if area < min_area:
                    continue
                xs = [pt[0] for pt in ring]
                ys = [pt[1] for pt in ring]
                sig = (round(sum(xs) / len(xs), 1), round(sum(ys) / len(ys), 1), round(area, 2))
                if sig in seen_rings:
                    continue
                seen_rings.add(sig)
                tol = 0.16 if code in ("DL", "CH", "GA", "PY", "DH", "LD", "SK") else 0.42
                simp = rdp_closed(ring, tol)
                subs.append((area, simp))
                for x, y in simp:
                    all_xs.append(x)
                    all_ys.append(y)
        # Keep largest subpaths first (cap tiny island clutter for AN to top 24 visible islands)
        subs.sort(key=lambda t: -t[0])
        if code == "AN":
            subs = subs[:24]
        elif code == "WB":
            subs = subs[:10]
        elif code == "GJ":
            subs = subs[:6]
        elif code == "TN":
            subs = subs[:5]
        region_subpaths[iso_id] = [s for _, s in subs]

    # Also extract national mainland outline (p[360])
    nat_subs = []
    mat_nat = parse_matrix(body_paths[360].attrib.get("transform"))
    for ring in split_subpaths(body_paths[360].attrib.get("d", ""), mat_nat):
        if poly_area(ring) > 10.0:
            nat_subs.append(rdp_closed(ring, 0.42))

    # Normalize into crisp 800 x 900 canvas with balanced margins
    min_x, max_x = min(all_xs), max(all_xs)
    min_y, max_y = min(all_ys), max(all_ys)
    src_w = max_x - min_x
    src_h = max_y - min_y
    canvas_w, canvas_h = 800.0, 900.0
    pad_x, pad_y = 56.0, 56.0
    scale = min((canvas_w - 2 * pad_x) / src_w, (canvas_h - 2 * pad_y) / src_h)
    ox = min_x - ((canvas_w - src_w * scale) / 2.0) / scale
    oy = min_y - ((canvas_h - src_h * scale) / 2.0) / scale

    lines = [
        '<?xml version="1.0" encoding="UTF-8"?>',
        '<svg xmlns="http://www.w3.org/2000/svg"',
        '     xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape"',
        '     xmlns:sodipodi="http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd"',
        '     id="india_political_base" width="800" height="900" viewBox="0 0 800 900">',
        '  <title>Political Map of India — Base SVG (Survey of India 1:16M)</title>',
        '  <desc>Authoritative political boundaries of India (28 States and 8 Union Territories, ISO 3166-2:IN IDs). Derived from Survey of India official 1:16M Outline Map with State Boundaries (surveyofindia.gov.in).</desc>',
        '  <defs id="defs_base" />',
        '  <g id="layer_backdrop" inkscape:groupmode="layer" inkscape:label="Backdrop">',
        '    <rect id="ocean_bg" x="0" y="0" width="800" height="900" fill="#f8fafc" />',
        '  </g>',
        '  <g id="layer_states" inkscape:groupmode="layer" inkscape:label="States and UTs">',
    ]

    total_pts = 0
    for iso_id, code, name, kind, capital, _, _ in REGIONS:
        subs = region_subpaths[iso_id]
        assert subs, f"Missing geometry for {iso_id} ({name})"
        total_pts += sum(len(s) for s in subs)
        d = subpaths_to_d(subs, scale, scale, ox, oy)
        default_fill = "#cbd5e1" if kind == "ut" else "#e2e8f0"
        lines.append(
            f'    <path id="{iso_id}" class="{kind}" data-code="{code}" '
            f'data-name="{name}" data-capital="{capital}" data-type="{kind}" '
            f'fill="{default_fill}" stroke="#475569" stroke-width="0.9" stroke-linejoin="round" '
            f'd="{d}" />'
        )

    lines.append('  </g>')
    lines.append('  <g id="layer_national_border" inkscape:groupmode="layer" inkscape:label="International Boundary">')
    nat_d = subpaths_to_d(nat_subs, scale, scale, ox, oy)
    lines.append(
        f'    <path id="india_border" class="national-border" fill="none" stroke="#0f172a" '
        f'stroke-width="1.5" stroke-linejoin="round" d="{nat_d}" />'
    )
    lines.append('  </g>')
    lines.append('</svg>')

    OUT_SVG.parent.mkdir(parents=True, exist_ok=True)
    svg_out = "\n".join(lines) + "\n"
    OUT_SVG.write_text(svg_out, encoding="utf-8")
    print(f"Wrote {OUT_SVG}: {len(REGIONS)} regions, {total_pts} simplified vertices, {len(svg_out)/1024:.1f} KB")

if __name__ == "__main__":
    main()
