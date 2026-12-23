"""組み立て図に描く部品。寸法は mm、座標はケースの STL と同じ(+x 右、+y 奥、z は机から)。"""
import json
from math import cos, pi, radians, sin
from pathlib import Path

import bmesh
import bpy
from mathutils import Matrix, Vector

ROOT = Path(__file__).resolve().parents[2]
STL = ROOT / "hardware/case/stl"
BOARD = json.loads((Path(__file__).parent / "board.json").read_text())
SENSOR = json.loads((Path(__file__).parent / "sensor_board.json").read_text())
MM = 0.1                       # 1 mm = 0.1 Blender 単位

PCB_BOT, PCB_TOP, PLATE_TOP = 9.5, 11.1, 13.3
NOTCH = .3                     # XIAO の端子にある半円の切り欠きの半径
CUP_DROP = -2.04               # ボール受けの STL は 2.04mm 浮いた位置にあるので、台座に載る高さまで下げる
BALL = (51.0, -62.5, 24.2 + CUP_DROP)
SUPPORT_BALLS = [(13.009, 0, 3.608), (-4.0, 9.2, -9.033), (-4.0, -9.2, -9.033)]
SENSOR_SCREWS = [(sx * 12.75, sy * 8.75) for sx in (-1, 1) for sy in (-1, 1)]
MAGNETS_LEFT = [(-7.7, -8.0), (95.0, 7.0), (-7.7, -70.0), (99.0, -76.7)]
BATTERY = {"left": (37.9, -42.1), "right": (9.9, -42.1)}
LEG_PIN = {"left": (94.1, 2.9), "right": (-9.1, 2.9)}
LEG_PIN_Y = {"back": -2.03, "front": -69.2}

WIDTHS = {}                    # 大きさ 1 の文字列の幅
COLORS = {               # 色(sRGB)、金属、粗さ
    "case": ("#d9d7d0", 0, .62), "plate": ("#e6e4dd", 0, .58), "holder": ("#c3c7c9", 0, .55),
    "keycap": ("#e4e1d8", 0, .5), "keycap2": ("#5d6b75", 0, .5), "pcb": ("#202225", 0, .34), "core": ("#a8935c", 0, .6), "module": ("#1c5a43", 0, .38), "mask": ("#0b4a38", 0, .3), "mask_cu": ("#14654c", 0, .3), "smd": ("#8a6a4c", 0, .5),
    "gold": ("#e2b54a", 1, .3), "brass": ("#d3a13c", 1, .32), "steel": ("#c6cacd", 1, .28), "dark": ("#24282b", 0, .5),
    "black": ("#111315", 0, .4), "white": ("#f7f6f2", 0, .45), "ball": ("#8d9296", 0, .2), "kapton": ("#d9860f", 0, .16), "ceramic": ("#ffffff", 0, .15),
    "tin": ("#d3d6d8", 1, .2), "molten": ("#e8a35c", 1, .15), "foil": ("#b9bdc0", .75, .36), "tape": ("#d58a16", 0, .35), "red": ("#d1322e", 0, .4), "mark": ("#fffdf5", 0, .5),
    "accent": ("#2563eb", 0, .5), "socket": ("#33383c", 0, .5), "stem": ("#8f7fd1", 0, .45), "lens": ("#f4fafc", 0, .03), "ivory": ("#eee6d2", 0, .42), "epoxy": ("#1b1c1e", 0, .42), "smoke": ("#50565b", 0, .4), "groove": ("#8e9397", 1, .4), "xmask": ("#15171a", 0, .26), "fr4": ("#4a3f30", 0, .6), "pad": ("#e6bd86", 1, .3), "label": ("#f4f4f8", 0, .4), "ink": ("#26272b", 0, .5), "chip": ("#1d62b4", 0, .22), "led": ("#4b3b30", 0, .2), "usb": ("#c9cbcc", 1, .24), "purple": ("#7c3aed", 0, .45), "green": ("#1f9d55", 0, .45), "yellow": ("#e8b90c", 0, .45),
}


def material(name):
    if m := bpy.data.materials.get(name):
        return m
    color, metal, rough = COLORS[name]
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    n = next(n for n in m.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
    rgb = [int(color[i:i + 2], 16) / 255 for i in (1, 3, 5)]
    n.inputs["Base Color"].default_value = [*((c / 12.92 if c < .04045 else ((c + .055) / 1.055) ** 2.4) for c in rgb), 1]
    n.inputs["Metallic"].default_value = metal
    n.inputs["Roughness"].default_value = rough
    if name == "lens":
        n.inputs["Transmission Weight"].default_value, n.inputs["IOR"].default_value = 1, 1.49
    return m


def circle(x, y, r, n=32):
    return [(x + r * cos(2 * pi * i / n), y + r * sin(2 * pi * i / n)) for i in range(n)]


def turn(pts, item):
    a = radians(item["rot"])
    return [(item["x"] + cos(a) * x - sin(a) * y, item["y"] + sin(a) * x + cos(a) * y) for x, y in pts]


def rect(x0, y0, x1, y1):
    return [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]


class Group:
    """左右どちらか一方の部品のまとまり。部品は CAD 座標のまま足し、最後に place() で画面に置く。"""

    def __init__(self, side):
        self.side, self.d = side, BOARD[side]
        self.root = bpy.data.objects.new(side, None)
        bpy.context.collection.objects.link(self.root)
        self.objects = []

    def place(self, x=0, y=0, z=0, flip=False, about=None):
        """flip は、左右方向の軸ではなく奥行き方向の軸で裏返す(USB 端子は奥のまま)。"""
        cx = about if about is not None else sum(p[0] for p in self.d["outline"]) / len(self.d["outline"])
        m = Matrix.Translation(Vector((x, y, z)) * MM)
        if flip:
            m = m @ Matrix.Rotation(pi, 4, "Y")
        self.root.matrix_world = m @ Matrix.Translation(Vector((-cx, 42, 0)) * MM)
        bpy.context.view_layer.update()
        return self

    def point(self, x, y, z):
        return self.root.matrix_world @ (Vector((x, y, z)) * MM)

    def _own(self, ob, mat, dz=0, dx=0, dy=0):
        ob.data.materials.clear()
        ob.data.materials.append(material(mat))
        ob.parent = self.root
        ob.location = ob.location + Vector((dx, dy, dz)) * MM
        self.objects.append(ob)
        return ob

    def solid(self, outer, z0, z1, mat, holes=(), dz=0, bevel=0.0):
        """閉じた輪郭(と穴)を z0 から z1 まで押し出す。"""
        cu = bpy.data.curves.new("solid", "CURVE")
        cu.dimensions, cu.fill_mode = "2D", "BOTH"
        cu.extrude, cu.bevel_depth = ((z1 - z0) / 2 - bevel) * MM, bevel * MM
        cu.offset = -bevel * MM
        cu.bevel_resolution = 2
        for pts in (outer, *holes):
            sp = cu.splines.new("POLY")
            sp.points.add(len(pts) - 1)
            for p, (x, y) in zip(sp.points, pts):
                p.co = (x * MM, y * MM, 0, 1)
            sp.use_cyclic_u = True
        ob = bpy.data.objects.new("solid", cu)
        ob.location.z = (z0 + z1) / 2 * MM
        bpy.context.collection.objects.link(ob)
        return self._own(ob, mat, dz)

    def cyl(self, x, y, r, z0, z1, mat, dz=0, bevel=0.0):
        return self.solid(circle(x, y, r), z0, z1, mat, dz=dz, bevel=bevel)

    def sphere(self, x, y, z, r, mat, dz=0):
        bpy.ops.mesh.primitive_uv_sphere_add(segments=96, ring_count=48, radius=r * MM, location=(x * MM, y * MM, z * MM))
        ob = bpy.context.object
        bpy.ops.object.shade_smooth()
        return self._own(ob, mat, dz)

    def stl(self, name, mat, dz=0, dx=0, dy=0, matrix=None, smooth=True):
        key = f"{name}/{mat}"
        mesh = bpy.data.meshes.get(key)
        if mesh is None:
            bpy.ops.wm.stl_import(filepath=str(STL / f"{name}.stl"), global_scale=MM)
            ob = bpy.context.object
            bpy.ops.object.transform_apply(location=False, rotation=False, scale=True)
            if smooth:
                bpy.ops.object.shade_smooth_by_angle(angle=radians(28))
            ob.data.name = key
        else:
            ob = bpy.data.objects.new(name, mesh)
            bpy.context.collection.objects.link(ob)
        if matrix is not None:
            ob.matrix_world = matrix
        return self._own(ob, mat, dz, dx, dy)

    def wire(self, pts, mat, r=.45, dz=0):
        cu = bpy.data.curves.new("wire", "CURVE")
        cu.dimensions, cu.bevel_depth, cu.bevel_resolution, cu.use_fill_caps = "3D", r * MM, 4, True
        sp = cu.splines.new("BEZIER")
        sp.bezier_points.add(len(pts) - 1)
        for b, p in zip(sp.bezier_points, pts):
            b.co = Vector(p) * MM
            b.handle_left_type = b.handle_right_type = "AUTO"
        ob = bpy.data.objects.new("wire", cu)
        bpy.context.collection.objects.link(ob)
        return self._own(ob, mat, dz)

    def arrow(self, a, b, r=.8):
        """a から b へ向かう矢印。"""
        a, b = Vector(a), Vector(b)
        d = (b - a).normalized()
        head = min(5.5, (b - a).length * .5)
        rot = Vector((0, 0, 1)).rotation_difference(d).to_matrix().to_4x4()
        for r1, r2, p, q in ((r, r, a, b - d * head), (r * 2.8, 0, b - d * head, b)):
            bpy.ops.mesh.primitive_cone_add(vertices=48, radius1=r1 * MM, radius2=r2 * MM, depth=(q - p).length * MM)
            ob = bpy.context.object
            bpy.ops.object.shade_smooth_by_angle(angle=radians(40))
            ob.matrix_world = Matrix.Translation((p + q) / 2 * MM) @ rot
            self._own(ob, "accent")

    # ---- 基板と実装部品 --------------------------------------------------------------------------------------------
    def pcb(self, dz=0):
        """配線は描かない。はんだ付けするパッドだけを描く。"""
        holes = [circle(h["x"], h["y"], h["d"] / 2, 24) for h in self.d["holes"]]
        for k in self.d["keys"]:
            for x, y, r in ((0, 0, 2.52), (-5.5, 0, .95), (5.5, 0, .95), (0, 5.9, 1.52), (5, 3.8, 1.52), (-5, -5.15, .8)):
                holes.append(turn(circle(x, y, r, 64), k))
        # 貫通穴 (x, y, 穴の直径, パッドの幅, 奥行き, 角の丸み)
        through = []
        for p in self.d["parts"]:
            if p["kind"] == "xiao":
                through += [(p["x"] + u, p["y"] - 5.52, .8, 1.3, 2.5, .3) for u in (-.99, 1.01)]
                through += [(p["x"] + s * 8.65, p["y"] + 6.35 - 2.54 * i, .5, 1.23, .95, .2) for i in range(6) for s in (-1, 1) if s < 0 or i > 2]
            if p["kind"] == "encoder":
                through += [(p["x"] + u, p["y"] + v, 1.1, 2, 2, .05 if (u, v) == (0, -7.5) else 1) for u, v in ((-2.5, -7.5), (0, -7.5), (2.5, -7.5), (-2.5, 7), (2.5, 7))]
        self.solid(self.d["outline"], PCB_BOT, PCB_TOP, "pcb", holes + [circle(x, y, d / 2, 24) for x, y, d, *_ in through], dz)
        for x, y, d, w, h, r in through:
            pad = [(x + sx * (w / 2 - r) + r * cos(a), y + sy * (h / 2 - r) + r * sin(a)) for sx, sy, a0 in ((1, 1, 0), (-1, 1, 90), (-1, -1, 180), (1, -1, 270))
                   for a in (radians(a0 + 15 * t) for t in range(7))]
            for z in (PCB_BOT - .05, PCB_TOP):
                self.solid(pad, z, z + .05, "gold", [circle(x, y, d / 2 - .04, 24)], dz)
            self.solid(circle(x, y, d / 2, 24), PCB_BOT, PCB_TOP, "gold", [circle(x, y, d / 2 - .04, 24)], dz)
        for k in self.d["keys"]:
            for x, y in ((-3.5, 6.0), (8.5, 3.8)):
                self.solid(turn(rect(x - 1.27, y - 1.25, x + 1.27, y + 1.25), k), PCB_BOT - .05, PCB_BOT, "gold", dz=dz)
        for d in self.d["diodes"]:
            for x in (-1.65, 1.65):
                self.solid(turn(rect(x - .45, -.6, x + .45, .6), d), PCB_BOT - .05, PCB_BOT, "gold", dz=dz)
        for p in self.d["parts"]:
            x, y = p["x"], p["y"]
            if p["kind"] == "xiao":
                for i in range(7):
                    for s in (-1, 1):
                        yy = y + 7.62 - 2.54 * i
                        self.solid(rect(x + s * 8.26 - 1, yy - .48, x + s * 8.26 + 1, yy + .48), PCB_TOP, PCB_TOP + .05, "gold", dz=dz)

    # 基板の裏に付く部品。高さ h は基板の裏面から測り、下(机の側)が正
    def prism(self, profile, v0, v1, mat, item, dz=0, along="v", bevel=.03):
        """輪郭 (位置, h) を横へ押し出す。along="v" は u と h の輪郭を v 方向へ、"u" は v と h の輪郭を u 方向へ。"""
        pts = []
        for c in (v0, v1):
            flat = turn([(a, c) if along == "v" else (c, a) for a, _ in profile], item)
            pts += [(x, y, PCB_BOT - h) for (x, y), (_, h) in zip(flat, profile)]
        n = len(profile)
        return self.poly(pts, [tuple(range(n)), tuple(range(2 * n - 1, n - 1, -1)), *((a, (a + 1) % n, n + (a + 1) % n, n + a) for a in range(n))], mat, dz, bevel)

    def loft(self, levels, mat, item, dz=0, bevel=.03):
        """高さごとの長方形 (h, u0, v0, u1, v1) をつないだ、側面に傾きのある箱。"""
        pts = [(x, y, PCB_BOT - h) for h, *r in levels for x, y in turn(rect(*r), item)]
        m = len(levels)
        faces = [(0, 1, 2, 3), tuple(4 * m - 1 - a for a in range(4)), *((4 * k + a, 4 * k + (a + 1) % 4, 4 * k + 4 + (a + 1) % 4, 4 * k + 4 + a) for k in range(m - 1) for a in range(4))]
        return self.poly(pts, faces, mat, dz, bevel)

    def poly(self, pts, faces, mat, dz=0, bevel=.03):
        me = bpy.data.meshes.new("poly")
        me.from_pydata([Vector(q) * MM for q in pts], [], faces)
        bm = bmesh.new()
        bm.from_mesh(me)
        bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
        bm.to_mesh(me)
        bm.free()
        ob = bpy.data.objects.new("poly", me)
        bpy.context.collection.objects.link(ob)
        if bevel:
            b = ob.modifiers.new("bevel", "BEVEL")
            b.width, b.segments, b.limit_method, b.angle_limit = bevel * MM, 2, "ANGLE", radians(35)
        return self._own(ob, mat, dz)

    def foot(self, u, v, a, b, item, dz=0, h=.2):
        """足の先とパッドをつなぐはんだ。a, b はパッドの幅と奥行き。"""
        self.loft([(.05, u - a / 2, v - b / 2, u + a / 2, v + b / 2), (.1, u - a * .47, v - b * .47, u + a * .47, v + b * .47), (h, u - a * .3, v - b * .3, u + a * .3, v + b * .3)], "tin", item, dz, .05)

    def diodes(self, dz=0, only=None):
        """1N4148W(SOD-123)。"""
        for d in self.d["diodes"]:
            if only and d["ref"] not in only:
                continue
            self.loft([(.12, -1.27, -.7, 1.27, .7), (.58, -1.38, -.8, 1.38, .8), (.66, -1.38, -.8, 1.38, .8), (1.26, -1.24, -.68, 1.24, .68)], "epoxy", d, dz, .05)
            self.loft([(1.25, -1.17, -.64, -.72, .64), (1.275, -1.17, -.64, -.72, .64)], "mark", d, dz, 0)
            self.print("T4", *turn([(.3, 0)], d)[0], PCB_BOT - 1.27 + dz, .85, "groove", .01, d["rot"] + 180, True)
            for k in (-1, 1):
                self.prism([(k * u, h) for u, h in ((1.3, .55), (1.52, .55), (1.6, .47), (1.6, .19), (1.68, .19), (1.92, .19), (1.92, .06), (1.6, .06), (1.47, .16), (1.47, .42), (1.3, .42))], -.3, .3, "tin", d, dz)
                if not dz:
                    self.foot(k * 1.77, 0, .66, 1.05, d)

    def sockets(self, dz=0, only=None):
        """Kailh CPG135001S30。外形は仕様書の寸法、細部は販売店の写真から。"""
        # 仕様書の図は裏から見た向き。左下を原点にした (右, 上) を、キーの座標へ移す
        at = lambda pts: [(7.275 - a, b + 1.45) for a, b in pts]
        shape = at([(.9, 0), (3.85, 0), (4.75, .95), (4.79, 1.5), (4.95, 1.86), (5.25, 2.1), (5.65, 2.2), (9.1, 2.2), (9.4, 2.33), (9.55, 2.65), (9.55, 6.85), (5.65, 6.85), (5.25, 6.76), (4.98, 6.52),
                    (4.85, 6.15), (4.72, 5.45), (4.45, 4.95), (4.1, 4.72), (3.7, 4.65), (.85, 4.65), (0, 3.8), (0, 1)])
        for k in self.d["keys"]:
            if only and k["ref"] not in only:
                continue
            put = lambda r: turn(at(rect(*r)), k)
            windows = [(1.4, 1.15, 3.0, 3.5), (6.5, 3.25, 8.1, 5.6)]
            self.solid(turn(shape, k), PCB_BOT - 1.8, PCB_BOT - .05, "socket", [put(w) for w in windows], dz=dz, bevel=.1)
            for (a, b, c, e), side in zip(windows, (-1, 1)):
                m = (b + e) / 2
                self.solid(put((a - .1, b - .1, c + .1, e + .1)), PCB_BOT - .7, PCB_BOT - .3, "black", dz=dz)
                for w in (-.42, .42):                    # 奥に見える接点のばね
                    self.solid(put((a + .1, m + w - .3, c - .1, m + w + .3)), PCB_BOT - 1.35, PCB_BOT - .6, "gold", dz=dz, bevel=.1)
                e0, e1 = (0, a + .12) if side < 0 else (c - .12, 9.55)
                self.solid(put((e0, m - .95, e1, m + .95)), PCB_BOT - 1.85, PCB_BOT - 1.6, "tin", dz=dz, bevel=.06)
                o0, o1 = (-1.85, .05) if side < 0 else (9.5, 11.4)
                for w in (-.5, .5):                      # 外へ出た足。2 枚に分かれている
                    self.solid(put((o0, m + w - .43, o1, m + w + .43)), PCB_BOT - 1.5, PCB_BOT - .06, "tin", dz=dz, bevel=.12)
                if not dz:
                    x0, x1 = 7.275 - (o0 + o1) / 2, m + 1.45
                    self.foot(x0, x1, 2.4, 2.3, k, h=.32)
            for x, y in ((0, 5.9), (5, 3.8)):            # 基板の穴に入る筒
                self.cyl(*turn([(x, y)], k)[0], 1.45, PCB_BOT - .1, PCB_BOT + 1.25, "socket", dz, .1)
                self.solid(turn(rect(x - .55, y - .4, x + .55, y + .4), k), PCB_BOT + 1.2, PCB_BOT + 1.26, "black", dz=dz)
            self.print("kailh", *turn(at([(4.75, 3.45)]), k)[0], PCB_BOT - 1.81 + dz, 2.3, "smoke", .02, k["rot"] + 270, True)

    def part(self, kind):
        return next((p for p in self.d["parts"] if p["kind"] == kind), None)

    def edge_x(self, y):
        """電源スイッチがある内側の縁の x。"""
        o, xs = self.d["outline"], []
        for (x0, y0), (x1, y1) in zip(o, o[1:] + o[:1]):
            if (y0 - y) * (y1 - y) < 0:
                xs.append(x0 + (x1 - x0) * (y - y0) / (y1 - y0))
        return max(xs) if self.side == "left" else min(xs)

    def back_parts(self, dz=0):
        # 電池コネクタ JST S2B-PH-SM4-TB。寸法は JST の図面
        p = {**self.part("battery_connector"), "rot": 0}
        shroud = [(-3.95, .25), (3.95, .25), (3.95, 5.5), (.8, 5.5), (.8, 4.7), (1.95, 4.7), (1.95, 4.4), (2.9, 4.4), (2.9, 2.9), (1.95, 2.9), (1.95, 1.1),
                  (-1.95, 1.1), (-1.95, 2.9), (-2.9, 2.9), (-2.9, 4.4), (-1.95, 4.4), (-1.95, 4.7), (-.8, 4.7), (-.8, 5.5), (-3.95, 5.5)]
        self.prism(shroud, -4.4, -.3, "ivory", p, dz, bevel=.06)
        self.prism([(-.35, .25), (-.35, 5.5), (.4, 5.5), (.4, 3.9), (1.6, 2.2), (1.6, .25)], -3.95, 3.95, "ivory", p, dz, "u", .06)
        for k in (-1, 1):
            self.loft([(2.85, k - .25, -3.4, k + .25, -.3), (3.35, k - .25, -3.4, k + .25, -.3)], "tin", p, dz, .08)
            self.prism([(1.5, .75), (1.9, .75), (2.25, .3), (4.2, .3), (4.2, .06), (2.05, .06), (1.75, .5), (1.5, .5)], k - .25, k + .25, "tin", p, dz, "u")
            self.foot(k, 3.4, .9, 2.2, p, dz, .24)
            self.loft([(.06, *sorted((k * 2.75, k * 4.05))[:1], -4.25, max(k * 2.75, k * 4.05), -1.6), (.24, min(k * 2.75, k * 4.05), -4.25, max(k * 2.75, k * 4.05), -1.6)], "tin", p, dz)
            self.loft([(.1, min(k * 3.9, k * 4.05), -4.1, max(k * 3.9, k * 4.05), -1.8), (1.9, min(k * 3.9, k * 4.05), -3.7, max(k * 3.9, k * 4.05), -2.2)], "tin", p, dz)
        # 電源スイッチ PCM12SMTR。寸法は KiCad の 3D モデル。q はレバーの向き
        p, q = {**self.part("power_switch"), "rot": 0}, 1 if self.side == "left" else -1
        span = lambda a, b: (min(q * a, q * b), max(q * a, q * b))
        def block(a, b, v0, v1, h0, h1, mat, inset=0.0, bevel=.04):
            u0, u1 = span(a, b)
            self.loft([(h0, u0, v0, u1, v1), (h1, u0 + inset, v0 + inset, u1 - inset, v1 - inset)], mat, p, dz, bevel)
        block(-1.05, 1.5, -3.25, 3.25, .06, .4, "black")
        block(-1.12, 1.57, -3.35, 3.35, .25, 1.42, "steel", .16, .07)
        for u in (-.35, .8):                              # 上面の長い溝
            block(u - .22, u + .22, -2.7, 2.7, 1.4, 1.43, "groove", 0, 0)
        for u in (-1.43, .78):
            for k in (-1, 1):
                v0, v1 = sorted((k * 3.2, k * 3.85))
                block(-u - .22 if u > 0 else -u - .3, -u + .22 if u > 0 else -u + .14, v0, v1, .06, .22, "steel")
        e = q * (self.edge_x(p["y"]) - p["x"])
        block(1.4, e + .5, -1.4, -.1, .45, 1.2, "black", 0, .1)
        for v in (-2.25, .75, 2.25):
            block(-1.9, -.95, v - .2, v + .2, .06, .24, "tin")
            u0, u1 = span(-2.05, -1.15)
            self.foot((u0 + u1) / 2, v, .95, .62, p, dz, .22)
        # センサーコネクタ JST SM06B-SRSS-TB。寸法は KiCad の 3D モデル
        if p := self.part("sensor_connector"):
            p = {**p, "rot": 0}
            self.prism([(-4, .1), (-3.35, .1), (-3.35, 2.2), (3.35, 2.2), (3.35, .1), (4, .1), (4, 1.5), (3.8, 1.7), (3.8, 2.96), (-3.8, 2.96), (-3.8, 1.7), (-4, 1.5)], -2.48, .4, "ivory", p, dz, bevel=.05)
            self.prism([(-3.4, .08), (-3.4, .42), (3.4, .42), (3.4, .08)], -2.3, .4, "ivory", p, dz, bevel=.03)
            self.loft([(.1, -4, .3, 4, 1.75), (2.96, -3.8, .3, 3.8, 1.75)], "ivory", p, dz, .06)
            for i in range(6):
                u = -2.5 + i
                self.loft([(1.15, u - .1, -1.9, u + .1, .4), (1.4, u - .1, -1.9, u + .1, .4)], "gold", p, dz)
                self.prism([(1.7, .62), (1.95, .62), (2.12, .2), (2.55, .2), (2.55, .06), (2.02, .06), (1.86, .48), (1.7, .48)], u - .11, u + .11, "tin", p, dz, "u", .02)
                self.foot(u, 2.2, .46, .85, p, dz, .17)
            for k in (-1, 1):
                a, b = sorted((k * 3.55, k * 4.3))
                self.loft([(.06, a, -2.6, b, -1.15), (.2, a, -2.6, b, -1.15)], "tin", p, dz)
                a, b = sorted((k * 3.9, k * 4.08))
                self.loft([(.1, a, -2.4, b, -1.3), (1.25, a, -2.3, b, -1.4)], "tin", p, dz)

    def plug(self, x, y0, y1, z0, z1, n, pitch, down, dz=0, w=None):
        """ケーブルの先のプラグ。down は、金具の見える窓が下(机の側)を向くとき。奥 (y1) が差し込む側。"""
        w = w or (n - 1) * pitch + 2
        face = z0 if down else z1
        lo, hi = (face - .01, face + .5) if down else (face - .5, face + .01)
        slots = [rect(x + (i - (n - 1) / 2) * pitch - pitch * .24, y0 + (y1 - y0) * .22, x + (i - (n - 1) / 2) * pitch + pitch * .24, y0 + (y1 - y0) * .72) for i in range(n)]
        cut = face + .45 if down else face - .45
        self.solid(rect(x - w / 2, y0, x + w / 2, y1), *sorted((cut, z1 if down else z0)), "ivory", dz=dz)
        self.solid(rect(x - w / 2, y0, x + w / 2, y1), lo, hi, "ivory", slots, dz=dz, bevel=.05)
        for r in slots:
            c = (r[0][0] + r[1][0]) / 2
            self.solid(rect(c - pitch * .15, r[0][1] + .1, c + pitch * .15, r[2][1] - .1), *sorted((cut - .05 if down else cut + .05, cut + (-.2 if down else .2))), "tin", dz=dz, bevel=.03)
        for k in (-1, 1):                                 # 両脇の、コネクタに引っかかる出っ張り
            self.solid(rect(*((x + k * (w / 2 - .1), y0 + .2) if k > 0 else (x - w / 2 - .3, y0 + .2)), *((x + w / 2 + .3, y1 - .6) if k > 0 else (x - w / 2 + .1, y1 - .6))),
                       z0 + (z1 - z0) * .3, z0 + (z1 - z0) * .7, "ivory", dz=dz, bevel=.05)

    def xiao(self, dz=0):
        """XIAO nRF52840 Plus。寸法と部品の位置は、Seeed が公開している基板データ・3D モデル・写真から測った。"""
        p = self.part("xiao")
        x, y, z = p["x"], p["y"], PCB_TOP + .08 + dz
        t, w, h, r = z + 1.2, 8.9, 10.49, 1.91         # t は基板の上面
        box = lambda u, v, a, b, z0, z1, mat, **k: self.solid(rect(x + u - a / 2, y + v - b / 2, x + u + a / 2, y + v + b / 2), z0, z1, mat, **k)
        rounded = lambda u, v, a, b, q: [(x + u + sx * (a / 2 - q) + q * cos(k), y + v + sy * (b / 2 - q) + q * sin(k)) for sx, sy, a0 in ((1, 1, 0), (-1, 1, 90), (-1, -1, 180), (1, -1, 270))
                                         for k in (radians(a0 + 15 * n) for n in range(7))]
        arc = lambda q, a0, a1, n=12: [(q * cos(radians(a0 + (a1 - a0) * i / n)), q * sin(radians(a0 + (a1 - a0) * i / n))) for i in range(n + 1)]
        corner = lambda sx, sy, a0: [(x + sx * (w - r) + u, y + sy * (h - r) + v) for u, v in arc(r, a0, a0 + 90, 8)]
        cut = lambda s, yy, q: [(x + s * (w - u), yy + v) for u, v in arc(q, 90, -90)]
        big = [y + 7.62 - 2.54 * i for i in range(7)]
        small = {-1: [y + 6.35 - 2.54 * i for i in range(6)], 1: [y - 1.27 - 2.54 * i for i in range(3)]}
        rows = {s: sorted(big + small[s], reverse=True) for s in (-1, 1)}
        body = [*corner(1, 1, 0), *corner(-1, 1, 90), *(q for yy in rows[-1] for q in cut(-1, yy, NOTCH)), *corner(-1, -1, 180), *corner(1, -1, 270),
                *(q for yy in rows[1][::-1] for q in cut(1, yy, NOTCH)[::-1])]
        holes = [circle(x + s * 7.62, yy, .5) for s in (-1, 1) for yy in big]
        for z0, z1, mat in ((z, z + .04, "xmask"), (z + .04, t - .04, "fr4"), (t - .04, t, "xmask")):
            self.solid(body, z0, z1, mat, holes)
        # 端子。大きい端子は丸穴つき、間の小さい端子は縁の切り欠きだけ
        for s in (-1, 1):
            for yy in rows[s]:
                end = [(x + s * w, yy + .45), *cut(s, yy, NOTCH), (x + s * w, yy - .45)]
                if yy in big:
                    a = 38.7
                    pad, hole = [*end, *((x + s * (7.62 + u), yy - v) for u, v in arc(.72, a, 360 - a, 30))], [circle(x + s * 7.62, yy, .45)]
                else:
                    pad, hole = [*end, *((x + s * (w - .4 - u), yy + v) for u, v in arc(.45, -90, 90))], []
                for a in (z - .03, t):
                    self.solid(pad, a, a + .03, "pad", hole)
                self.solid([*cut(s, yy, NOTCH), *cut(s, yy, NOTCH - .03)[::-1]], z - .03, t + .03, "pad")
                if hole:
                    self.solid(circle(x + s * 7.62, yy, .5), z, t, "pad", hole)
        # 裏の電池端子と検査用の端子
        for u in (-1, 1):
            box(u, -5.04, 1.02, 2.03, z - .03, z, "gold")
            for v in (6.03, 8.57):
                self.cyl(x + u * 1.27, y + v, .57, z - .03, z, "gold")
        # シールド缶とラベル
        self.solid(rounded(0, -1.77, 12.6, 10.65, .35), t, t + .35, "steel")
        self.solid(rounded(0, -1.77, 12.4, 10.45, .4), t + .3, t + 2, "steel", bevel=.16)
        self.solid(rounded(.1, -1.75, 11.7, 9.8, .5), t + 2, t + 2.04, "label")
        top = t + 2.045
        self.print("seeed studio", x + .1, y + 1.45, top, 10.4, "ink", .012)
        self.print("Model: XIAO-nRF52840-Plus", x - .3, y + .05, top, 9.4, "ink")
        self.print("FCC ID: Z4T-XIAO52840P", x - .9, y - .85, top, 8.2, "ink")
        band = lambda u, v, q, a0=48, a1=312: self.solid([(x + u + m * cos(radians(k)), y + v + m * sin(radians(k))) for m, ks in ((q, range(a0, a1 + 1, 8)), (q - .19, range(a1, a0 - 1, -8))) for k in ks], top, top + .02, "ink")
        mark = lambda u, v, a, b: box(u, v, a, b, top, top + .02, "ink")
        mark(-4.35, -3.95, .19, 1.7); mark(-3.95, -3.2, .8, .19); mark(-4.05, -3.95, .6, .19)
        band(-2.95, -3.95, .88); band(-2.85, -3.95, .48)
        band(-.45, -3.95, .85); band(.95, -3.95, .85); mark(.75, -3.95, .75, .19)
        seg = lambda a, b, q=.05: self.solid([(x + c[0] + m * (b[1] - a[1]) / ((b[0] - a[0]) ** 2 + (b[1] - a[1]) ** 2) ** .5 * q, y + c[1] - m * (b[0] - a[0]) / ((b[0] - a[0]) ** 2 + (b[1] - a[1]) ** 2) ** .5 * q)
                                               for c, m in ((a, 1), (b, 1), (b, -1), (a, -1))], top, top + .02, "ink")
        for a, b in (((2.8, -2.7), (5.1, -5.4)), ((5.1, -2.7), (2.8, -5.4)), ((3.3, -3.1), (3.5, -5)), ((4.6, -3.1), (4.4, -5)), ((3.5, -5), (4.4, -5)), ((3.2, -3.1), (4.7, -3.1)), ((3.4, -2.85), (4.5, -2.85))):
            seg(a, b)
        mark(3.95, -5.75, 2.3, .32)
        # USB Type-C。筒の中に舌が見える
        shell = lambda a, b, q: [(sx * (a / 2 - q) + q * cos(k), sy * (b / 2 - q) + q * sin(k)) for sx, sy, a0 in ((1, 1, 0), (-1, 1, 90), (-1, -1, 180), (1, -1, 270)) for k in (radians(a0 + 10 * n) for n in range(10))]
        mid, usb = t + 1.61, t + 3.21
        self.along(shell(8.94, 3.2, 1.2), 4.75, 12.05, "usb", (x, y, mid), [shell(8.34, 2.6, .95)])
        self.along(shell(8.34, 2.6, .95), 4.8, 6.6, "black", (x, y, mid))
        self.along(shell(8.8, 3.06, 1.15), 4.72, 4.95, "usb", (x, y, mid))
        box(0, 4.75, 7.4, .12, t, t + .75, "black")
        self.along(shell(6.7, .7, .2), 6.5, 11.4, "black", (x, y, mid))
        for i in range(12):
            for k in (-1, 1):
                box(-2.75 + .5 * i, 9.6, .25, 3, mid + k * .35 - .02, mid + k * .35 + .02, "gold")
        for s in (-1, 1):
            box(s * 1.85, 7.3, .85, .62, usb - .02, usb + .008, "black")
            box(s * 1.85, 7.3, .34, .56, usb - .02, usb + .03, "usb", bevel=.02)
            box(s * 1.75, 5.95, 1.85, .5, usb - .02, usb + .008, "black")
            box(s * 2.48, 5.25, .4, 1.02, usb - .02, usb + .008, "black")
            for v in (5.19, 9.39):
                self.solid(rounded(s * 4.45, v, .95, 1.8, .45), t, t + .1, "tin", bevel=.04)
                box(s * 4.42, v, .3, 1.1, t, t + 1.3, "usb")
        for u, a in [(k * s, .5) for k in (2.4, 3.2) for s in (-1, 1)] + [(-1.75 + .5 * i, .24) for i in range(8)]:
            box(u, 4.42, a, .85, t, t + .16, "tin", bevel=.04)
        # リセットボタン、LED、アンテナなど
        box(-5.72, 8.57, 1.75, 2.75, t, t + .55, "black", bevel=.06)
        self.solid([(x - 5.72 + u, y + 8.57 + v) for u, v in ((.35, 1.15), (.72, .75), (.72, -.75), (.35, -1.15), (-.35, -1.15), (-.72, -.75), (-.72, .75), (-.35, 1.15))], t + .5, t + .72, "steel", bevel=.05)
        self.cyl(x - 5.72, y + 8.57, .42, t + .7, t + .98, "socket", bevel=.08)
        for u in (-.38, .38):
            for v in (-1.5, 1.5):
                box(-5.72 + u, 8.57 + v, .5, .35, t, t + .14, "tin", bevel=.03)
        box(5.75, 7.75, 1.15, 1.15, t, t + .5, "led", bevel=.05)
        chips = [(5.71, 9.78, 1.05, .52, .4, "white"), (-5.13, -9.41, 1.35, .6, .5, "smd"), (1.77, -7.85, .55, .32, .25, "smd"), (-1.7, -9.4, 3.9, 1.6, .95, "chip")]
        for u, v, a, b, c, mat in chips:
            q = a * .16
            box(u, v, a - 2 * q, b, t, t + c, mat, bevel=.03)
            for s in (-1, 1):
                box(u + s * (a - q) / 2, v, q, b, t, t + c * .97, "tin", bevel=.03)
        box(-1.2, -9.4, .6, .8, t + .95, t + .97, "white"); box(-1.2, -9.4, .34, .5, t + .96, t + .98, "chip")
        box(-1.68, -9.4, .14, .8, t + .95, t + .97, "white"); box(-.65, -9.4, .3, .3, t + .95, t + .97, "white")
        for u in (3.42, 5.71):
            for v in (-8.06, -8.95, -9.84):
                box(u, v, 1.02, .55, t, t + .15, "tin", bevel=.07)
        for body, u, v, a in (("RST", -5.72, 5.7, 1.9), ("USR", 5.75, 5.95, 1.9), ("CH", 5.75, 8.88, .9)):
            self.print(body, x + u, y + v, t, a, "mark", .01, 90)

    def print(self, body, x, y, z, width, mat, bold=0.0, turn_z=0, flip=False):
        """面に印刷した文字。幅が width mm になるように大きさを合わせる。flip は基板の裏から読む向き。"""
        cu = bpy.data.curves.new("print", "FONT")
        cu.body, cu.size, cu.offset, cu.extrude = body, .1, bold * MM, .008 * MM
        cu.align_x, cu.align_y = "CENTER", "CENTER"
        ob = bpy.data.objects.new("print", cu)
        bpy.context.collection.objects.link(ob)
        if (body, bold) not in WIDTHS:
            bpy.context.view_layer.update()
            WIDTHS[body, bold] = ob.dimensions.x / cu.size
        cu.size = width * MM / WIDTHS[body, bold]
        ob.location, ob.rotation_euler = Vector((x, y, z)) * MM, (0, pi if flip else 0, radians(turn_z))
        return self._own(ob, mat)

    def along(self, profile, y0, y1, mat, at, holes=()):
        """左右と高さで描いた輪郭 (x, z) を、奥行き方向に y0 から y1 まで押し出す。at は原点の位置。"""
        ob = self.solid(profile, 0, y1 - y0, mat, holes)
        turn_y = Matrix(((1, 0, 0, 0), (0, 0, -1, 0), (0, 1, 0, 0), (0, 0, 0, 1)))
        ob.matrix_world = Matrix.Translation((Vector(at) + Vector((0, (y0 + y1) / 2, 0))) * MM) @ turn_y
        return ob

    def across(self, profile, x0, x1, mat, at, bevel=0.0):
        """奥行きと高さで描いた輪郭 (y, z) を、左右方向に x0 から x1 まで押し出す。at は原点の位置。"""
        ob = self.solid(profile, 0, x1 - x0, mat, bevel=bevel)
        turn_x = Matrix(((0, 0, 1, 0), (1, 0, 0, 0), (0, 1, 0, 0), (0, 0, 0, 1)))
        ob.matrix_world = Matrix.Translation((Vector(at) + Vector(((x0 + x1) / 2, 0, 0))) * MM) @ turn_x
        return ob

    def encoder(self, dz=0):
        """CKW12(基板 1 枚の低い型)。寸法は販売元の写真と公開されている図面から測った。"""
        p = self.part("encoder")
        x, y, z = p["x"], p["y"], PCB_TOP + 1.5 + dz      # z はモジュール基板の下面。ピンヘッダーの分だけ浮く
        at, axis = (x, y, z), 6.14
        arch = lambda r, a0=0: [(r * cos(radians(a)), axis + r * sin(radians(a))) for a in range(a0, 181 - a0, 6)]
        rounded = lambda w, r: [(sx * (w - r) + r * cos(a), sy * (w - r) + r * sin(a)) for sx, sy, a0 in ((1, 1, 0), (-1, 1, 90), (-1, -1, 180), (1, -1, 270))
                                for a in (radians(a0 + 10 * t) for t in range(10))]
        move = lambda pts: [(x + u, y + v) for u, v in pts]
        corners = [(sx * 7, sy * 7) for sx in (-1, 1) for sy in (-1, 1)]
        # 基板。中央の穴にホイールが入る
        self.solid(move(rounded(9, 2)), z, z + 1.6, "module", [move(rect(-5.4, -5.4, 5.4, 5.4)), *(circle(x + a, y + b, 1.05, 24) for a, b in corners)])
        for a, b in corners:
            self.solid(circle(x + a, y + b, 1.75), z - .04, z, "steel", [circle(x + a, y + b, 1.05)])
            self.cyl(x + a, y + b, 1.9, z - .75, z - .04, "black", bevel=.2)
        # ピンヘッダー。手前 3 本、奥 2 本(中央は抜いてある)
        for yy, pins in ((-7.5, (-2.5, 0, 2.5)), (7, (-2.5, 2.5))):
            for xx in (-2.5, 0, 2.5):
                self.solid(rect(x + xx - 1.24, y + yy - 1.2, x + xx + 1.24, y + yy + 1.2), z - 1.5, z - .02, "black", bevel=.2)
            for xx in pins:
                self.solid(rect(x + xx - .32, y + yy - .32, x + xx + .32, y + yy + .32), z - 5.2, z + 2.3, "gold", bevel=.08)
        # エンコーダ本体(左)と押しボタン(右)
        self.across([(-2.9, 1.7), *reversed([(-u, v) for u, v in arch(2.85)][::-1]), (2.9, 1.7)][::-1], -8.7, -6.4, "steel", at, .12)
        self.across(rect(-4.3, 1.62, 4.3, 2.9), -8.8, -6.2, "steel", at, .1)
        self.across([(1.35 * cos(radians(a)), axis + 1.35 * sin(radians(a))) for a in range(0, 360, 10)], -8.85, -8.6, "dark", at)
        self.across([(.8 * cos(radians(a)), axis + .8 * sin(radians(a))) for a in range(0, 360, 60)], -8.95, -8.6, "white", at)
        self.across(rect(-3, 1.62, 3, 3.3), 5.5, 8.7, "steel", at, .15)
        self.across(rect(-1.2, 3.3, 1.2, 3.95), 6.3, 7.9, "dark", at, .1)
        # 軸とホイール(溝 16 本)
        self.across([(1.9 * cos(radians(a)), axis + 1.9 * sin(radians(a))) for a in range(0, 360, 8)], -6.4, 8.7, "white", at, .2)
        wheel = []
        for i in range(384):
            d = min(i % 24, 24 - i % 24) / 8
            r = 6.44 - (.47 * (1 - d * d) if d < 1 else 0)
            wheel.append((r * sin(2 * pi * i / 384), axis + r * cos(2 * pi * i / 384)))
        self.across(wheel, -4.5, 4.5, "white", at, .35)
        # ハウジング。1 個の樹脂部品なので、ブール演算で作って角を丸める
        body = self._mesh(move(rounded(9, 1.7)), z + 1.62, z + 10.2)
        side = [(-9.5, 1), (9.5, 1), (9.5, axis), *arch(4.0, 6), (-9.5, axis)]
        low = lambda w, h, r: [(-4.5, 0), (4.5, 0), (4.5, h), (w, h), *arch(r), (-w, h), (-4.5, h)]
        self._cut(body, self._mesh(side, -10, 10, at), "INTERSECT")
        self._cut(body, self._mesh(rect(-7, 0, 7, 12), -5.2, 5.2, at))
        self._cut(body, self._mesh(low(3.05, 4.1, 3.05), -10, -5, at))
        self._cut(body, self._mesh(low(2.05, 3.9, 2.05), 5, 10, at))
        for kind, opts in (("REMESH", dict(mode="VOXEL", voxel_size=.1 * MM)), ("SMOOTH", dict(factor=.5, iterations=8))):
            m = body.modifiers.new(kind, kind)
            for k, v in opts.items():
                setattr(m, k, v)
        self._apply(body)
        body.data.shade_smooth()
        self._own(body, "white")

    @staticmethod
    def _mesh(pts, a, b, at=None):
        """輪郭を押し出した閉じたメッシュ。at があれば左右方向、なければ上下方向に押し出す。"""
        n = len(pts)
        if at:
            vs = [(at[0] + w, at[1] + u, at[2] + v) for w in (a, b) for u, v in pts]
        else:
            vs = [(u, v, w) for w in (a, b) for u, v in pts]
        me = bpy.data.meshes.new("part")
        me.from_pydata([Vector(v) * MM for v in vs], [], [tuple(range(n))[::-1], tuple(range(n, 2 * n)), *((i, (i + 1) % n, n + (i + 1) % n, n + i) for i in range(n))])
        ob = bpy.data.objects.new("part", me)
        bpy.context.collection.objects.link(ob)
        return ob

    @staticmethod
    def _apply(ob):
        bpy.context.view_layer.update()
        ob.data = bpy.data.meshes.new_from_object(ob.evaluated_get(bpy.context.evaluated_depsgraph_get()))
        ob.modifiers.clear()

    def _cut(self, ob, tool, how="DIFFERENCE"):
        m = ob.modifiers.new("cut", "BOOLEAN")
        m.object, m.operation, m.solver = tool, how, "EXACT"
        self._apply(ob)
        bpy.data.objects.remove(tool)

    def tape(self, dz=0):
        """XIAO を仮止めするカプトンテープ。両脇の端子は隠さない。"""
        p = self.part("xiao")
        top = [(-19, 11.2), (-11.3, 11.25), (-10.4, 13.45), (-8, 13.45), (-7.2, 14.46), (3.3, 14.46)]
        self.across([*top, *((u, v + .12) for u, v in reversed(top))], -5, 5, "kapton", (p["x"], p["y"], dz))

    def solder(self, spots):
        """XIAO の端子のはんだ。基板のパッドから端子の側面へ這い上がり、上面にも薄く回る。spots は (左右 -1/1, 上から何番目)。.5 番目は間の小さい端子。"""
        p = self.part("xiao")
        for s, i in spots:
            grid = []
            for a in range(-12, 13):
                t = pi / 2 * a / 12
                v = sin(t)
                pad = .31 * max(1 - v ** 6, 0) ** .5      # 基板のパッドの縁
                row = [(-q * cos(t), q * v, 1.262 + w * cos(t) ** .5) for q, w in ((NOTCH + .13, 0), (NOTCH + .1, .02), (NOTCH + .05, .03), (NOTCH - .02, .02), (NOTCH - .06, 0))]
                for n in range(1, 17):                   # 切り欠きの壁から、パッドの縁へなだらかに下りる
                    m = (n / 16) ** 2.2
                    row.append((-(NOTCH - .06) * cos(t) * (1 - m) + pad * m, (NOTCH - .06 + .2 * m) * v, 1.26 * (1 - n / 16)))
                grid.append([(s * u, vv, w) for u, vv, w in row])
            self.skin(grid, (p["x"] + s * 8.9, p["y"] + 7.62 - 2.54 * i, PCB_TOP + .05), "tin")

    def battery_joints(self):
        """XIAO の電池端子につないだ、基板の裏のはんだ。"""
        p = self.part("xiao")
        for u in (-.99, 1.01):
            self.joint(p["x"] + u, p["y"] - 5.52, PCB_BOT - .05, .63, .3, .75, down=True, long=1.15)
            self.cyl(p["x"] + u, p["y"] - 5.52, .3, PCB_BOT - 1.1, PCB_TOP, "gold")

    def skin(self, grid, at, mat, dz=0, loop=False):
        """点の格子を面で張る。loop は最後の列を最初の列につなぐ。"""
        n, m = len(grid), len(grid[0])
        me = bpy.data.meshes.new("skin")
        me.from_pydata([Vector(q) * MM for row in grid for q in row], [],
                       [(a * m + b, (a + 1) % n * m + b, (a + 1) % n * m + b + 1, a * m + b + 1) for a in range(n if loop else n - 1) for b in range(m - 1)])
        me.update()
        me.shade_smooth()
        ob = bpy.data.objects.new("skin", me)
        ob.location = Vector(at) * MM
        bpy.context.collection.objects.link(ob)
        return self._own(ob, mat, dz)

    def joint(self, x, y, z, r1, r0, h, dz=0, down=False, half=False, long=None):
        """穴のはんだ。r0 が 0 なら線のない状態(浅い山)、それ以外は半径 r0 の線へ這い上がる、すそ広がりの形。long は縦長のパッドの奥行き方向の半径。"""
        ts = [pi / 2 * n / 12 for n in range(13)]
        k, ry = -1 if down else 1, long or r1
        turns = [pi * n / 24 for n in range(25)] if half else [2 * pi * n / 48 for n in range(48)]
        grid = []
        for a in turns:
            e = r1 * ry / ((ry * cos(a)) ** 2 + (r1 * sin(a)) ** 2) ** .5
            prof = [(e - (e - r0) * sin(t), h * (1 - cos(t))) for t in ts] if r0 else [(e * cos(t), h * sin(t) ** 1.6) for t in ts]
            grid.append([(r * cos(a), r * sin(a), k * w) for r, w in prof])
        return self.skin(grid, (x, y, z), "tin", dz, not half)

    def probe(self, tip, away, mat):
        """テスターの棒。tip に先端を当て、away の向きへ伸ばす。"""
        a, d = Vector(tip), Vector(away).normalized()
        for r1, r2, p, q, m in ((.08, .5, 0, 5, "steel"), (.5, .5, 5, 9, "steel"), (1.5, 1.7, 9, 40, mat)):
            bpy.ops.mesh.primitive_cone_add(vertices=48, radius1=r1 * MM, radius2=r2 * MM, depth=(q - p) * MM)
            ob = bpy.context.object
            bpy.ops.object.shade_smooth_by_angle(angle=radians(40))
            ob.matrix_world = Matrix.Translation((a + d * (p + q) / 2) * MM) @ Vector((0, 0, 1)).rotation_difference(d).to_matrix().to_4x4()
            self._own(ob, m)

    def switch(self, k, dz=0):
        """Kailh Choc V2(PG1353)。寸法は Kailh の図面。ピン 2 本は奥(USB 側)。"""
        up = lambda z: PCB_BOT - PLATE_TOP - z            # プレートの上面からの高さを、loft の h に直す
        self.loft([(up(-2.2), -6.75, -6.75, 6.75, 6.75), (up(-1.6), -6.95, -6.95, 6.95, 6.95), (up(.1), -6.95, -6.95, 6.95, 6.95)], "epoxy", k, dz, .06)
        self.loft([(up(.1), -6.9, -6.9, 6.9, 6.9), (up(1.6), -6.9, -6.9, 6.9, 6.9), (up(3.1), -6.15, -6.15, 6.15, 6.15)], "dark", k, dz, .22)
        for s in (-1, 1):
            # プレートに載るつば。奥と手前だけにあり、左右の中央は切れている
            wing = [(-7.5, s * 5), (-7.5, s * 6.9), (-7.33, s * 7.33), (-6.9, s * 7.5), (6.9, s * 7.5), (7.33, s * 7.33), (7.5, s * 6.9), (7.5, s * 5)]
            self.solid(turn(wing, k), PLATE_TOP, PLATE_TOP + .83, "dark", dz=dz, bevel=.1)
            self.loft([(up(-1.9), *sorted((s * 6.8, s * 7.2))[:1], -2, max(s * 6.8, s * 7.2), 2), (up(-1.2), min(s * 6.8, s * 6.98), -2, max(s * 6.8, s * 6.98), 2)], "epoxy", k, dz)
            for v in (-2.55, 2.55):                       # 上下のケースを留める爪
                slot = [(s * x, up(z)) for x, z in ((5.9, 3.13), (6.16, 3.13), (6.93, 1.6), (6.93, .1), (5.9, .1))]
                self.prism(slot, v - .8, v + .8, "black", k, dz, "v", 0)
                self.loft([(up(.1), min(s * 6.5, s * 7.05), v - .62, max(s * 6.5, s * 7.05), v + .62), (up(.65), min(s * 6.5, s * 6.97), v - .62, max(s * 6.5, s * 6.97), v + .62)], "socket", k, dz)
        # 軸。十字の周りを丸い筒が囲む
        at, top = (k["x"], k["y"]), PLATE_TOP + 6.4
        self.cyl(*at, 3.45, PLATE_TOP + 3.05, PLATE_TOP + 3.12, "black", dz)
        self.solid(circle(*at, 3.25, 64), PLATE_TOP + 2.6, top, "stem", [circle(*at, 2.75, 64)], dz=dz, bevel=.07)
        self.cyl(*at, 2.8, PLATE_TOP + 2.6, PLATE_TOP + 3.3, "stem", dz)
        cross = [(.65, .65), (.65, 2), (-.65, 2), (-.65, .65), (-2, .65), (-2, -.65), (-.65, -.65), (-.65, -2), (.65, -2), (.65, -.65), (2, -.65), (2, .65)]
        self.solid(turn(cross, k), PLATE_TOP + 3, top, "stem", dz=dz, bevel=.06)
        self.print("kailh", *turn([(0, 4.75)], k)[0], PLATE_TOP + 3.11 + dz, 5.2, "smoke", .02, k["rot"] + 180)
        # 下に出る軸、ピン 2 本、位置決めの細いピン
        self.solid(circle(*at, 2.4, 48), PCB_TOP - 3.3, PCB_TOP + .1, "epoxy", dz=dz, bevel=.45)
        for (x, y), w, mat in (((0, 5.9), .4, "gold"), ((5, 3.8), .4, "gold"), ((-5, -5.15), .25, "tin")):
            self.loft([(PCB_BOT - PCB_TOP - .1, x - w, y - .15, x + w, y + .15), (PCB_BOT - PCB_TOP + 2.5, x - w, y - .15, x + w, y + .15), (PCB_BOT - PCB_TOP + 3, x - w * .4, y - .1, x + w * .4, y + .1)], mat, k, dz)
        self.solid(turn(rect(-2.75, -6.4, 2.75, -3.45), k), PCB_TOP - .01, PCB_TOP + .05, "black", dz=dz)

    def keys(self, dz_switch=0, dz_cap=None, only=None, home=("SW23",)):
        """dz_switch が None ならスイッチを、dz_cap が None ならキーキャップを描かない。"""
        for k in self.d["keys"]:
            if only and k["ref"] not in only:
                continue
            if dz_switch is not None:
                self.switch(k, dz_switch)
            if dz_cap is not None:
                m = Matrix.Translation(Vector((k["x"], k["y"], 16.4)) * MM) @ Matrix.Rotation(radians(k["rot"] + 180), 4, "Z")
                thumb = k["ref"] in ({"SW43", "SW44", "SW45"} if self.side == "left" else {"SW40", "SW41"})
                self.stl("keycap_home" if k["ref"] in home else "keycap", "keycap2" if thumb else "keycap", dz_cap, matrix=m)

    # ---- ケースに入れるもの ----------------------------------------------------------------------------------------
    def inserts(self, dz=0):
        for h in self.d["holes"]:
            z = 4.5 if (self.side, h["ref"]) == ("right", "H1") else 6.5
            self.solid(circle(h["x"], h["y"], 1.75), z, z + 3, "brass", [circle(h["x"], h["y"], .9)], dz=dz, bevel=.1)

    def magnets(self, dz=0):
        for x, y in MAGNETS_LEFT:
            self.cyl(x if self.side == "left" else 85 - x, y, 3, .6, 2.6, "steel", dz, .12)

    def legs(self, angle=0, dz=0, dx_pin=0):
        x, z = LEG_PIN[self.side]
        for which, end in LEG_PIN_Y.items():
            c = Vector((x, end, z)) * MM
            a = radians(angle and (-angle if which == "front" else angle + 10))
            m = Matrix.Translation(c) @ Matrix.Rotation(a, 4, "X") @ Matrix.Translation(-c)
            self.stl(f"{self.side}_leg_{which}", "holder", dz, matrix=m)
            ob = self.solid(circle(0, 0, 1.5), -5, 5, "steel", bevel=.12)
            ob.matrix_world = Matrix.Translation(c + Vector((dx_pin, 0, 0)) * MM) @ Matrix.Rotation(pi / 2, 4, "Y")

    def battery(self, dz=0, plug_dz=0):
        x, y = BATTERY[self.side]
        self.solid(rect(x, y, x + 37, y + 20), 1.3, 6.9, "foil", dz=dz, bevel=.9)
        a = self.side == "left"
        self.solid(rect(x + (33 if a else 0), y - .05, x + (37.1 if a else 4), y + 20.05), 1.2, 7.0, "tape", dz=dz, bevel=.6)
        j = self.part("battery_connector")
        x0, s = (x + 37, 1) if a else (x, -1)
        for i, c in ((1, "red"), (-1, "black")):
            self.wire([(x0, y + 12 + i, 4.5 + dz), (x0 + s * 4, y + 14 + i, 4.5 + dz), (j["x"] + i, j["y"] - 14, 5.5 + dz), (j["x"] + i, j["y"] - 9, 6.5 + dz)], c)
        self.plug(j["x"], j["y"] - 10, j["y"] - 3.5, 4.6, 8.4, 2, 2, False, dz, 5.2)

    def knob(self, dx=0):
        y = self.part("power_switch")["y"] - .75
        m = Matrix.Translation(Vector((self.edge_x(y), y, 7.35)) * MM)
        if self.side == "right":
            m = m @ Matrix.Rotation(pi, 4, "Z")
        self.stl("power_switch_knob", "accent" if dx else "holder", dx=dx, matrix=m)

    def plate_screws(self, dz=0):
        for h in self.d["holes"]:
            self.solid(circle(h["x"], h["y"], 1.75), 12.0, 13.3, "steel", dz=dz, bevel=.25)
            self.solid(rect(h["x"] - .9, h["y"] - .18, h["x"] + .9, h["y"] + .18), 13.28, 13.34, "black", dz=dz)
            self.solid(rect(h["x"] - .18, h["y"] - .9, h["x"] + .18, h["y"] + .9), 13.28, 13.34, "black", dz=dz)
            self.cyl(h["x"], h["y"], 1, 6, 12.1, "steel", dz)

    # ---- トラックボール(右だけ) ------------------------------------------------------------------------------------
    def sensor(self, dz=0, wires=True, plug=True, loose=False):
        """センサー基板(siderakb/pmw3610-pcb)。レンズの面が上で、J1 の列が手前。loose はケーブルを J1 の外側へ伸ばす。"""
        x, y, _ = BALL
        bot, top = 3.85, 5.45
        at = lambda u, v: (x + v, y + u)                  # 基板の設計データ(部品面から見た座標)をケースの座標に直す
        many = lambda rings: [[at(*p) for p in r] for r in rings]
        edge = many(SENSOR["edge"])
        self.solid(edge[0], bot, top, "mask", [*edge[1:], *(circle(*at(u, v), d / 2, 24) for u, v, d in SENSOR["drills"])], dz)
        for face, z, s in (("front", bot, -1), ("back", top, 1)):
            for i, (kind, mat) in enumerate((("copper", "mask_cu"), ("pads", "gold"), ("silk", "white"))):
                rings = many(SENSOR[face][kind])
                a, b = sorted((z + s * .012 * i, z + s * .012 * (i + 1)))
                holes = [circle(*at(u, v), d / 2, 24) for u, v, d in SENSOR["drills"] if d < 2] if kind == "pads" else []
                self.solid(rings[0], a, b, mat, [*rings[1:], *holes], dz)
        box = lambda u0, v0, u1, v1: rect(*at(u0, v0), *at(u1, v1))
        # 部品面。チップ部品、電源 IC、センサー本体
        for q in SENSOR["parts"]:
            (u, v), upright = q["at"], abs(q["rot"]) == 90
            if q["ref"] in ("U1", "R1", "C10"):
                continue
            if q["ref"] == "U2":
                self.solid(box(-1.52, 8.8, .08, 11.7), bot - 1.2, bot - .1, "black", dz=dz, bevel=.08)
                for pu, pv in ((-2.0, 11.2), (-2.0, 10.25), (-2.0, 9.3), (.55, 9.3), (.55, 11.2)):
                    self.solid(box(pu - .5, pv - .2, pu + .5, pv + .2), bot - .3, bot - .05, "steel", dz=dz)
                continue
            for lo, hi, m in ((-.45, .45, "smd"), (-.82, -.45, "steel"), (.45, .82, "steel")):
                self.solid(box(u - .4, v + lo, u + .4, v + hi) if upright else box(u + lo, v - .4, u + hi, v + .4), bot - .85, bot - .05, m, dz=dz, bevel=.03)
        self.solid(box(-4.95, -11.3, 4.95, 5.95), bot - 2.95, bot - .1, "black", dz=dz, bevel=.15)
        self.solid(box(-4.2, -11.2, 4.2, 5.85), bot - .1, top + .15, "black", dz=dz, bevel=.1)
        for v in (-10.2, 4.8):
            self.solid(box(-1.6, v - .5, 1.6, v + .5), bot - 2.97, bot - 2.9, "socket", dz=dz)
        self.cyl(*at(-3.6, 4.6), .45, bot - 2.97, bot - 2.9, "socket", dz)
        self.text("PMW3610DM", *at(0, .8), bot - 2.95 + dz, 1.3, -90, "socket", True)
        self.cyl(*at(0, -2.7), .7, bot - 2.98, bot - 2.9, "dark", dz)
        for u, v, d in SENSOR["drills"]:
            if d == .75:
                s = 1 if u > 0 else -1
                self.solid(box(u - .25, v - .2, u + .25, v + .2), bot - 1.2, top + .7, "steel", dz=dz, bevel=.04)
                self.solid(box(*sorted((s * 4.9, u))[:1], v - .2, max(s * 4.9, u), v + .2), bot - 1.35, bot - 1.1, "steel", dz=dz)
                self.joint(*at(u, v), top, .6, .24, .6, dz)
        self.blob(*at(8.5, 4.9), bot, .55, -.35, dz, 1.75)   # JP1 の 1-2 をつないだはんだ
        # レンズ LM18。四角い外枠の内側に、大小 2 個のレンズがある
        z = top + dz
        lens = self._mesh(box(-4.5, -7.8, 4.5, 6.0), z + .2, z + 4)
        self._cut(lens, self._mesh(box(-3.5, -6.8, 3.5, 5.0), z + 2.2, z + 5))
        self._cut(lens, self._mesh(box(-2, -4.2, 2, -.3), z + 1.2, z + 3))
        self._own(lens, "lens")
        self.blob(*at(0, 2.3), top + 2.15, 2.1, 1.3, dz, mat="lens")
        self.blob(*at(0, -2.2), top + 1.15, 1.15, .7, dz, mat="lens")
        # J1。1 番が VIN、6 番が Mot
        cols = ["red", "black", "yellow", "green", "accent", "purple"]
        j = self.part("sensor_connector")
        for i in range(6):
            px, py = at(-10.25, 6.35 - 2.54 * i)
            if wires:
                self.joint(px, py, top, .82, .3, .85, dz)
                self.cyl(px, py, .25, bot - .8, top + 1, "steel", dz)
                if loose:
                    self.cyl(px, py - 2.9, 1.12, 8.4, 8.6, "mark", dz)
                    self.text(str(i + 1), px, py - 2.9, 8.65 + dz, 1.7, -90, "black")
                    path = [(px, py, 6.3), (px, py - 1.6, 7.6), (px + .3 * (x - px), py - 9, 6.6), (x + 2.5 - i, py - 13, 5.4), (x + 2.5 - i, py - 17, 5.4)]
                else:
                    path = [(px, py, 5.8), (px + 1, py + .4, 7.0), (x + 10, y - 5.4 + .5 * (5 - i), 6.6), (j["x"] - 9, j["y"] - 9 + .4 * (5 - i), 6.6), (j["x"] + 2.5 - i, j["y"] - 6.8, 7.8)]
                self.wire(path, cols[i], .36, dz)
        if wires and loose:
            self.plug(x, y - 31.5, y - 26.5, 4.4, 6.2, 6, 1, False, dz, 6.5)
        elif wires and plug:
            self.plug(j["x"], j["y"] - 7.4, j["y"] - 2.4, 7, 8.7, 6, 1, True, dz, 6.5)

    def blob(self, x, y, z, r, h, dz=0, stretch=1.0, mat="steel"):
        """はんだやレンズのふくらみ。h が負なら下向き。stretch は左右方向の伸び。"""
        ob = self.sphere(x, y, z, 1, mat, dz)
        ob.scale = (r * stretch, r, abs(h))
        return ob

    def text(self, body, x, y, z, size, turn_z=0, mat="accent", flip=False):
        """部品の横に置く番号。flip は基板の裏から読む向き。"""
        cu = bpy.data.curves.new("text", "FONT")
        cu.body, cu.size, cu.extrude, cu.offset = body, size * MM, .05 * MM, .05 * MM
        cu.align_x, cu.align_y = "CENTER", "CENTER"
        ob = bpy.data.objects.new("text", cu)
        bpy.context.collection.objects.link(ob)
        ob.location = Vector((x, y, z)) * MM
        ob.rotation_euler = (0, pi if flip else 0, radians(turn_z))
        return self._own(ob, mat)

    def sensor_plug(self):
        """J2 に挿したプラグと線、1〜6 番の信号名。"""
        j = self.part("sensor_connector")
        names = ["VIN", "GND", "SDIO", "SCLK", "nCS", "Mot"]
        self.plug(j["x"], j["y"] - 5.6, j["y"] - .4, PCB_BOT - 2.1, PCB_BOT - .5, 6, 1, True, w=6.5)
        for i, c in enumerate(["red", "black", "yellow", "green", "accent", "purple"]):
            px = j["x"] + 2.5 - i
            self.wire([(px, j["y"] - 5, 7.9), (px, j["y"] - 8, 7.8), (px + (2.5 - i) * .5, j["y"] - 15, 7.2)], c, .36)
            self.text(f"{i + 1} {names[i]}", px + (2.5 - i) * .35, j["y"] + 5.6, PCB_BOT - .1, 1.15, 90, "mark", True)

    def holder(self, dz_base=0, dz_spacer=None, dz_cup=0, dz_balls=None):
        """dz_spacer が None ならスペーサーを入れない(標準の組み方)。dz_balls は支持球 3 個の持ち上げ量(None なら受けに入った状態)。"""
        self.stl("right_ball_base", "holder", dz_base)
        if dz_spacer is not None:
            self.stl("right_ball_spacer_plus0.4", "accent", dz_spacer)
        self.stl("right_ball_cup", "holder", dz_cup + CUP_DROP)
        for x, y, z in SUPPORT_BALLS:
            self.sphere(BALL[0] + x, BALL[1] + y, BALL[2] + z, 1, "ceramic", dz_cup if dz_balls is None else dz_balls)

    def sensor_screws(self, dz=0):
        for a, b in SENSOR_SCREWS:
            x, y = BALL[0] + a, BALL[1] + b
            self.cyl(x, y, 1, 2.2, 13.4, "steel", dz)
            bpy.ops.mesh.primitive_cone_add(vertices=48, radius1=2.1 * MM, radius2=1 * MM, depth=1.2 * MM, location=(x * MM, y * MM, 1.8 * MM))
            self._own(bpy.context.object, "steel", dz)
            for w, h in ((1.0, .2), (.2, 1.0)):
                self.solid(rect(x - w, y - h, x + w, y + h), 1.15, 1.22, "black", dz=dz)

    def trackball(self, dz=0):
        self.sphere(*BALL, 12.5, "ball", dz)
