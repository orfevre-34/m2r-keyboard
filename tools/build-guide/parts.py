"""組み立て図に描く部品。寸法は mm、座標はケースの STL と同じ(+x 右、+y 奥、z は机から)。"""
import json
from math import cos, pi, radians, sin
from pathlib import Path

import bpy
from mathutils import Matrix, Vector

ROOT = Path(__file__).resolve().parents[2]
STL = ROOT / "hardware/case/stl"
BOARD = json.loads((Path(__file__).parent / "board.json").read_text())
MM = 0.1                       # 1 mm = 0.1 Blender 単位

PCB_BOT, PCB_TOP, PLATE_TOP = 9.5, 11.1, 13.3
BALL = (51.0, -62.5, 24.2)     # スペーサー 0 番のときのボール中心
SUPPORT_BALLS = [(13.009, 0, 3.608), (-4.0, 9.2, -9.033), (-4.0, -9.2, -9.033)]
SENSOR_SCREWS = [(sx * 12.75, sy * 8.75) for sx in (-1, 1) for sy in (-1, 1)]
MAGNETS_LEFT = [(-7.7, -8.0), (95.0, 7.0), (-7.7, -70.0), (99.0, -76.7)]
BATTERY = {"left": (37.9, -42.1), "right": (9.9, -42.1)}
LEG_PIN = {"left": (94.1, 2.9), "right": (-9.1, 2.9)}
LEG_PIN_Y = {"back": -2.03, "front": -69.2}

COLORS = {               # 色(sRGB)、金属、粗さ
    "case": ("#d9d7d0", 0, .62), "plate": ("#e6e4dd", 0, .58), "holder": ("#c3c7c9", 0, .55),
    "keycap": ("#e4e1d8", 0, .5), "keycap2": ("#5d6b75", 0, .5), "pcb": ("#1c5a43", 0, .38), "pcb2": ("#254f86", 0, .38),
    "gold": ("#e2b54a", 1, .3), "brass": ("#d3a13c", 1, .32), "steel": ("#c6cacd", 1, .28), "dark": ("#24282b", 0, .5),
    "black": ("#111315", 0, .4), "white": ("#f7f6f2", 0, .45), "ball": ("#c4202b", 0, .12), "ceramic": ("#ffffff", 0, .15),
    "foil": ("#b9bdc0", .75, .36), "tape": ("#d58a16", 0, .35), "red": ("#d1322e", 0, .4), "mark": ("#fffdf5", 0, .5),
    "accent": ("#2563eb", 0, .5), "socket": ("#33383c", 0, .5), "stem": ("#8f7fd1", 0, .45), "lens": ("#dfeaf0", 0, .08),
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
                holes.append(turn(circle(x, y, r, 24), k))
        self.solid(self.d["outline"], PCB_BOT, PCB_TOP, "pcb", holes, dz)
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
                for i in range(6):
                    for s in (-1, 1):
                        if s < 0 or i > 2:
                            self.cyl(x + s * 8.65, y + 6.35 - 2.54 * i, .5, PCB_BOT - .05, PCB_BOT, "gold", dz)
                for xx in (-.99, 1.01):
                    self.solid(rect(x + xx - .65, y - 6.77, x + xx + .65, y - 4.27), PCB_TOP, PCB_TOP + .05, "gold", dz=dz)
                    self.cyl(x + xx, y - 5.52, .7, PCB_BOT - .05, PCB_BOT, "gold", dz)
            if p["kind"] == "encoder":
                for xx, yy in ((-2.5, -7.5), (0, -7.5), (2.5, -7.5), (-2.5, 7), (2.5, 7)):
                    for z in (PCB_BOT - .05, PCB_TOP):
                        self.cyl(x + xx, y + yy, 1, z, z + .05, "gold", dz)

    def diodes(self, dz=0, only=None):
        for d in self.d["diodes"]:
            if only and d["ref"] not in only:
                continue
            z1 = PCB_BOT - .1
            self.solid(turn(rect(-1.35, -.8, 1.35, .8), d), z1 - 1.15, z1, "black", dz=dz, bevel=.08)
            self.solid(turn(rect(-1.1, -.81, -.65, .81), d), z1 - 1.18, z1 - .02, "mark", dz=dz)
            for s in (-1, 1):
                self.solid(turn(rect(*sorted((s * 1.3, s * 1.9))[:1], -.35, sorted((s * 1.3, s * 1.9))[1], .35), d), z1 - .2, z1, "steel", dz=dz)

    def sockets(self, dz=0, only=None):
        shape = [(-2.2, 8.1), (2.0, 8.1), (3.1, 6.1), (7.2, 6.1), (7.2, 1.5), (2.7, 1.5), (1.2, 3.7), (-2.2, 3.7)]
        for k in self.d["keys"]:
            if only and k["ref"] not in only:
                continue
            holes = [turn(circle(x, y, 1.45), k) for x, y in ((0, 5.9), (5, 3.8))]
            self.solid(turn(shape, k), PCB_BOT - 1.8, PCB_BOT - .05, "socket", holes, dz=dz, bevel=.12)
            for x, y in ((0, 5.9), (5, 3.8)):
                self.cyl(*turn([(x, y)], k)[0], 1.46, PCB_BOT - 1.6, PCB_BOT - .3, "gold", dz)
            for a in (rect(-4.6, 4.9, -2.1, 7.1), rect(7.1, 2.7, 9.6, 4.9)):
                self.solid(turn(a, k), PCB_BOT - .75, PCB_BOT - .06, "steel", dz=dz, bevel=.08)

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
        p = self.part("battery_connector")
        x, y = p["x"], p["y"]
        self.solid(rect(x - 3.95, y - 4.6, x + 3.95, y + 2.2), PCB_BOT - 5.5, PCB_BOT - .1, "white", dz=dz, bevel=.2)
        self.solid(rect(x - 3.0, y - 4.65, x + 3.0, y - 4.5), PCB_BOT - 4.7, PCB_BOT - 1, "dark", dz=dz)
        for s in (-1, 1):
            self.solid(rect(x + s - .25, y + 2.1, x + s + .25, y + 4.4), PCB_BOT - .5, PCB_BOT - .05, "steel", dz=dz)
            self.solid(rect(x + s * 3.35 - .75, y - 4.4, x + s * 3.35 + .75, y - 1.3), PCB_BOT - .3, PCB_BOT - .04, "steel", dz=dz)
        p, s = self.part("power_switch"), 1 if self.side == "left" else -1
        x, y = p["x"], p["y"]
        self.solid(rect(*sorted((x - s * 1.1, x + s * 1.5))[:1], y - 3.35, max(x - s * 1.1, x + s * 1.5), y + 3.35), PCB_BOT - 1.55, PCB_BOT - .1, "steel", dz=dz, bevel=.1)
        e = self.edge_x(y)
        a, b = sorted((x + s * 1.4, e + s * .5))
        self.solid(rect(a, y - 1.25, b, y - .25), PCB_BOT - 1.285, PCB_BOT - .485, "black", dz=dz)
        for yy in (-2.25, .75, 2.25):
            a, b = sorted((x - s * 2.0, x - s * 1.0))
            self.solid(rect(a, y + yy - .3, b, y + yy + .3), PCB_BOT - .35, PCB_BOT - .04, "gold", dz=dz)
        if p := self.part("sensor_connector"):
            x, y = p["x"], p["y"]
            self.solid(rect(x - 4, y - 2.6, x + 4, y + 1.6), PCB_BOT - 2.95, PCB_BOT - .1, "white", dz=dz, bevel=.15)
            self.solid(rect(x - 3.1, y - 2.65, x + 3.1, y - 2.5), PCB_BOT - 2.4, PCB_BOT - .8, "dark", dz=dz)
            for i in range(6):
                self.solid(rect(x - 2.65 + i, y + 1.5, x - 2.35 + i, y + 2.7), PCB_BOT - .4, PCB_BOT - .04, "steel", dz=dz)

    def xiao(self, dz=0):
        p = self.part("xiao")
        x, y, z = p["x"], p["y"], PCB_TOP + .08 + dz
        r, w, h = 2, 8.9, 10.5
        body = [(x + sx * (w - r) + r * cos(a), y + sy * (h - r) + r * sin(a)) for sx, sy, a0 in ((1, 1, 0), (-1, 1, 90), (-1, -1, 180), (1, -1, 270))
                for a in (radians(a0 + t) for t in range(0, 91, 15))]
        self.solid(body, z, z + 1.2, "dark")
        for i in range(7):
            for s in (-1, 1):
                yy = y + 7.62 - 2.54 * i
                self.solid(rect(*sorted((x + s * 7.2, x + s * 8.95))[:1], yy - .6, max(x + s * 7.2, x + s * 8.95), yy + .6), z + .02, z + 1.25, "gold")
        self.solid(rect(x - 5.6, y - 5.4, x + 5.6, y + 3.4), z + 1.2, z + 3.15, "steel", bevel=.25)
        self.solid(rect(x - 4.5, y + 4.6, x + 4.5, y + 11.9), z + 1.2, z + 4.4, "steel", bevel=1.2)
        self.solid(rect(x - 3.6, y + 11.8, x + 3.6, y + 11.95), z + 2.1, z + 3.5, "black")
        for s in (-1, 1):
            self.solid(rect(x + s * 6.1 - .9, y + 5.6, x + s * 6.1 + .9, y + 7.4), z + 1.2, z + 1.9, "white")
        self.solid(rect(x - 4, y - 9.6, x + 4, y - 7.2), z + 1.2, z + 1.7, "white", bevel=.1)

    def encoder(self, dz=0):
        p = self.part("encoder")
        x, y, z = p["x"], p["y"], PCB_TOP + dz
        self.solid(rect(x - 9, y - 9, x + 9, y + 9), z + 2.6, z + 4.2, "pcb")
        self.solid(rect(x - 9, y - 9, x + 9, y + 9), z + 5.9, z + 7.5, "pcb")
        for xx, yy in ((-2.5, -7.5), (0, -7.5), (2.5, -7.5), (-2.5, 7), (2.5, 7)):
            self.solid(rect(x + xx - .32, y + yy - .32, x + xx + .32, y + yy + .32), z - 2.4, z + 6, "gold")
        for s in (-1, 1):
            self.solid(rect(*sorted((x + s * 7.2, x + s * 9))[:1], y - 8.8, max(x + s * 7.2, x + s * 9), y + 8.8), z + 7.5, z + 14.5, "white", bevel=.4)
        self.solid(rect(x - 7.2, y - 8.8, x + 7.2, y + 8.8), z + 7.5, z + 9, "white")
        r, zc = 7, z + 12
        n = 28
        gear = [((r - (.45 if i % 2 else 0)) * cos(pi * i / n), (r - (.45 if i % 2 else 0)) * sin(pi * i / n)) for i in range(2 * n)]
        ob = self.solid(gear, -6.6, 6.6, "keycap2", bevel=.25)
        ob.matrix_world = Matrix.Translation(Vector((x, y, zc)) * MM) @ Matrix.Rotation(pi / 2, 4, "Y")

    def keys(self, dz_switch=0, dz_cap=None, only=None, home=("SW23",)):
        """dz_cap が None ならキーキャップを描かない。"""
        for k in self.d["keys"]:
            if only and k["ref"] not in only:
                continue
            z = dz_switch
            self.solid(turn(rect(-6.9, -6.9, 6.9, 6.9), k), PCB_TOP, PLATE_TOP, "dark", dz=z)
            self.solid(turn(rect(-7.5, -7.5, 7.5, 7.5), k), PLATE_TOP, PLATE_TOP + .9, "dark", dz=z, bevel=.2)
            self.solid(turn(rect(-6.8, -6.8, 6.8, 6.8), k), PLATE_TOP + .9, PLATE_TOP + 2.9, "dark", dz=z, bevel=.5)
            for a in (rect(-2.05, -.6, 2.05, .6), rect(-.55, -2.05, .55, 2.05)):
                self.solid(turn(a, k), PLATE_TOP + 2.9, PLATE_TOP + 6, "stem", dz=z)
            if dz_switch:
                self.cyl(k["x"], k["y"], 2.4, PCB_TOP - 2.6, PCB_TOP, "dark", z)
                for x, y in ((0, 5.9), (5, 3.8)):
                    self.cyl(*turn([(x, y)], k)[0], .55, PCB_TOP - 3, PCB_TOP, "gold", z)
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
        self.solid(rect(j["x"] - 3, j["y"] - 10, j["x"] + 3, j["y"] - 3.5), 4.6, 8.4, "white", dz=dz, bevel=.2)

    def knob(self, dx=0):
        y = self.part("power_switch")["y"] - .75
        m = Matrix.Translation(Vector((self.edge_x(y), y, 7.35)) * MM)
        if self.side == "right":
            m = m @ Matrix.Rotation(pi, 4, "Z")
        self.stl("power_switch_knob", "accent" if dx else "holder", dx=dx, matrix=m)

    def plate_screws(self, dz=0):
        for h in self.d["holes"]:
            long = (self.side, h["ref"]) == ("right", "H1")
            self.solid(circle(h["x"], h["y"], 1.75), 12.0, 13.3, "steel", dz=dz, bevel=.25)
            self.solid(rect(h["x"] - .9, h["y"] - .18, h["x"] + .9, h["y"] + .18), 13.28, 13.34, "black", dz=dz)
            self.solid(rect(h["x"] - .18, h["y"] - .9, h["x"] + .18, h["y"] + .9), 13.28, 13.34, "black", dz=dz)
            self.cyl(h["x"], h["y"], 1, 4 if long else 7, 12.1, "steel", dz)

    # ---- トラックボール(右だけ) ------------------------------------------------------------------------------------
    def sensor(self, dz=0, wires=True, plug=True):
        x, y, _ = BALL
        holes = [circle(x + a, y + b, 1.6, 24) for a, b in SENSOR_SCREWS]
        self.solid(rect(x - 15.75, y - 11.75, x + 15.75, y + 11.75), 3.85, 5.45, "pcb2", holes, dz)
        self.solid(rect(x - 8, y - 5.5, x + 8, y + 5.5), .9, 3.85, "black", dz=dz)
        self.solid(rect(x - 9, y - 5.8, x + 5, y + 5.8), 5.45, 7.0, "lens", dz=dz, bevel=.4)
        self.cyl(x, y, 3.2, 7, 9.45, "lens", dz, .5)
        self.cyl(x, y, 1.3, 9.45, 9.5, "black", dz)
        cols = ["red", "black", "white", "tape", "accent", "keycap2"]
        jx, jy = self.part("sensor_connector")["x"], self.part("sensor_connector")["y"]
        for i in range(6):
            px, py = x - 6.35 + 2.54 * i, y - 10.25
            self.cyl(px, py, .85, 5.45, 5.52, "gold", dz)
            if wires:
                self.sphere(px, py, 5.6, .7, "steel", dz)
                self.wire([(px, py, 5.8 + dz), (px + 1, py + .4, 7.0 + dz), (x + 10, y - 5.4 + .5 * i, 6.6 + dz), (jx - 9, jy - 9 + .4 * i, 6.6 + dz), (jx - 2.5 + i, jy - 6.8, 7.8 + dz)], cols[i], .32)
        if wires and plug:
            self.solid(rect(jx - 3.6, jy - 7.4, jx + 3.6, jy - 2.8), 6.6, 9.0, "white", dz=dz, bevel=.15)

    def holder(self, dz_base=0, dz_spacer=0, dz_cup=0, dz_balls=None):
        """dz_balls は支持球 3 個の持ち上げ量(None なら受けに入った状態)。"""
        self.stl("right_ball_base", "holder", dz_base)
        self.stl("right_ball_spacer_0", "accent" if dz_spacer else "holder", dz_spacer)
        self.stl("right_ball_cup", "holder", dz_cup)
        for x, y, z in SUPPORT_BALLS:
            self.sphere(BALL[0] + x, BALL[1] + y, BALL[2] + z, 1, "ceramic", dz_cup if dz_balls is None else dz_balls)

    def sensor_screws(self, dz=0):
        for a, b in SENSOR_SCREWS:
            x, y = BALL[0] + a, BALL[1] + b
            self.cyl(x, y, 1, 2.2, 17.2, "steel", dz)
            bpy.ops.mesh.primitive_cone_add(vertices=48, radius1=2.1 * MM, radius2=1 * MM, depth=1.2 * MM, location=(x * MM, y * MM, 1.8 * MM))
            self._own(bpy.context.object, "steel", dz)
            for w, h in ((1.0, .2), (.2, 1.0)):
                self.solid(rect(x - w, y - h, x + w, y + h), 1.15, 1.22, "black", dz=dz)

    def trackball(self, dz=0):
        self.sphere(*BALL, 12.5, "ball", dz)
