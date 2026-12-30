# /// script
# requires-python = ">=3.11,<3.13"
# dependencies = ["build123d"]
# ///
"""nRF52840 MDK USB Dongle (makerdiary / Seeed 102080028) 用ケース。

    uv run hardware/dongle-case-mdk/dongle_case_mdk.py

PCA10059 用 (../dongle-case) と同じ構造。単位は mm。
  X: アンテナ端 = 0、USB 端子の先端 = 41.91 / Y: 基板の中心 = 0 / Z: 基板の部品面 = 0
"""
import math
import sys
from pathlib import Path

from build123d import *

HERE = Path(__file__).resolve().parent
OUT = HERE / "out"
sys.path.insert(0, str(HERE.parent / "dongle-case"))
sys.dont_write_bytecode = True
from dongle_case import box, cyl, logo, prism, write_3mf  # noqa: E402

# --- 基板 (makerdiary 公式の 3D モデルと寸法図) ---
PCB_T = 2.0
PCB_HALF_W, USB_HALF_W = 8.89, 6.096
TAPER_X0, TAPER_X1 = 27.94, 30.734
SW = (19.05, 0.0)          # USER/RESET ボタン
SW_H = 1.7
LED = (20.447, -4.445)     # RGB LED

# --- ケース (はめあいの寸法は PCA10059 用と同じ) ---
CLR = 0.2                  # 基板の周囲のすき間
WALL = 1.4
FLOOR = 1.2
CEIL_Z = 2.9               # 天井の内面。部品の高さは最大 1.7 だが、爪がたわむ長さを確保するため低くしない
TOP_Z = 4.2                # ケースの上面
FRONT_X = 31.0             # これより先は USB ポートに入る (10.9 mm)
BOTTOM_Z = -PCB_T - FLOOR
HOLD_GAP = 0.12            # 基板を押さえる面と基板のすき間
FIT = 0.1                  # ふたと本体のすき間
SLIDE_FIT = 0.05           # ふたの前後のずれを止める面のすき間
EDGE = 0.6                 # 外周の面取り

TABS_X = [(3.0, 11.0), (17.5, 25.5)]
TAB_T = 0.7
SNAP = 0.15                # 爪が本体の壁に入る深さ
SNAP_Z = 0.5

LOGO_DEPTH = 0.4
BTN_CLR = 0.15
BTN_FLANGE_R = 2.3
BTN_FLANGE_TOP = 3.2       # つばの上面。スイッチが低い分、つばを厚くして届かせる
BTN_GAP = 0.15
BTN_PROUD = 0.4            # ボタンが上面から出る高さ


def outline(off, x_end):
    """基板の外形を off だけ広げ、x_end で切った多角形"""
    k = off * math.tan(math.radians(22.5))
    a, b = PCB_HALF_W + off, USB_HALF_W + off
    right = [(-off, -a), (TAPER_X0 + k, -a)]
    if x_end > TAPER_X1 + k:
        right += [(TAPER_X1 + k, -b), (x_end, -b)]
    else:                  # 45° の絞りの途中で切る
        right += [(x_end, -a + x_end - TAPER_X0 - k)]
    return Polygon(*right, *[(x, -y) for x, y in reversed(right)], align=None)


def shell(z0, z1):
    s = prism(outline(CLR + WALL, FRONT_X), z0, z1)
    s = fillet(s.edges().filter_by(Axis.Z).group_by(Axis.X)[0], 2.5)
    return fillet(s.edges().filter_by(Axis.Z).group_by(Axis.X)[-1], 1.0)


def ridge(x0, x1, side, grow=0.0):
    """爪 (grow=0) と、それを受ける溝 (grow>0)"""
    y0 = PCB_HALF_W + CLR - FIT
    y1 = PCB_HALF_W + CLR + SNAP + grow
    h = (y1 - y0) + grow
    pts = [(y0, SNAP_Z - h), (y1, SNAP_Z), (y0, SNAP_Z + h)]
    wire = Polyline(*[(x0 - grow, side * y, z) for y, z in pts], close=True)
    return extrude(make_face(wire), x1 - x0 + 2 * grow, dir=(1, 0, 0))


def make_tray():
    t = shell(BOTTOM_Z, CEIL_Z)
    t = chamfer(t.faces().sort_by(Axis.Z)[0].edges(), EDGE)
    t -= prism(outline(CLR, FRONT_X + 5), -PCB_T, CEIL_Z + 1)
    t -= box(-3, -0.9, -2, 2, CEIL_Z - 0.7, CEIL_Z + 1)        # こじ開け用の切り欠き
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
    # 前後のずれ止め。後端の 2 枚の板 (間はチップアンテナ) と、本体の 45° の絞りに当たる左右のストッパー
    for lo, hi in ((-8.2, -4.0), (4.0, 8.2)):
        lid += box(-CLR + SLIDE_FIT, 0.9, lo, hi, HOLD_GAP, CEIL_Z + 0.2)
    stop = prism(outline(CLR - SLIDE_FIT, FRONT_X - 0.4), 1.6, CEIL_Z + 0.2)    # 下端は 0805 のコンデンサをよける高さ
    stop -= box(-5, 28.4, -10, 10, 0, 5)
    stop -= box(0, 40, -5.0, 5.0, 0, 5)
    for s in stop.solids():
        lid += s
    b = USB_HALF_W + CLR - FIT
    lid += box(FRONT_X - 1.3, FRONT_X, -b, b, HOLD_GAP, CEIL_Z + 0.2)
    lid -= cyl(*SW, dot_r + BTN_CLR, 0, TOP_Z + 1)
    lid -= cyl(*SW, BTN_FLANGE_R + 0.2, 0, BTN_FLANGE_TOP + BTN_GAP)
    return lid - cyl(*LED, 0.95, 0, TOP_Z + 1)


def make_button(dot_r):
    b = cyl(*SW, dot_r, SW_H, TOP_Z + BTN_PROUD)
    b = fillet(b.edges().sort_by(Axis.Z)[-1], 0.3)
    return b + cyl(*SW, BTN_FLANGE_R, SW_H, BTN_FLANGE_TOP)


def build():
    mark, dot_r = logo(TOP_Z - LOGO_DEPTH, TOP_Z + 1, at=SW, flip=True)
    lid = make_lid(dot_r)
    for s in mark.solids():
        lid -= s
    return {"tray": make_tray(), "lid": lid, "button": make_button(dot_r)}


def main():
    p = build()
    OUT.mkdir(exist_ok=True)
    # 印刷の向き: 本体は底を下、ふたはロゴ面を下、ボタンはつばを下 (サポート不要)
    bed = {"tray": Pos(0, 0, -BOTTOM_Z) * p["tray"],
           "lid": Pos(0, 25, TOP_Z) * Rot(180, 0, 0) * p["lid"],
           "button": Pos(20, 12, -SW_H) * p["button"]}
    for name, s in bed.items():
        export_stl(s, str(OUT / f"{name}.stl"), tolerance=0.01, angular_tolerance=0.2)
    write_3mf(OUT / "dongle-case-mdk.3mf", [(name, [(name, s)]) for name, s in bed.items()])
    for name, s in p.items():
        s.label = name
        size = s.bounding_box().size
        print(f"{name}: {size.X:.2f} x {size.Y:.2f} x {size.Z:.2f} mm, solids={len(s.solids())}, valid={s.is_valid}")
    export_step(Compound(label="dongle-case-mdk", children=list(p.values())), str(OUT / "dongle-case-mdk.step"))


if __name__ == "__main__":
    main()
