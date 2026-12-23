"""センサー基板の見た目(外形・銅箔・はんだ面・印刷・部品位置)を sensor_board.json に書き出す。

元データは siderakb/pmw3610-pcb(CERN-OHL-P-2.0)。KiCad 付属の Python で実行する。
    uv run python tools/build-guide/export_sensor_board.py <pmw3610_pcb.kicad_pcb>
"""
import json
import sys
from pathlib import Path

import pcbnew

b = pcbnew.LoadBoard(sys.argv[1])
c = b.GetBoardEdgesBoundingBox().GetCenter()
P = lambda p: [round(pcbnew.ToMM(p.x - c.x), 2), round(-pcbnew.ToMM(p.y - c.y), 2)]
TOL = pcbnew.FromMM(.01)


def rings(polys):
    polys.Simplify()
    out = []
    for i in range(polys.OutlineCount()):
        for ch in (polys.Outline(i), *(polys.Hole(i, j) for j in range(polys.HoleCount(i)))):
            pts = [P(ch.CPoint(k)) for k in range(ch.PointCount())]
            pts = [p for k, p in enumerate(pts) if p != pts[k - 1]]
            if len(pts) > 2:
                out.append(pts)
    return out


def layer(copper, mask, silk):
    cu, ma, si = (pcbnew.SHAPE_POLY_SET() for _ in range(3))
    for t in b.GetTracks():
        if t.IsOnLayer(copper):
            t.TransformShapeToPolygon(cu, copper, 0, TOL, pcbnew.ERROR_INSIDE)
    for z in b.Zones():
        if z.IsOnLayer(copper) and not z.GetIsRuleArea():
            cu.Append(z.GetFilledPolysList(copper))
    texts = [d for d in b.GetDrawings() if d.GetLayer() == silk]
    for f in b.GetFootprints():
        texts += [g for g in f.GraphicalItems() if g.GetLayer() == silk]
        texts += [t for t in (f.Reference(), f.Value()) if t.GetLayer() == silk and t.IsVisible()]
        for p in f.Pads():
            if p.IsOnLayer(mask) and not f.GetReference().startswith("H"):
                p.TransformShapeToPolygon(ma, copper, 0, TOL, pcbnew.ERROR_INSIDE)
    for t in texts:
        if hasattr(t, "TransformTextToPolySet"):
            t.TransformTextToPolySet(si, 0, TOL, pcbnew.ERROR_INSIDE)
        else:
            t.TransformShapeToPolygon(si, silk, 0, TOL, pcbnew.ERROR_INSIDE)
    return {"copper": rings(cu), "pads": rings(ma), "silk": rings(si)}


edge = pcbnew.SHAPE_POLY_SET()
b.GetBoardPolygonOutlines(edge, True)
drills = [[*P(p.GetPosition()), round(pcbnew.ToMM(p.GetDrillSize().x), 2)] for f in b.GetFootprints() for p in f.Pads() if p.GetDrillSize().x]
data = {
    "source": "https://github.com/siderakb/pmw3610-pcb (CERN-OHL-P-2.0)",
    "edge": rings(edge), "drills": drills,
    "front": layer(pcbnew.F_Cu, pcbnew.F_Mask, pcbnew.F_SilkS), "back": layer(pcbnew.B_Cu, pcbnew.B_Mask, pcbnew.B_SilkS),
    "parts": [{"ref": f.GetReference(), "at": P(f.GetPosition()), "rot": f.GetOrientationDegrees()} for f in b.GetFootprints() if f.GetReference()[0] in "CRU"],
}
out = Path(__file__).with_name("sensor_board.json")
out.write_text(json.dumps(data, separators=(",", ":")), encoding="utf-8", newline="\n")
print(out.stat().st_size, {k: (len(v) if isinstance(v, list) else {a: len(q) for a, q in v.items()} if isinstance(v, dict) else v) for k, v in data.items()})
