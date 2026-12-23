# /// script
# requires-python = ">=3.11"
# dependencies = ["trimesh", "shapely", "manifold3d", "networkx", "scipy", "rtree"]
# ///
"""ボールの高さを上げるスペーサーを作る。基準(±0)はスペーサーなし(ボール受けを台座に直接載せた状態)。

    uv run tools/hardware/make_spacers.py <外形の元になる STL>

外形は元の STL の断面から取り、厚みと刻印だけを変える。
"""
import sys
from pathlib import Path

import trimesh
from manifold3d import CrossSection
from shapely.geometry import box
from shapely.geometry.polygon import orient
from shapely.ops import unary_union

OUT = Path(__file__).resolve().parents[2] / "hardware/case/stl"
HEIGHTS = (0.2, 0.4, 0.6, 0.8)
Z_BASE = 9.2                    # 台座の上面
LAYER = 0.2                     # 刻印の深さ = 1 層。+.2 は 1 層しかないので、文字を貫通させる
LABEL = (51.0, -71.77)          # 刻印の中心
W, H, S, GAP = 2.4, 4.0, 0.6, 0.7
SEG = {"2": "abged", "4": "fgbc", "6": "afgedc", "8": "abcdefg", "+": "gv", ".": "."}


def glyph(ch, x, y):
    ym = y + H / 2
    seg = {"a": (x, y + H - S, x + W, y + H), "d": (x, y, x + W, y + S), "g": (x, ym - S / 2, x + W, ym + S / 2),
           "f": (x, ym, x + S, y + H), "b": (x + W - S, ym, x + W, y + H), "e": (x, y, x + S, ym), "c": (x + W - S, y, x + W, ym),
           "v": (x + W / 2 - S / 2, ym - W / 2, x + W / 2 + S / 2, ym + W / 2), ".": (x, y, x + S, y + S)}
    return unary_union([box(*seg[c]) for c in SEG[ch]])


def label(text):
    widths = [S if c == "." else W for c in text]
    x, out = LABEL[0] - (sum(widths) + GAP * (len(text) - 1)) / 2, []
    for ch, w in zip(text, widths):
        out.append(glyph(ch, x, LABEL[1] - H / 2))
        x += w + GAP
    return unary_union(out)


def prism(shape, z0, z1):
    rings = [r for p in map(orient, getattr(shape, "geoms", [shape])) for r in (p.exterior, *p.interiors)]
    section = CrossSection([list(r.coords)[:-1] for r in rings])
    return section.extrude(z1 - z0).translate((0, 0, z0))


src = trimesh.load(sys.argv[1])
z = src.bounds[0][2] + 0.3      # 刻印のない下側で切る
path, to3d = src.section(plane_origin=(0, 0, z), plane_normal=(0, 0, 1)).to_2D(to_2D=trimesh.geometry.align_vectors((0, 0, 1), (0, 0, 1)))
outline, = path.polygons_full
for t in HEIGHTS:
    text = label(f"+{t:.1f}".replace("0.", "."))
    assert outline.buffer(-0.8).contains(text), "刻印が外形からはみ出す"
    cut = prism(text, Z_BASE + t - LAYER - (0.1 if t == LAYER else 0), Z_BASE + t + 1)
    mesh = (prism(outline, Z_BASE, Z_BASE + t) - cut).to_mesh()
    m = trimesh.Trimesh(mesh.vert_properties[:, :3], mesh.tri_verts)
    assert m.is_volume and len(m.split()) == 1 and abs(m.extents[2] - t) < 1e-4
    m.export(OUT / f"right_ball_spacer_plus{t}.stl")
    print(f"+{t}: {m.extents.round(2).tolist()} mm")
