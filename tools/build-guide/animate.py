# /// script
# requires-python = "==3.13.*"
# dependencies = ["bpy==5.3.1", "pillow", "numpy"]
# ///
"""README の先頭の GIF と、マイコンまわりの手順の GIF を作る。

    uv run tools/build-guide/animate.py                  # 全部
    uv run tools/build-guide/animate.py --draft solder   # 名前を選んで低画質で試す
"""
import argparse
import sys
import time
from math import cos, pi, radians, sin
from pathlib import Path

import bpy
import numpy as np
from bpy_extras.object_utils import world_to_camera_view
from mathutils import Matrix, Vector
from PIL import Image, ImageDraw, ImageFilter, ImageFont

sys.path.insert(0, str(Path(__file__).parent))
from parts import LEG_PIN, LEG_PIN_Y, MM, PCB_BOT, PCB_TOP, Group, circle, material, rect  # noqa: E402
from render import BG, FONTS, INK, OUT, annotate, setup, shoot  # noqa: E402

SIZE = (880, 550)
CLIPS = {}
GREEN, RED, BLUE = "#16a34a", "#dc2626", "#2563eb"


def clip(name):
    return lambda f: CLIPS.setdefault(name, f)


class Part:
    """まとめて動かす部品。"""

    def __init__(self, g, build):
        n = len(g.objects)
        build()
        self.obs = g.objects[n:]
        self.home = [(o.location.copy(), o.scale.copy()) for o in self.obs]

    def show(self, on=True):
        for o in self.obs:
            o.hide_render = not on
        return self

    def move(self, x=0, y=0, z=0):
        for o, (loc, _) in zip(self.obs, self.home):
            o.location = loc + Vector((x, y, z)) * MM
        return self.show()

    def grow(self, k):
        for o, (_, scale) in zip(self.obs, self.home):
            o.scale = scale * max(k, .01)
        return self.show(k > 0)

    def paint(self, mat):
        for o in self.obs:
            o.data.materials[0] = material(mat)


def ease(n):
    """0 より大きく 1 以下の、なめらかな n 段階。"""
    return [(1 - cos(pi * i / n)) / 2 for i in range(1, n + 1)]


# ---- 場面。最初に dict(view, focus) を返し、以後は 1 コマごとに (表示時間 ms, 見出し, 結果, ラベル) を返す ---------------------
class Tent:
    """片手分を脚で立てる。角度は脚の設計値(内側が 14.4° 上がり、脚は後ろ 116°、前 107° まで開く)。"""
    OPEN = {"back": 116.03, "front": -106.89}

    def __init__(self, g, x):
        self.g, self.x, self.sign = g, x, -1 if g.side == "left" else 1
        self.cx = sum(p[0] for p in g.d["outline"]) / len(g.d["outline"])
        self.edge = -12 if g.side == "left" else 98                  # 机に付いたままの、外側の底の縁
        n = len(g.objects)
        g.legs()
        self.legs = {"back": [g.objects[n]], "front": [g.objects[n + 2]]}
        for which, y in (("back", 11.6), ("front", -77.2)):          # 脚の先のシリコンの足。開いた位置で作る
            foot = g.solid(circle(0, 0, 2.5), 0, 2, "black", bevel=.2)
            open_at = self.tilt(1).inverted() @ Matrix.Translation(Vector((self.edge - self.sign * 109.3, y, 0)) * MM)
            foot.matrix_basis = self.swing(which, 1).inverted() @ open_at
            self.legs[which].append(foot)
        self.home = {o: o.matrix_basis.copy() for obs in self.legs.values() for o in obs}

    def tilt(self, k):
        c = Matrix.Translation(Vector((self.edge, 0, 0)) * MM)
        return c @ Matrix.Rotation(radians(14.4 * self.sign * k), 4, "Y") @ c.inverted()

    def swing(self, which, k):
        x, z = LEG_PIN[self.g.side]
        c = Matrix.Translation(Vector((x, LEG_PIN_Y[which], z)) * MM)
        return c @ Matrix.Rotation(radians(self.OPEN[which] * k), 4, "X") @ c.inverted()

    def set(self, t, q=0.0, spin=0.0):
        """t: 0 で平置き、1 で脚で立つ。q: 1 で左右を底面どうしで重ねる(右が裏返って左の下に入る)。spin: 重ねたときの向き(度)。"""
        k, leg = smooth(t), smooth((t - .15) / .6)
        for which, obs in self.legs.items():
            for o in obs:
                o.matrix_basis = self.swing(which, leg) @ self.home[o]
        flip, slide, snap = smooth((q - .12) / .4), smooth((q - .44) / .38), min(max((q - .82) / .18, 0), 1) ** 3
        at = lambda *v: Matrix.Translation(Vector(v) * MM)
        turn_z = lambda a: Matrix.Rotation(radians(a), 4, "Z")
        gap = 15 * smooth(q / .3) * (1 - snap) * -self.sign          # 磁石で吸い付くまでのすき間。左が上、右が下
        apart = 1 - slide
        self.g.root.matrix_world = (
            at(0, 0, 80 * smooth(q / .25) + 34 * sin(pi * k)) @ turn_z(spin * slide) @ Matrix.Rotation(radians(10 * slide), 4, "X")
            @ at((self.x + self.sign * 5 * k) * apart, 0, gap) @ turn_z(8 * self.sign * k) @ at((42.5 - self.cx) * apart, 0, 0)
            @ Matrix.Rotation(pi * flip if self.sign > 0 else 0, 4, "Y") @ at(-42.5, 42, 0) @ self.tilt(k))


def smooth(t):
    t = min(max(t, 0), 1)
    return t * t * (3 - 2 * t)


@clip("00-hero")
def hero():
    """脚で立てた完成姿から部品が上へ外れ、空のケースから組み上がる。左右が磁石で重なり、離れて、また脚で立つ。"""
    fall, moves, tents = 190, [], []           # moves: (部品, 動き始める時刻, かかる時間)
    add = lambda g, start, build, n=11: moves.append((Part(g, build), start, n))
    for g, x in ((Group("left"), -70), (Group("right"), 70)):
        left = g.side == "left"
        tent = Tent(g, x)
        tents.append(tent)
        g.stl(f"{g.side}_bottom_case", "case"); g.inserts(); g.knob()
        add(g, 0, g.battery)
        if not left:
            add(g, 3, g.sensor)
            add(g, 7, g.holder)
        add(g, 11, lambda: (g.pcb(), g.xiao()))
        if left:
            add(g, 16, g.encoder)
        add(g, 20, lambda: g.stl("left_top_plate_encoder14" if left else "right_top_plate", "plate"))
        add(g, 25, g.plate_screws, 9)
        for k in g.d["keys"]:                  # 中央から外側へ、奥から手前へ順に入る
            wait = ((abs(k["x"] - tent.cx + x) - 15) / 12 + (3 - k["y"]) / 22) * 1.25
            add(g, 29 + wait, lambda: g.switch(k), 10)
            add(g, 41 + wait, lambda: g.keys(None, 0, only={k["ref"]}), 10)
        if not left:
            add(g, 63, g.trackball)
        tent.set(0)
    yield dict(view=(-90, 48), size=(920, 520), rich=True)
    cam = bpy.context.scene.camera
    away = cam.rotation_euler.to_matrix() @ Vector((0, 0, 1))
    far = (cam.location.z - .8) / away.z       # 机の少し上の点を見る
    look = cam.location - away * far

    def pose(f, t=0.0, q=0.0, spin=0.0, low=None):
        """f は組み立ての時刻。t, q, spin は Tent.set と同じ。low はカメラの低さ(0 で真上寄り、1 で斜め前)。"""
        for part, start, n in moves:
            k = min(max((f - start) / n, 0), 1)
            z = fall * (1 - k) ** 3
            part.move(0, 0, z).show(k > 0)
            for o in part.obs:                 # 高い所にある間は影を落とさない。床が毎コマ変わると、GIF が重くなり跡も残る
                o.visible_shadow = o.visible_diffuse = z < 12
        for tent in tents:
            tent.set(t, q, spin)
        c, near = smooth(t if low is None else low), smooth((q - .5) / .45)
        az, el = radians(-90 + 11 * c), radians(48 - 22 * c)
        d = Vector((cos(el) * cos(az), cos(el) * sin(az), sin(el)))
        cam.rotation_euler = d.to_track_quat("Z", "Y").to_euler()
        cam.location = look + Vector((0, 0, 1.5 * c + 6.2 * smooth(q / .25) - .8 * near)) + d * far * (1 + .1 * c + .16 * smooth(q / .3) - .42 * near)
    end = round(max(start + n for _, start, n in moves))
    pose(end, 1)
    yield 2600, ""
    for i in range(1, 11):
        pose(end, 1 - i / 10)
        yield 60, ""
    for f in range(end - 3, 0, -3):
        pose(f)
        yield 50, ""
    pose(0)
    yield 600, ""
    for f in range(1, end + 1):
        pose(f)
        yield 70, ""
    yield 500, ""
    for i in range(1, 25):                     # 右が裏返り、左の底に吸い付く
        pose(end, 0, i / 24, -28, i / 16)
        yield 70, ""
    yield 500, ""
    for i in range(1, 15):                     # 重ねたまま回して見せる
        pose(end, 0, 1, -28 + 56 * smooth(i / 14), 1)
        yield 70, ""
    yield 300, ""
    for i in range(1, 27):                     # 離れて、脚を開きながら下りる
        pose(end, (i / 26 - .55) / .45, 1 - i / 26, 28, 1)
        yield 70, ""


@clip("06-xiao")
def solder():
    g = Group("left")
    g.pcb()
    p = g.part("xiao")
    x, y = p["x"], p["y"]
    spot = lambda s, i: (x + s * 9.1, y + 7.62 - 2.54 * i, PCB_TOP + .7)
    board = Part(g, g.xiao)
    tape = Part(g, g.tape).show(False)
    order = [(-1, 0), (1, 6), *((s, i) for s in (-1, 1) for i in range(7) if (s, i) not in ((-1, 0), (1, 6)))]
    small = (-1, 1.5)                         # D12
    joints = {k: Part(g, lambda k=k: g.solder([k])).show(False) for k in [*order, small]}
    iron = {s: Part(g, lambda s=s: g.probe(spot(s, 0), (s, -.25, .8), "accent")).show(False) for s in (-1, 1)}
    g.place(about=x)
    yield dict(view=(-80, 50), focus=(g.point(x, y + 2, 11), 50))

    def at(s, i, lift=0.0):
        iron[-s].show(False)
        iron[s].move(s * lift, 0, -2.54 * i + lift)
    t = "1. USB を基板の外に向けて置く"
    for k in [0, *ease(6)]:
        board.move(0, 0, 14 * (1 - k))
        yield 90, t
    yield 900, t
    t = "2. カプトンテープで固定する"
    for k in [0, *ease(5)]:
        tape.move(0, 0, 12 * (1 - k))
        yield 90, t
    yield 1200, t
    for t, key in (("3. 角を 1 か所だけ付ける", order[0]), ("4. ずれていなければ、対角を付ける", order[1])):
        for lift in (6, 3, 0):
            at(*key, lift)
            yield 120, t
        for k in (.5, 1):
            joints[key].grow(k)
            yield 250, t
        at(*key, 6)
        yield 200, t
        iron[key[0]].show(False)
        yield 1100, t
    t = "5. 残りを 1 か所ずつ。毎回テスターで確認"
    for key in order[2:]:
        at(*key)
        joints[key].grow(1)
        yield 330, t
    t = "6. 間の小さい端子 D12 も付ける"
    for lift in (6, 3, 0):
        at(*small, lift)
        yield 130, t
    for k in (.5, 1):
        joints[small].grow(k)
        yield 250, t
    for q in iron.values():
        q.show(False)
    yield 1500, t
    t = "7. テープを剥がして完成"
    for k in ease(5):
        tape.move(0, -6 * k, 16 * k)
        yield 90, t
    tape.show(False)
    yield 2200, t


@clip("06a-xiao-joint")
def joint():
    g = Group("left")
    g.pcb(); g.xiao()
    p = g.part("xiao")
    x, y, i = p["x"], p["y"], 3
    yy = y + 7.62 - 2.54 * i
    tin = Part(g, lambda: g.solder([(-1, i)])).show(False)
    ball = Part(g, lambda: g.sphere(x - 9.3, yy, PCB_TOP + .62, .56, "tin")).show(False)
    iron = Part(g, lambda: g.probe((x - 9.05, yy + .1, PCB_TOP + .25), (-1, .75, .95), "accent")).show(False)
    feed = Part(g, lambda: g.wire([(x - 9.15, yy - .25, PCB_TOP + .3), (x - 11, yy - 2, PCB_TOP + 1.6), (x - 16, yy - 6, PCB_TOP + 4)], "tin", .2)).show(False)
    g.place(about=x)
    yield dict(view=(-142, 34), focus=(g.point(x - 8.8, yy, PCB_TOP + .5), 7))
    t = "1. 端子とパッドの両方にこてを当てて温める"
    names = [("XIAO の端子", g.point(x - 8.33, yy, PCB_TOP + 1.33)), ("基板のパッド", g.point(x - 9.2, yy, PCB_TOP + .05))]
    yield 1300, t, None, names
    for k in (3, 1.5, 0):
        iron.move(-k, .75 * k, k)
        yield 130, t
    yield 1000, t
    t = "2. はんだを足すと、じわっと広がる"
    for k in (2, 1, 0):
        feed.move(-k, -k, k)
        yield 130, t
    tin.paint("molten")
    for k in ease(9):
        tin.grow(.25 + .75 * k)
        yield 150, t
    feed.show(False)
    yield 500, t
    iron.show(False)
    yield 500, t
    tin.paint("tin")
    yield 2800, "3. すそがなだらかに広がれば OK", "よい例"
    tin.show(False); ball.show()
    yield 2800, "丸く浮いていたら、端子とパッドを温め直す", "悪い例"


@clip("06b-xiao-test")
def test():
    g = Group("left")
    g.pcb(); g.xiao(); g.solder([(s, i) for s in (-1, 1) for i in range(7)])
    p = g.part("xiao")
    x, y = p["x"], p["y"]
    yy = y + 7.62 - 2.54 * 3
    top = (x - 8.33, yy, 12.43)
    red = Part(g, lambda: g.probe(top, (.35, .5, 1), "red"))
    pad = Part(g, lambda: g.probe((x - 9.25, yy, 11.2), (-1, -.45, .8), "black"))
    near = Part(g, lambda: g.probe((x - 8.4, yy - 1.27, 12.43), (-1, -.75, .6), "black")).show(False)
    g.place(about=x)
    yield dict(view=(-118, 46), focus=(g.point(x - 7.5, yy, 13.5), 32))
    names = [("XIAO の端子", g.point(*top)), ("基板のパッド", g.point(x - 9.25, yy, 11.2))]
    t = "確認 1:端子と、基板のパッド"
    for k in (1, .6, .25):
        red.move(2 * k, 3 * k, 6 * k); pad.move(-6 * k, -3 * k, 5 * k)
        yield 130, t
    red.move(); pad.move()
    yield 700, t, None, names
    yield 2300, t, "鳴れば OK", names
    pad.show(False)
    names = [("XIAO の端子", g.point(*top)), ("隣の小さい端子", g.point(x - 8.4, yy - 1.27, 12.43))]
    t = "確認 2:隣り合う端子どうし"
    for k in (1, .6, .25):
        near.move(-6 * k, -5 * k, 4 * k)
        yield 130, t
    near.move()
    yield 700, t, None, names
    yield 2300, t, "鳴らなければ OK", names


@clip("06c-xiao-battery")
def battery():
    g = Group("left")
    g.pcb(); g.xiao()
    p = g.part("xiao")
    x, y = p["x"], p["y"] - 5.52
    pins = [1.01, -.99]                       # 裏返すと 1.01 が左に見える
    dots, cones, stubs, tops, irons = [], [], [], [], []
    for u in pins:
        dots.append(Part(g, lambda: g.joint(x + u, y, PCB_BOT - .05, .63, 0, .28, down=True, long=1.15)).show(False))
        cones.append(Part(g, lambda: g.joint(x + u, y, PCB_BOT - .05, .63, .3, .75, down=True, long=1.15)).show(False))
        stubs.append(Part(g, lambda: g.cyl(x + u, y, .3, PCB_BOT - 1.1, PCB_TOP, "gold")).show(False))
        tops.append(Part(g, lambda: g.cyl(x + u, y, .3, PCB_BOT - 10, PCB_BOT - 1.1, "gold")).show(False))
        s = 1 if u > 0 else -1
        irons.append(Part(g, lambda: g.probe((x + u + s * .55, y - .2, PCB_BOT - .5), (s, -.45, -.75), "accent")).show(False))
    g.place(flip=True, about=x)
    yield dict(view=(-84, 44), focus=(g.point(x, y + .5, 6), 27))
    t = "1. 裏返して、穴にはんだを流す"
    yield 900, t
    for i, s in ((0, 1), (1, -1)):
        for lift in (5, 2, 0):
            irons[i].move(s * lift, 0, -lift)
            yield 110, t
        for k in (.4, .7, 1):
            dots[i].grow(k)
            yield 180, t
        irons[i].show(False)
        yield 350, t
    for i, s in ((0, 1), (1, -1)):
        t = "2. はんだを温めて溶かす"
        for lift in (4, 0):
            irons[i].move(s * lift, 0, -lift)
            yield 150, t
        dots[i].paint("molten")
        yield 700 if i == 0 else 350, t
        t = "3. 温めたまま、リード線を奥まで挿す"
        for k in [0, *ease(7)]:
            for q in (stubs[i], tops[i]):
                q.move(0, 0, -9 * (1 - k))
            if 9 * (1 - k) < 1.6:              # 線が入ると、はんだが線へ這い上がる
                dots[i].show(False); cones[i].show(); cones[i].paint("molten")
            yield 130, t
        yield 600, t
        t = "4. こてを離し、固まるまで線を動かさない"
        irons[i].move(s * 5, 0, -5)
        yield 200, t
        irons[i].show(False)
        yield 500, t
        cones[i].paint("tin")
        yield 1300 if i == 0 else 700, t
    t = "5. 余った線を切る"
    yield 600, t
    for k in ease(5):
        for q in tops:
            q.move(0, 0, -9 * k)
        yield 100, t
    for q in tops:
        q.show(False)
    yield 2200, t


@clip("06d-xiao-battery-section")
def section():
    """穴の中心で切った断面。裏返した向きなので、XIAO は下にある。"""
    g = Group("left")
    half = lambda r: [(r * cos(radians(a)), r * sin(radians(a))) for a in range(0, 181, 10)]
    ring = lambda r0, r1: [*half(r1), *half(r0)[::-1]]
    g.solid([(4.5, 0), (4.5, 4), (-4.5, 4), (-4.5, 0), *half(.45)[::-1]], 0, 1.6, "core")
    g.solid(ring(.4, .45), 0, 1.6, "gold")
    for z in (-.05, 1.6):
        g.solid(ring(.4, .65), z, z + .05, "gold")
    g.solid(rect(-4.5, 0, 4.5, 4), -1.35, -.17, "dark")
    g.solid(rect(-.75, 0, .75, 1.6), -.17, -.09, "gold")
    column = lambda z0, z1: g.solid(half(.395), z0, z1, "tin")
    low = Part(g, lambda: (column(-.09, .75), g.solid(half(.62), -.09, -.05, "tin"))).show(False)
    high = Part(g, lambda: column(.75, 1.66)).show(False)

    def cap(r0, h):
        """基板の上に出たはんだ。切り口もふさぐ。"""
        g.joint(0, 0, 1.65, .63, r0, h, half=True)
        ts = [pi / 2 * n / 12 for n in range(13)]
        edge = [(.63 - (.63 - r0) * sin(t), h * (1 - cos(t))) for t in ts] if r0 else [(.63 * cos(t), h * sin(t) ** 1.6) for t in ts]
        g._own(g._mesh([(u, w + 1.65) for u, w in edge] + [(-u, w + 1.65) for u, w in edge[::-1]], 0, .01, None), "tin")
        ob = g.objects[-1]
        ob.rotation_euler.x = pi / 2             # 輪郭 (左右, 高さ) を立てる
    flat = Part(g, lambda: cap(0, .3)).show(False)
    cone = Part(g, lambda: cap(.27, .8)).show(False)
    lead = Part(g, lambda: g.cyl(0, .02, .27, -.09, 5.5, "gold")).show(False)
    iron = Part(g, lambda: g.probe((.62, -.05, 1.95), (1, -.12, .75), "accent")).show(False)
    yield dict(view=(-90, 14), focus=(g.point(0, 0, 1.1), 7.6))
    q = g.point
    base = [("基板の裏", q(-2.6, 0, 1.5)), ("XIAO", q(-2.6, 0, -.8)), ("XIAO の電池端子", q(.6, 0, -.13))]
    t = "穴を横から切って見た図"
    yield 2000, t, None, base
    t = "1. はんだを流す"
    for lift in (2, 1, 0):
        iron.move(lift, 0, lift)
        yield 130, t, None, base
    high.show(); yield 250, t, None, base
    flat.show(); yield 500, t, None, base
    iron.show(False)
    yield 2300, "はんだだけだと、奥まで届かないことがある", None, [*base[:2], ("すき間", q(0, .2, .35))]
    t = "2. 温めて溶かしたまま、リード線を挿す"
    for lift in (1.5, 0):
        iron.move(lift, 0, lift)
        yield 150, t, None, base
    for r in (high, flat):
        r.paint("molten")
    yield 600, t, None, base
    for k in [0, *ease(8)]:
        lead.move(0, 0, 4 * (1 - k))
        if 4 * (1 - k) < .8:
            low.show(); low.paint("molten")
        if 4 * (1 - k) < 1.8:
            flat.show(False); cone.show(); cone.paint("molten")
        yield 140, t, None, base
    yield 500, t, None, base
    t = "3. 端子までつながった"
    iron.show(False)
    for r in (high, cone, low):
        r.paint("tin")
    yield 2800, t, None, [*base, ("リード線", q(0, 0, 3.2))]


# ---- 描画 -----------------------------------------------------------------------------------------------------------
def caption(img, text, result):
    w, h = img.size
    draw = ImageDraw.Draw(img)
    path = next((f for f in FONTS if Path(f).exists()), None)
    font = lambda n: ImageFont.truetype(path, n) if path else ImageFont.load_default(n)
    draw.rectangle([0, 0, w, 62], fill=INK)
    draw.text((24, 31), text, fill="white", font=font(30), anchor="lm")
    if result:
        f = font(38)
        tw = draw.textlength(result, f)
        draw.rounded_rectangle([w / 2 - tw / 2 - 26, h - 92, w / 2 + tw / 2 + 26, h - 22], 14, fill=RED if result == "悪い例" else GREEN)
        draw.text((w / 2, h - 57), result, fill="white", font=f, anchor="mm")


def rich_palette(kept):
    """面積の小さい部品の色も残る色表。色ごとの画素数の差を縮めてから減色する。"""
    px = np.concatenate([k[::2, ::2].reshape(-1, 3) for k in kept[::3]]).clip(0, 255)
    b = px >> 3
    _, inv, n = np.unique(b[:, 0] * 1024 + b[:, 1] * 32 + b[:, 2], return_inverse=True, return_counts=True)
    mean = np.stack([np.bincount(inv, px[:, c]) / n for c in range(3)], 1).round().astype(np.uint8)
    ok = n > 20
    wires = np.array([[200, 40, 36], [120, 24, 24], [40, 90, 215], [26, 50, 130], [20, 100, 76], [224, 175, 45]], np.uint8)      # 電線と緑の基板
    rows = np.concatenate([np.repeat(mean[ok], np.ceil(n[ok] ** .4).astype(int), 0), np.repeat(wires, 150, 0)])
    return Image.fromarray(rows[None]).quantize(255, method=Image.Quantize.MEDIANCUT, kmeans=4)


def drifted(d):
    """1 画素ずつでは小さくても、周りとまとめて見ると明るさが変わっている所。影が動いた跡を床に残さないために使う。"""
    mean = Image.fromarray((d.mean(axis=2) * 8 + 128).clip(0, 255).astype(np.uint8)).filter(ImageFilter.BoxBlur(5))
    return np.abs(np.asarray(mean).astype(np.int16) - 128)[..., None] >= 10


def save(path, frames, times, rich=False):
    """ほとんど変わらない画素は前のコマの色を使い、容量を減らす。"""
    if rich:                                   # 大きめに描いて縮め、輪郭を滑らかにする
        frames = [f.resize((760, 760 * f.height // f.width // 2 * 2), Image.Resampling.LANCZOS) for f in frames]
    kept = [np.asarray(frames[0]).astype(np.int16)]
    for f in frames[1:]:
        f = np.asarray(f).astype(np.int16)
        same = np.abs(f - kept[-1]).max(axis=2, keepdims=True) < 5
        if rich:
            same &= ~drifted(f - kept[-1])
        kept.append(np.where(same, kept[-1], f))
    grain = np.random.default_rng(1).uniform(*((-1, 1) if rich else (-4, 4)), kept[0].shape[:2])[..., None]      # 全コマ共通の粒で、色の縞を目立たなくする
    imgs = [Image.fromarray(np.clip(k + grain, 0, 255).astype(np.uint8)) for k in kept]
    w, h = imgs[0].size
    pick = imgs[:: max(1, len(imgs) // 8)]
    sheet = Image.new("RGB", (w, h * len(pick) + 240))
    for i, c in enumerate((GREEN, RED, BLUE)):          # 札と線の色が、減色でくすまないようにする
        sheet.paste(c, (0, h * len(pick) + 80 * i, w, h * len(pick) + 80 * (i + 1)))
    for i, m in enumerate(pick):
        sheet.paste(m, (0, h * i))
    pal = rich_palette(kept) if rich else sheet.quantize(255, method=Image.Quantize.MEDIANCUT)
    out = [m.quantize(palette=pal, dither=Image.Dither.NONE) for m in imgs]
    out[0].save(path, save_all=True, append_images=out[1:], duration=times, loop=0, optimize=True, disposal=1)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("only", nargs="*", help="名前の一部(例: 06b)。省略すると全部")
    ap.add_argument("--draft", action="store_true")
    ap.add_argument("--out", type=Path, default=OUT)
    args = ap.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    for name, build in CLIPS.items():
        if args.only and not any(name.startswith(f"{o}-") for o in args.only):
            continue
        t0 = time.time()
        bpy.ops.wm.read_factory_settings(use_empty=True)
        molten = material("molten")
        n = next(n for n in molten.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
        n.inputs["Emission Color"].default_value, n.inputs["Emission Strength"].default_value = (1, .25, .03, 1), .55
        run = build()
        info = next(run)
        size = info.get("size", SIZE)
        setup(size, 12 if args.draft else 48)
        s = bpy.context.scene
        s.render.use_persistent_data = s.cycles.denoising_use_gpu = True
        shoot(info, size)
        tmp, frames, times, done = args.out / f"_{name}.png", [], [], {}
        for ms, text, *rest in run:
            result, labels = (*rest, None, None)[:2]
            bpy.context.view_layer.update()
            state = hash(tuple((o.hide_render, *(v for row in o.matrix_world for v in row), o.data.materials[0].name if getattr(o.data, "materials", None) else "") for o in s.objects if o.type in ("MESH", "CURVE", "CAMERA")))
            if state not in done:              # 部品の配置が同じコマは描き直さない
                s.render.filepath = str(tmp.resolve())
                bpy.ops.render.render(write_still=True)
                img = Image.open(tmp).convert("RGBA")
                done[state] = Image.alpha_composite(Image.new("RGBA", img.size, BG), img).convert("RGB")
            img = done[state].copy()
            if labels:
                annotate(img, [(a, world_to_camera_view(s, s.camera, b)) for a, b in labels], 1.45)
            if text:
                caption(img, text, result)
            frames.append(img); times.append(ms)
        tmp.unlink()
        path = args.out / f"{name}.gif"
        save(path, frames, times, info.get("rich", False))
        print(f"{name}: {len(frames)} コマ、{sum(times) / 1000:.0f} 秒、{path.stat().st_size / 1e6:.1f}MB、作成 {time.time() - t0:.0f}s", flush=True)


if __name__ == "__main__":
    main()
