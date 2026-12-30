# /// script
# requires-python = ">=3.11,<3.13"
# dependencies = ["build123d"]
# ///
"""nRF52840 Dongle (PCA10059) 用ケース。

    uv run hardware/dongle-case/dongle_case.py

座標系は基板の製造データ (PCA10059 2.1.1) と同じ。単位は mm。
  X: アンテナ端 = 0、USB 端子の先端 = 46.04 / Y: 基板の中心 = 0 / Z: 基板の部品面 = 0
"""
import math
import re
import sys
import zipfile
from pathlib import Path

from build123d import *

HERE = Path(__file__).resolve().parent
LOGO_SVG = HERE.parents[1] / "assets/logo/m2r-mark.svg"
OUT = HERE / "out"

# --- 基板 (Gerber GM1、Pick and Place、部品のデータシート) ---
PCB_T = 1.9                # 実測 (設計データの層構成では約 2.0)
PCB_HALF_W, USB_HALF_W = 7.62, 6.01
TAPER_X0, TAPER_X1, PCB_LEN = 30.03, 31.64, 46.04
SW1 = (10.617, 2.870)      # 上面から押すスイッチ
SW1_H = 2.5
SW2_Y = 2.870              # RESET。アンテナ側から +X 方向に押す
SW2_TIP_X = 5.088          # RESET の操作部の先端 (データシートの寸法。写真からの実測は約 5.4)
LEDS = [(28.194, 4.064), (28.194, -4.064)]

# --- ケース ---
CLR = 0.2                  # 基板の周囲のすき間
WALL = 1.4
FLOOR = 1.2
CEIL_Z = 2.9               # 天井の内面
TOP_Z = 4.2                # ケースの上面
FRONT_X = 33.9             # これより先は USB ポートに入る (12.1 mm)
BOTTOM_Z = -PCB_T - FLOOR
HOLD_GAP = 0.12            # 基板を押さえる面と基板のすき間
FIT = 0.1                  # ふたと本体のすき間
SLIDE_FIT = 0.05           # ふたの前後のずれを止める面のすき間
EDGE = 0.6                 # 外周の面取り

TABS_X = [(3.0, 11.0), (21.0, 29.0)]
TAB_T = 0.7                # PLA で折れないように、薄く・たわむ部分を長く・掛かりを浅くしている
SNAP = 0.15                # 爪が本体の壁に入る深さ
SNAP_Z = 0.5

LOGO_SCALE = 0.026         # ロゴの丸の半径 64 -> 1.66 mm
LOGO_DEPTH = 0.4           # ロゴを彫り込む深さ
BTN_CLR = 0.15
BTN_FLANGE_R, BTN_FLANGE_T = 2.3, 0.7
BTN_GAP = 0.15
BTN_PROUD = 0.4            # ボタンが上面から出る高さ

# RESET ボタン。本体の端面の切り欠きに上から落とし込み、ふたで閉じ込める
RST_Y0, RST_Y1 = 1.65, 6.15    # 指で押す面の幅。ふたの後端の板 (Y <= 0.5) を避けて片側に寄せている
RST_Z0, RST_Z1 = 0.25, 2.75    # 基板の部品面とふたの天井の間
RST_LIP_Z = -1.0               # 押す面の下端。基板の端より外側なので、部品面より下まで広げられる
RST_CLR = 0.15
RST_GAP = 0.24                 # 押していないときの、操作部とのすき間
RST_PROUD = 0.4                # 端面から出る高さ
RST_LIP_T = 0.9
RST_EXTRA = (1.0, 2.0)          # 試作用に、押す面を外側へさらに出した版


def outline(off, x_end):
    """基板の外形を off だけ広げ、x_end で切った多角形"""
    k = off * math.tan(math.radians(22.5))
    a, b = PCB_HALF_W + off, USB_HALF_W + off
    right = [(-off, -a), (TAPER_X0 + k, -a), (TAPER_X1 + k, -b), (x_end, -b)]
    return Polygon(*right, *[(x, -y) for x, y in reversed(right)], align=None)


def box(x0, x1, y0, y1, z0, z1):
    return Pos((x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2) * Box(x1 - x0, y1 - y0, z1 - z0)


def prism(face, z0, z1):
    return Pos(0, 0, z0) * extrude(face, z1 - z0, dir=(0, 0, 1))


def cyl(x, y, r, z0, z1):
    return Pos(x, y, (z0 + z1) / 2) * Cylinder(r, z1 - z0)


def shell(z0, z1):
    s = prism(outline(CLR + WALL, FRONT_X), z0, z1)
    corners = s.edges().filter_by(Axis.Z)
    s = fillet(corners.group_by(Axis.X)[0], 2.5)
    return fillet(s.edges().filter_by(Axis.Z).group_by(Axis.X)[-1], 1.0)


def ridge(x0, x1, side, grow=0.0):
    """爪 (grow=0) と、それを受ける溝 (grow>0)"""
    y0 = PCB_HALF_W + CLR - FIT
    y1 = PCB_HALF_W + CLR + SNAP + grow
    h = (y1 - y0) + grow
    pts = [(y0, SNAP_Z - h), (y1, SNAP_Z), (y0, SNAP_Z + h)]
    wire = Polyline(*[(x0 - grow, side * y, z) for y, z in pts], close=True)
    return extrude(make_face(wire), x1 - x0 + 2 * grow, dir=(1, 0, 0))


def logo(z0, z1, at=SW1, flip=False):
    """ロゴの m。丸が at (スイッチ) の真上に来るように置く。USB を左 (flip なら右) にしたとき正立する。"""
    svg = LOGO_SVG.read_text(encoding="utf-8")
    cx, cy, r = (float(re.search(rf'\b{k}="([\d.]+)"', svg.split("<circle")[1])[1]) for k in ("cx", "cy", "r"))
    k = -LOGO_SCALE if flip else LOGO_SCALE
    put = lambda p: (at[0] + (cx - p[0]) * k, at[1] + (p[1] - cy) * k)
    tok = re.findall(r"[A-Za-z]|-?\d+(?:\.\d+)?", re.search(r'\bd="([^"]+)"', svg)[1])
    faces, edges, cmd, i = [], [], "", 0
    cur = start = (0.0, 0.0)

    def num():
        nonlocal i
        i += 1
        return float(tok[i - 1])

    while i < len(tok):
        if tok[i].isalpha():
            cmd = tok[i]
            i += 1
        if cmd == "M":
            cur = start = (num(), num())
            continue
        if cmd == "Z":
            if math.dist(cur, start) > 1e-6:
                edges.append(Line(put(cur), put(start)))
            faces.append(make_face(edges))
            edges, cur = [], start
            continue
        if cmd == "A":
            rad, _, _, large, sweep = num(), num(), num(), num(), num()
            end = (num(), num())
            dx, dy = end[0] - cur[0], end[1] - cur[1]
            d = math.hypot(dx, dy)
            h = math.sqrt(max(0.0, rad**2 - d**2 / 4))
            sag = rad + h if large else rad - h
            sgn = 1 if sweep else -1
            mid = ((cur[0] + end[0]) / 2 + sgn * dy / d * sag, (cur[1] + end[1]) / 2 - sgn * dx / d * sag)
            edges.append(ThreePointArc(put(cur), put(mid), put(end)))
        elif cmd in "HVL":
            end = {"H": lambda: (num(), cur[1]), "V": lambda: (cur[0], num()), "L": lambda: (num(), num())}[cmd]()
            edges.append(Line(put(cur), put(end)))
        else:
            sys.exit(f"未対応の SVG コマンド: {cmd}")
        cur = end
    solids = [prism(f, z0, z1) for f in faces]
    return Compound(children=[s.solid() for s in solids]), r * LOGO_SCALE


def make_tray():
    t = shell(BOTTOM_Z, CEIL_Z)
    t = chamfer(t.faces().sort_by(Axis.Z)[0].edges(), EDGE)
    t -= prism(outline(CLR, FRONT_X + 5), -PCB_T, CEIL_Z + 1)
    t -= box(3, 29, -5.8, 5.8, -PCB_T - 0.3, 0)            # 裏面のはんだの逃げ
    t -= box(-3, 0, RST_Y0 - RST_CLR, RST_Y1 + RST_CLR, RST_LIP_Z - RST_CLR, CEIL_Z + 1)    # RESET ボタンの切り欠き
    t -= box(-3, -0.9, -5.5, -1.5, CEIL_Z - 0.7, CEIL_Z + 1)        # こじ開け用の切り欠き
    for x0, x1 in TABS_X:
        for side in (1, -1):
            t -= ridge(x0, x1, side, 0.1)
    return t


def make_lid(dot_r):
    lid = shell(CEIL_Z, TOP_Z)
    lid = chamfer(lid.faces().sort_by(Axis.Z)[-1].edges(), EDGE)
    y1 = PCB_HALF_W + CLR - FIT
    for x0, x1 in TABS_X:
        for side in (1, -1):
            lo, hi = sorted((side * (y1 - TAB_T), side * y1))
            lid += box(x0, x1, lo, hi, HOLD_GAP, CEIL_Z + 0.2)
            lid += ridge(x0, x1, side)
    # 前後のずれ止め。後端の板はアンテナ側へ、左右のストッパーは本体の 45° の絞りに当たって USB 側へのずれを止める
    lid += box(-CLR + SLIDE_FIT, 0.9, -6, 0.5, HOLD_GAP, CEIL_Z + 0.2)
    stop = prism(outline(CLR - SLIDE_FIT, FRONT_X - 1.2), 0.8, CEIL_Z + 0.2)    # 下端は FB2 をよける高さ
    stop -= box(-5, 29.6, -10, 10, 0, 5)
    stop -= box(0, 40, -5.3, 5.3, 0, 5)
    for s in stop.solids():
        lid += s
    b = USB_HALF_W + CLR - FIT
    lid += box(FRONT_X - 1.3, FRONT_X, -b, b, HOLD_GAP, CEIL_Z + 0.2)
    lid -= cyl(*SW1, dot_r + BTN_CLR, 0, TOP_Z + 1)
    lid -= cyl(*SW1, BTN_FLANGE_R + 0.2, 0, SW1_H + BTN_FLANGE_T + BTN_GAP)
    for x, y in LEDS:
        lid -= cyl(x, y, 0.95, 0, TOP_Z + 1)
    return lid


def make_button(dot_r):
    b = cyl(*SW1, dot_r, SW1_H, TOP_Z + BTN_PROUD)
    b = fillet(b.edges().sort_by(Axis.Z)[-1], 0.3)
    return b + cyl(*SW1, BTN_FLANGE_R, SW1_H, SW1_H + BTN_FLANGE_T)


def make_reset_button(extra=0.0):
    """extra: 押す面をさらに外側へ出す量。スイッチ側の長さは変えない (伸ばすと押されたままになる)"""
    x0 = -CLR - WALL - RST_PROUD - extra
    lip = box(x0, x0 + RST_LIP_T + extra, RST_Y0, RST_Y1, RST_LIP_Z, RST_Z1)
    outer = lip.faces().sort_by(Axis.X)[0].edges()
    lip = fillet(outer.filter_by(Axis.Z) + outer.filter_by(Axis.Y).sort_by(Axis.Z)[:1], 0.3)
    b = lip + box(x0 + 0.5, 0.5, RST_Y0, RST_Y1, RST_Z0, RST_Z1)
    b += box(-CLR + 0.05, 0.85, 0.7, 6.95, RST_Z0, RST_Z1)      # 抜け止めのつば
    return b + box(0.5, SW2_TIP_X - RST_GAP, SW2_Y - 1.1, SW2_Y + 1.5, RST_Z0, RST_Z1)


def write_3mf(path, objects):
    """objects: [(名前, [(部品名, Shape)])]。複数の部品は 1 つのオブジェクトにまとめる (色分け用)。"""
    res, items, oid = [], [], 0
    for name, parts in objects:
        ids = []
        for pname, shape in parts:
            oid += 1
            vs, ts = shape.tessellate(0.01, 0.2)
            index, remap = {}, []
            for v in vs:
                remap.append(index.setdefault((round(v.X, 5), round(v.Y, 5), round(v.Z, 5)), len(index)))
            tris = [tuple(remap[i] for i in t) for t in ts]
            res.append(f'<object id="{oid}" name="{pname}" type="model"><mesh><vertices>'
                       + "".join(f'<vertex x="{x}" y="{y}" z="{z}"/>' for x, y, z in index)
                       + "</vertices><triangles>"
                       + "".join(f'<triangle v1="{a}" v2="{b}" v3="{c}"/>' for a, b, c in tris if len({a, b, c}) == 3)
                       + "</triangles></mesh></object>")
            ids.append(oid)
        if len(ids) > 1:
            oid += 1
            res.append(f'<object id="{oid}" name="{name}" type="model"><components>'
                       + "".join(f'<component objectid="{i}"/>' for i in ids) + "</components></object>")
        items.append(f'<item objectid="{oid}"/>')
    model = ('<?xml version="1.0" encoding="UTF-8"?><model unit="millimeter" xml:lang="en-US" '
             'xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"><resources>'
             + "".join(res) + "</resources><build>" + "".join(items) + "</build></model>")
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("[Content_Types].xml", '<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/></Types>')
        z.writestr("_rels/.rels", '<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Target="/3D/3dmodel.model" Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/></Relationships>')
        z.writestr("3D/3dmodel.model", model)


def build():
    mark, dot_r = logo(TOP_Z - LOGO_DEPTH, TOP_Z + 1)
    lid = make_lid(dot_r)
    for s in mark.solids():
        lid -= s
    return {"tray": make_tray(), "lid": lid, "button": make_button(dot_r),
            "reset-button": make_reset_button()}


def main():
    p = build()
    for name, s in p.items():
        s.label = name
    OUT.mkdir(exist_ok=True)
    # 印刷の向き: 本体は底を下、ふたはロゴ面を下、ボタンはつばを下、
    # RESET ボタンは上面を下 (サポート不要)
    bed_tray = Pos(0, 0, -BOTTOM_Z) * p["tray"]
    bed_btn = Pos(30, 11, -SW1_H) * p["button"]
    bed_lid = Pos(0, 22, TOP_Z) * Rot(180, 0, 0) * p["lid"]
    bed_rst = Pos(12, 38, RST_Z1) * Rot(180, 0, 0) * p["reset-button"]
    for name, s in (("tray", bed_tray), ("lid", bed_lid), ("button", bed_btn), ("reset-button", bed_rst)):
        export_stl(s, str(OUT / f"{name}.stl"), tolerance=0.01, angular_tolerance=0.2)
    write_3mf(OUT / "dongle-case.3mf", [("tray", [("tray", bed_tray)]),
                                        ("lid", [("lid", bed_lid)]),
                                        ("button", [("button", bed_btn)]),
                                        ("reset-button", [("reset-button", bed_rst)])])
    # 旧版 (RESET がピン穴) のケースから替える部品だけ
    write_3mf(OUT / "reset-upgrade.3mf", [("tray", [("tray", bed_tray)]),
                                          ("reset-button", [("reset-button", Pos(0, -20, 0) * bed_rst)])])
    longs = [(f"reset-button-plus{e:g}mm", Pos(12, 12 * i, RST_Z1) * Rot(180, 0, 0) * make_reset_button(e))
             for i, e in enumerate(RST_EXTRA)]
    for name, s in longs:
        export_stl(s, str(OUT / f"{name}.stl"), tolerance=0.01, angular_tolerance=0.2)
    write_3mf(OUT / "reset-button-long.3mf", [(name, [(name, s)]) for name, s in longs])
    export_step(Compound(label="dongle-case", children=list(p.values())), str(OUT / "dongle-case.step"))
    for name, s in p.items():
        size = s.bounding_box().size
        print(f"{name}: {size.X:.2f} x {size.Y:.2f} x {size.Z:.2f} mm, solids={len(s.solids())}, valid={s.is_valid}")


if __name__ == "__main__":
    main()
