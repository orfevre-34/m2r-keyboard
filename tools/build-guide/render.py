# /// script
# requires-python = "==3.13.*"
# dependencies = ["bpy==5.3.1", "pillow"]
# ///
"""ビルドガイドの CG を作る。

    uv run tools/build-guide/render.py                 # 全部
    uv run tools/build-guide/render.py --draft 03 09   # 番号を選んで低画質で試す

出力は docs/build-guide/images/。ケースの形を変えたら、作り直すだけで全工程の図が更新される。
"""
import argparse
import sys
import time
from math import cos, radians, sin
from pathlib import Path

import bpy
from bpy_extras.object_utils import world_to_camera_view
from mathutils import Vector
from PIL import Image, ImageDraw, ImageFont

sys.path.insert(0, str(Path(__file__).parent))
from parts import BALL, MM, PCB_TOP, ROOT, Group  # noqa: E402

OUT = ROOT / "docs/build-guide/images"
BG, INK, ACCENT = "#f1f0eb", "#17282f", "#2563eb"
FONTS = ["C:/Windows/Fonts/BIZ-UDGothicB.ttc", "C:/Windows/Fonts/YuGothB.ttc", "/System/Library/Fonts/ヒラギノ角ゴシック W6.ttc",
         "/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc"]
SCENES = {}


def scene(num, name):
    return lambda f: SCENES.setdefault(num, (name, f))


# ---- 場面。戻り値は dict(view=(方位, 仰角), labels=[(文字, 点)], fit=点の一覧 または None) --------------------------------
@scene("01", "finished")
def finished():
    for g in (left := Group("left"), right := Group("right")):
        s = g.side
        g.stl(f"{s}_bottom_case", "case")
        g.stl("left_top_plate_encoder14" if s == "left" else "right_top_plate", "plate")
        g.xiao(); g.knob(); g.plate_screws(); g.keys(0, 0)
    left.encoder(); right.holder(); right.trackball()
    left.place(-70); right.place(70)
    return dict(view=(-90, 48))


@scene("02", "exploded")
def exploded():
    g = Group("right")
    g.sensor_screws(-34); g.stl("right_bottom_case", "case"); g.legs(dz=-18); g.battery(22); g.sensor(24)
    g.holder(38, None, 50); g.pcb(62); g.sockets(62); g.diodes(62); g.back_parts(62); g.xiao(62)
    g.stl("right_top_plate", "plate", 84); g.plate_screws(98); g.keys(112, 128); g.trackball(84)
    g.place()
    p = g.point
    return dict(view=(-68, 20), size=(1500, 1500), labels=[
        ("キーキャップ", p(85, -12, 147)), ("キースイッチ", p(85, -30, 127)), ("M2×6 なべネジ", p(79.5, -2.5, 111)),
        ("トッププレート", p(94, -40, 97)), ("メイン基板", p(94, -40, 73)), ("ボール 25mm", p(51, -75, 108)),
        ("ボール受けと台座", p(36, -66, 62)), ("センサー基板", p(36, -72, 29)), ("電池", p(12, -40, 27)),
        ("ボトムケース", p(-10, -30, 9)), ("テント脚", p(-8, -60, -15)), ("M2×12 皿ネジ", p(38, -71, -28))])


@scene("03", "diodes")
def diodes():
    a, b = Group("left"), Group("right")
    for g in (a, b):
        g.pcb(); g.xiao(); g.battery_joints(); g.diodes()
    a.place(66, flip=True); b.place(-66, flip=True)
    k = {d["ref"]: d for d in a.d["diodes"]}
    return dict(view=(-90, 72), size=(1600, 800), zoom=.68, labels=[
        ("左の基板(裏)", a.point(93, -14, 9)), ("右の基板(裏)", b.point(-10, -10, 9)),
        ("D25 だけ縦向き", a.point(k["D25"]["x"], k["D25"]["y"], 8))])


@scene("04", "diode-direction")
def diode_direction():
    g = Group("left")
    g.pcb(); g.diodes(only={"D20", "D21", "D10", "D11", "D31"}); g.diodes(-9, only={"D30"})
    g.place(flip=True)
    d = next(d for d in g.d["diodes"] if d["ref"] == "D20")
    e = next(d for d in g.d["diodes"] if d["ref"] == "D30")
    c = g.point(d["x"] + 3, d["y"] - 6, 9)
    return dict(view=(-90, 58), focus=(c, 30), labels=[
        ("白い線(カソード)は左", g.point(d["x"] + .9, d["y"], 8.2)), ("置いてはんだ付け", g.point(e["x"], e["y"], -.8))])


@scene("05", "sockets")
def sockets():
    a, b = Group("left"), Group("right")
    for g in (a, b):
        g.pcb(); g.xiao(); g.battery_joints(); g.diodes(); g.sockets(); g.back_parts()
    a.place(66, flip=True); b.place(-66, flip=True)
    def at(g, kind, dx=0, dy=0):
        p = g.part(kind)
        return g.point(p["x"] + dx, p["y"] + dy, 5.5)
    return dict(view=(-90, 66), size=(1600, 800), zoom=.68, labels=[
        ("電池コネクタ J1", at(b, "battery_connector")), ("センサーコネクタ J2", at(b, "sensor_connector")), ("電源スイッチ SW1", at(b, "power_switch")),
        ("ソケット 42 個", a.point(5, -8.2, 7.7)), ("電池コネクタ J1", at(a, "battery_connector")), ("電源スイッチ SW1", at(a, "power_switch"))])


@scene("05b", "back-closeup")
def back_closeup():
    g = Group("right")
    g.pcb(); g.xiao(); g.battery_joints(); g.diodes(); g.sockets(); g.back_parts()
    j, k = g.part("battery_connector"), next(k for k in g.d["keys"] if k["ref"] == "SW11")
    d = next(d for d in g.d["diodes"] if d["ref"] == "D11")
    g.place(flip=True, about=9)
    return dict(view=(-90, 56), focus=(g.point(12, -3.5, 8), 58), labels=[
        ("J1 の差し込み口は手前", g.point(j["x"] - 1.5, j["y"] - 4.4, 6)), ("ソケット", g.point(k["x"] + 2.5, k["y"] + 7.4, 7.7)),
        ("ダイオードの白い線は左", g.point(d["x"] + .95, d["y"], 8.2)), ("両端の足をはんだ付け", g.point(k["x"] - 3.6, k["y"] + 5.9, 8))])


@scene("06e", "xiao-small-pads")
def small_pads():
    g = Group("right")
    g.pcb(); g.xiao()
    p = g.part("xiao")
    x, y = p["x"], p["y"]
    g.solder([(s, i) for s in (-1, 1) for i in range(7)] + [(-1, i) for i in (.5, 1.5, 2.5)])
    g.place(about=x)
    at = lambda i: g.point(x - 8.95, y + 7.62 - 2.54 * i, PCB_TOP + 1.2)
    return dict(view=(-104, 52), size=(1600, 1000), focus=(g.point(x - 3, y + .5, 12), 40),
                labels=[("D11: 右だけ", at(.5)), ("D12: 左右とも", at(1.5)), ("D13: 右だけ", at(2.5))])


@scene("07", "encoder")
def encoder():
    g = Group("left")
    g.pcb(); g.xiao(); g.encoder(16)
    p = g.part("encoder")
    g.arrow((p["x"] - 14, p["y"], 34), (p["x"] - 14, p["y"], 16), .6)
    g.place()
    return dict(view=(-118, 26), focus=(g.point(p["x"], p["y"], 27), 62), labels=[
        ("組み立てた CKW12", g.point(p["x"] - 2, p["y"] - 5, 38.6)), ("ピン 3 本は手前", g.point(p["x"] - 2.5, p["y"] - 7.8, 25)),
        ("ピン 2 本は XIAO 側", g.point(p["x"] - 2.5, p["y"] + 7, 11.2))])


@scene("08", "sensor-front")
def sensor_front():
    g = Group("right")
    g.sensor(wires=False)
    x, y, _ = BALL
    g.place(flip=True, about=x)
    at = lambda u, v, z: g.point(x + v, y + u, z)
    return dict(view=(0, 58), focus=(at(0, 0, 3), 50), labels=[
        ("PMW3610(黒い部品)", at(-2, -7, .9)), ("JP1 の 1 と 2 をつなぐ", at(8.5, 4.9, 3.5)), ("J1(ケーブル用の穴)", at(-10.25, 1.27, 3.8))])


@scene("08b", "sensor-cable")
def sensor_cable():
    g = Group("right")
    g.sensor(loose=True)
    x, y, _ = BALL
    g.place()
    at = lambda u, v, z: g.point(x + v, y + u, z)
    return dict(view=(180, 62), focus=(at(-10, 0, 5), 62), labels=[
        ("レンズの面が上", at(-1, 5.5, 9.4)), ("1 番は VIN(四角いパッド)", at(-10.25, 6.35, 6.2)), ("6 番は Mot", at(-10.25, -6.35, 6.2)),
        ("プラグは J2 へ", at(-30, 0, 6.6))])


@scene("08c", "sensor-connector")
def sensor_connector():
    g = Group("right")
    g.pcb(); g.back_parts(); g.sensor_plug()
    j = g.part("sensor_connector")
    g.place(flip=True, about=j["x"])
    return dict(view=(-90, 80), focus=(g.point(j["x"], j["y"] - .5, 8), 34), labels=[
        ("1 番 VIN は左端", g.point(j["x"] + 2.5, j["y"] + 2.3, 9.1)), ("6 番 Mot は右端", g.point(j["x"] - 2.5, j["y"] + 2.3, 9.1)),
        ("差し込み口は手前", g.point(j["x"] - 3, j["y"] - 2.4, 6.7)), ("足は USB 側", g.point(j["x"] + .5, j["y"] + 2.6, 9.1))])


@scene("09", "case-prep")
def case_prep():
    a, b = Group("left"), Group("right")
    for g in (a, b):
        g.stl(f"{g.side}_bottom_case", "case"); g.inserts(12); g.magnets(16)
        for h in g.d["holes"]:
            g.arrow((h["x"], h["y"], 40), (h["x"], h["y"], 24), .7)
    a.place(-68); b.place(68)
    h = b.d["holes"][0]
    return dict(view=(-90, 52), size=(1600, 800), zoom=.68, labels=[
        ("インサート 左 5 個", a.point(7.5, -2.5, 20)), ("磁石 左 4 個", a.point(-7.7, -70, 18)),
        ("インサート 右 4 個", b.point(73.5, -51.5, 20)), ("H1 は深い位置まで", b.point(h["x"], h["y"], 18)), ("磁石 右 4 個", b.point(92.7, -70, 18))])


@scene("10", "legs")
def legs():
    a, b = Group("left"), Group("right")
    a.stl("left_bottom_case", "case"); a.legs(dz=-16)
    b.stl("right_bottom_case", "case"); b.legs(105)
    a.place(66, flip=True); b.place(-66, flip=True)
    return dict(view=(-90, 42), size=(1600, 800), zoom=.68, labels=[
        ("脚をくぼみへ入れる", a.point(94, -20, -14)), ("ピン 3×10mm", a.point(94, -69, 1)),
        ("開いた状態", b.point(-8.7, -62, -20)), ("裏返したケース", b.point(80, -8, 0))])


@scene("11", "ball-holder")
def ball_holder():
    g = Group("right")
    g.stl("right_bottom_case", "case"); g.sensor_screws(-26); g.sensor(18); g.holder(34, 46, 58, 82)
    g.place()
    x, y, _ = BALL
    return dict(view=(-66, 20), size=(1500, 1500), focus=(g.point(x - 6, y + 4, 45), 146), labels=[
        ("支持球 2mm × 3", g.point(x + 13, y, 110)), ("ボール受け + インサート 4 個", g.point(x + 14, y - 6, 88)),
        ("高さ調整スペーサー(必要なときだけ)", g.point(x + 15, y - 9, 56)), ("台座", g.point(x + 16, y - 10, 43)), ("センサー基板", g.point(x - 15, y - 11, 22.5)),
        ("ボトムケース", g.point(-10, -78, 6)), ("M2×12 皿ネジ × 4", g.point(x - 12.75, y - 8.75, -18))])


@scene("12", "battery")
def battery():
    g = Group("left")
    g.stl("left_bottom_case", "case"); g.inserts(); g.magnets(); g.battery(); g.knob(-9)
    g.pcb(42); g.sockets(42); g.diodes(42); g.back_parts(42); g.xiao(42); g.encoder(42)
    for x, y in ((-4, -76), (100, -82)):
        g.arrow((x, y, 48), (x, y, 20), .8)
    g.place()
    s = g.part("power_switch")
    return dict(view=(-58, 27), labels=[
        ("電池(極性を確認)", g.point(45, -38, 7)), ("電源ノブを内側から", g.point(88, s["y"] - .7, 8.5)),
        ("先に電池を J1 へ挿す", g.point(84, -9, 8.4)), ("メイン基板", g.point(0, -74, 52))])


@scene("13", "plate")
def plate():
    g = Group("right")
    g.stl("right_bottom_case", "case"); g.pcb(); g.xiao(); g.holder(); g.stl("right_top_plate", "plate", 24); g.plate_screws(44)
    for h in g.d["holes"]:
        g.arrow((h["x"], h["y"], 76), (h["x"], h["y"], 62), .7)
    g.place()
    return dict(view=(-76, 36), labels=[
        ("M2×6 なべネジ", g.point(73.5, -51.5, 57)), ("トッププレート", g.point(-15, -70, 37)),
        ("メイン基板", g.point(-17, -70, 11))])


@scene("14", "switches")
def switches():
    g = Group("left")
    up = {"SW12", "SW13", "SW14"}
    rest = {k["ref"] for k in g.d["keys"]} - up
    g.stl("left_bottom_case", "case"); g.pcb(); g.xiao(); g.encoder(); g.stl("left_top_plate_encoder14", "plate"); g.plate_screws()
    g.keys(0, 0, only=rest); g.keys(16, 32, only=up)
    g.place()
    return dict(view=(-104, 38), labels=[
        ("キーキャップ", g.point(27, 6, 52)), ("スイッチ(ピンは奥側)", g.point(27, 6, 31)), ("F と J は突起付き", g.point(51, -19.5, 22))])


@scene("14b", "switch-closeup")
def switch_closeup():
    """ピンが見えるように、USB 側から見る。"""
    g = Group("left")
    g.pcb(); g.sockets(only={"SW12", "SW22", "SW32", "SW13", "SW23", "SW33"}); g.stl("left_top_plate_encoder14", "plate")
    k = next(k for k in g.d["keys"] if k["ref"] == "SW13")
    g.keys(0, None, only={"SW22", "SW23", "SW24", "SW33"}); g.keys(15, None, only={"SW13"})
    x, y = k["x"], k["y"]
    g.place(about=x)
    return dict(view=(112, 12), focus=(g.point(x, y, 23), 46), labels=[
        ("ピン 2 本は USB 側", g.point(x + 5, y + 3.95, 23.6)), ("太い軸は中央の穴へ", g.point(x - 1.5, y + 1.9, 23.6)), ("軸は十字と丸い筒", g.point(x, y + 3.2, 32.5))])


@scene("15", "trackball")
def trackball():
    g = Group("right")
    g.stl("right_bottom_case", "case"); g.pcb(); g.xiao(); g.holder(); g.stl("right_top_plate", "plate"); g.plate_screws(); g.keys(0, 0); g.knob()
    g.trackball(30)
    x, y, z = BALL
    g.arrow((x - 19, y, z + 34), (x - 19, y, z + 12), .8)
    g.place()
    return dict(view=(-72, 36), labels=[
        ("ボール 25mm", g.point(x, y - 9, z + 38)), ("支持球 3 個が見えるか確認", g.point(x - 4, y + 9.2, z - 8.6))])


# ---- 描画 -----------------------------------------------------------------------------------------------------------
def setup(size, samples):
    s = bpy.context.scene
    s.render.engine = "CYCLES"
    prefs = bpy.context.preferences.addons["cycles"].preferences
    for kind in ("OPTIX", "METAL", "CUDA", "HIP"):
        try:
            prefs.compute_device_type = kind
        except TypeError:
            continue
        prefs.get_devices()
        if any(d.type == kind for d in prefs.devices):
            for d in prefs.devices:
                d.use = d.type == kind
            s.cycles.device = "GPU"
            break
    s.cycles.samples, s.cycles.use_denoising = samples, True
    s.render.resolution_x, s.render.resolution_y = size
    s.render.film_transparent = True
    s.view_settings.view_transform = "Standard"
    s.render.image_settings.file_format, s.render.image_settings.color_mode = "PNG", "RGBA"
    s.world = bpy.data.worlds.new("w")
    s.world.use_nodes = True
    bg = next(n for n in s.world.node_tree.nodes if n.type == "BACKGROUND")
    bg.inputs[0].default_value, bg.inputs[1].default_value = (.93, .96, 1, 1), .55


def corners():
    bpy.context.view_layer.update()
    return [o.matrix_world @ Vector(c) for o in bpy.data.objects if o.type in ("MESH", "CURVE") for c in o.bound_box]


def shoot(info, size):
    pts = corners()
    lo, hi = (Vector(f(p[i] for p in pts) for i in range(3)) for f in (min, max))
    az, el = map(radians, info["view"])
    direction = Vector((cos(el) * cos(az), cos(el) * sin(az), sin(el)))
    cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam"))
    bpy.context.collection.objects.link(cam)
    bpy.context.scene.camera = cam
    cam.data.lens, cam.data.clip_end = 90, 1000
    cam.rotation_euler = direction.to_track_quat("Z", "Y").to_euler()
    if "focus" in info:
        target, width = info["focus"]
        cam.location = target + direction * (width * MM * cam.data.lens / cam.data.sensor_width)
    else:
        bpy.context.view_layer.update()
        cam.location, _ = cam.camera_fit_coords(bpy.context.evaluated_depsgraph_get(), [c for p in pts for c in p])
        cam.data.lens *= info.get("zoom", .8 if info.get("labels") else .95)
    span = max(hi - lo)
    mid = (lo + hi) / 2
    for pos, power, w in (((-.7, .5, 1.3), 1.5, .9), ((.9, -.5, 1.0), .55, 1.2)):
        light = bpy.data.objects.new("key", bpy.data.lights.new("key", "AREA"))
        light.data.size, light.data.energy = span * w, power * 38 * span ** 2 / 4
        light.location = mid + Vector(pos) * span
        light.rotation_euler = (light.location - mid).to_track_quat("Z", "Y").to_euler()
        bpy.context.collection.objects.link(light)
    bpy.ops.mesh.primitive_plane_add(size=span * 12, location=(mid.x, mid.y, lo.z - .02))
    bpy.context.object.is_shadow_catcher = True
    bpy.context.view_layer.update()
    return [(t, world_to_camera_view(bpy.context.scene, cam, p)) for t, p in info.get("labels", [])]


def annotate(img, labels, scale=1.0):
    """文字を左右の余白に並べ、指す点まで線を引く。"""
    w, h = img.size
    draw = ImageDraw.Draw(img)
    u = w / 1600 * scale
    path = next((f for f in FONTS if Path(f).exists()), None)
    font = ImageFont.truetype(path, round(29 * u)) if path else ImageFont.load_default(29 * u)
    pad, gap = 13 * u, 62 * u
    for side in (0, 1):
        col = sorted(((1 - v.y) * h, v.x * w, t) for t, v in labels if (v.x >= .5) == bool(side))
        ys = [min(max(y - 26 * u, 30 * u), h - 80 * u) for y, _, _ in col]
        for i in range(1, len(ys)):
            ys[i] = max(ys[i], ys[i - 1] + gap)
        if ys and (over := ys[-1] - (h - 80 * u)) > 0:
            for i in reversed(range(len(ys))):
                ys[i] = min(ys[i], h - 80 * u - gap * (len(ys) - 1 - i))
        for (y, x, t), ty in zip(col, ys):
            tw = draw.textlength(t, font)
            x0 = w - 30 * u - tw - 2 * pad if side else 30 * u
            x1, yc = x0 + tw + 2 * pad, ty + 24 * u
            draw.line([(x0 if side else x1, yc), (x, y)], fill=ACCENT, width=round(3 * u))
            draw.ellipse([x - 7 * u, y - 7 * u, x + 7 * u, y + 7 * u], fill=ACCENT, outline="white", width=round(2 * u))
            draw.rounded_rectangle([x0, ty, x1, ty + 48 * u], 8 * u, fill="white", outline="#cfd3d2", width=max(1, round(1.5 * u)))
            draw.text((x0 + pad, yc), t, fill=INK, font=font, anchor="lm")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("only", nargs="*", help="場面の番号(例: 03 09)。省略すると全部")
    ap.add_argument("--draft", action="store_true", help="半分の大きさ・低サンプルで描く")
    ap.add_argument("--out", type=Path, default=OUT)
    args = ap.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    for num, (name, build) in SCENES.items():
        if args.only and num not in args.only:
            continue
        t = time.time()
        bpy.ops.wm.read_factory_settings(use_empty=True)
        info = build()
        size = info.get("size", (1600, 1000))
        size = tuple(v // 2 for v in size) if args.draft else size
        setup(size, 24 if args.draft else 160)
        labels = shoot(info, size)
        tmp = args.out / f"_{num}.png"
        bpy.context.scene.render.filepath = str(tmp.resolve())
        bpy.ops.render.render(write_still=True)
        img = Image.open(tmp).convert("RGBA")
        img = Image.alpha_composite(Image.new("RGBA", img.size, BG), img).convert("RGB")
        tmp.unlink()
        annotate(img, labels)
        img.save(args.out / f"{num}-{name}.jpg", quality=88, optimize=True)
        print(f"{num}-{name}: {time.time() - t:.1f}s", flush=True)


if __name__ == "__main__":
    main()
