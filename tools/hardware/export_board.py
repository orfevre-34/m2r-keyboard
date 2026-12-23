"""非公開の KiCad 基板から、公開してよい形状だけを書き出す(KiCad 付属の Python で実行する)。

    <KiCad>/bin/python.exe tools/hardware/export_board.py <非公開リポジトリのパス>

書き出すのは外形・取り付け穴・キー位置(hardware/pcb-outline/)と、組み立て図に描く部品の位置
(tools/build-guide/board.json)だけ。配線・ネット名・ビア・ピン割り当ては読み出さない。
座標は CAD と同じ(mm、+x が右、+y が奥)。ケースの STL / STEP とそのまま重なる。
"""
import json
import sys
from pathlib import Path

import pcbnew

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "hardware/pcb-outline"
KEY_CUTOUT = 14.0
KINDS = {"U1": "xiao", "ENC1": "encoder", "J1": "battery_connector", "J2": "sensor_connector", "SW1": "power_switch"}


def xy(p):
    return [round(pcbnew.ToMM(p.x), 3), round(-pcbnew.ToMM(p.y), 3)]


def outline(board):
    polys = pcbnew.SHAPE_POLY_SET()
    assert board.GetBoardPolygonOutlines(polys, False)
    assert polys.OutlineCount() == 1 and polys.HoleCount(0) == 0
    line = polys.Outline(0)
    return [xy(line.CPoint(i)) for i in range(line.PointCount())]


def read(path):
    board = pcbnew.LoadBoard(str(path))
    data = {"outline": outline(board), "holes": [], "keys": [], "diodes": [], "parts": []}
    for f in sorted(board.GetFootprints(), key=lambda f: f.GetReference()):
        ref, (x, y) = f.GetReference(), xy(f.GetPosition())
        item = {"ref": ref, "x": x, "y": y, "rot": round(f.GetOrientationDegrees(), 1)}
        if ref in KINDS:
            data["parts"].append(item | {"kind": KINDS[ref]})
        elif ref[0] == "H":
            data["holes"].append(item | {"d": 2.2})
        elif ref[0] == "D":
            data["diodes"].append(item)
        elif ref[:2] == "SW":
            data["keys"].append(item)
    return data


def square(key):
    from math import cos, radians, sin
    c, s, h = cos(radians(key["rot"])), sin(radians(key["rot"])), KEY_CUTOUT / 2
    return [[key["x"] + c * u - s * v, key["y"] + s * u + c * v] for u, v in ((-h, -h), (h, -h), (h, h), (-h, h))]


def write_dxf(path, d):
    rows = ["0", "SECTION", "2", "HEADER", "9", "$ACADVER", "1", "AC1009", "9", "$INSUNITS", "70", "4", "0", "ENDSEC",
            "0", "SECTION", "2", "ENTITIES"]

    def poly(layer, pts):
        rows.extend(["0", "POLYLINE", "8", layer, "66", "1", "70", "1"])
        for x, y in pts:
            rows.extend(["0", "VERTEX", "8", layer, "10", f"{x:.4f}", "20", f"{y:.4f}"])
        rows.extend(["0", "SEQEND"])

    poly("OUTLINE", d["outline"])
    for h in d["holes"]:
        rows.extend(["0", "CIRCLE", "8", "MOUNTING_HOLES", "10", str(h["x"]), "20", str(h["y"]), "40", str(h["d"] / 2)])
    for k in d["keys"]:
        poly("KEY_CUTOUTS_14MM", square(k))
    path.write_text("\n".join([*rows, "0", "ENDSEC", "0", "EOF", ""]), newline="\n")


def write_svg(path, d):
    xs, ys = zip(*d["outline"])
    x0, y1, m = min(xs), max(ys), 2
    w, h = max(xs) - x0 + 2 * m, y1 - min(ys) + 2 * m

    def pts(p):
        return " ".join(f"{x - x0 + m:.3f},{y1 - y + m:.3f}" for x, y in p)

    body = [f'<polygon points="{pts(d["outline"])}"/>']
    body += [f'<circle cx="{k["x"] - x0 + m:.3f}" cy="{y1 - k["y"] + m:.3f}" r="{k["d"] / 2}"/>' for k in d["holes"]]
    body += [f'<polygon points="{pts(square(k))}"/>' for k in d["keys"]]
    path.write_text(f'<svg xmlns="http://www.w3.org/2000/svg" width="{w:.3f}mm" height="{h:.3f}mm" viewBox="0 0 {w:.3f} {h:.3f}">\n'
                    '<rect width="100%" height="100%" fill="#fff"/>\n<g fill="none" stroke="#17282f" stroke-width=".25">\n'
                    + "\n".join(body) + "\n</g>\n</svg>\n", newline="\n")


src, boards = Path(sys.argv[1]), {}
for side in ("left", "right"):
    boards[side] = d = read(src / f"kicad/m2r_{side}/m2r_{side}.kicad_pcb")
    write_dxf(OUT / f"m2r_{side}_outline.dxf", d)
    write_svg(OUT / f"m2r_{side}_outline.svg", d)
    print(side, {k: len(v) for k, v in d.items()})
(ROOT / "tools/build-guide/board.json").write_text(json.dumps(boards, separators=(",", ":")) + "\n", newline="\n")
