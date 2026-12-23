# ケース

`stl/` は印刷用、`step/` は改造用です。STL の座標は組み立てた位置のままなので、スライサーでベッドに下ろしてください。

## 印刷する部品

| ファイル | 数 | 向き・サポート |
|---|---:|---|
| `left_bottom_case`、`right_bottom_case` | 各 1 | 底面が下、サポートなし |
| `left_top_plate_encoder19` **または** `left_top_plate_encoder14` | 1 | 下面が下、XIAO の周りだけツリーサポート。数字は CKW12 の高さ(19mm / 14.5mm)。**組み立てた CKW12 を測ってから**選ぶ |
| `right_top_plate` | 1 | 同上 |
| `right_ball_base` | 1 | 底面が下、サポートなし |
| `right_ball_cup` | 1 | 底面が下、サポートなし。ボールが抜けやすいときは `right_ball_cup_tight` |
| `right_ball_spacer_0` | 1 | 刻印が上、積層 0.08mm(1 層目 0.20mm) |
| `left_leg_back`、`left_leg_front`、`right_leg_back`、`right_leg_front` | 各 1 | 底面が下、サポートなし |
| `power_switch_knob` | 2 | 平らな面が下、0.2mm ノズル・積層 0.08mm を推奨。固さ違いは `_tight` / `_loose` |
| `keycap`、`keycap_home` | 40、2 | 任意(市販のキーキャップでも可)。上面が上、0.2mm ノズル・積層 0.06〜0.08mm、スカートの下だけツリーサポート |

ケースとプレートは PETG、0.4mm ノズル、積層 0.2mm が前提です。

## 先に試し刷りするもの

- `coupon_leg_hinge`:ピンの圧入の固さを確かめます。ピンは一度入れると抜けません。
- `coupon_leg_snap`:脚のクリックの固さを確かめます。

## ボールの高さの調整

`right_ball_spacers_all` に、厚さ 0.84〜2.44mm のスペーサーが 21 枚入っています(0.08mm 刻み、番号を刻印)。まず 0 番(2.04mm)で組みます。カーソルが動かない、途切れるときは番号を変えます。底の M2×16 を 4 本抜けば、基板を外さずに交換できます。
