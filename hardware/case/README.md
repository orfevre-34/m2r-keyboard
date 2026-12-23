# ケース

`stl/` は印刷用、`step/` は改造用です。STL の座標は組み立てた位置のままなので、スライサーで、底がベッドに接するように配置してください。

## 印刷する部品

| ファイル | 数 | 向き・サポート |
|---|---:|---|
| `left_bottom_case`、`right_bottom_case` | 各 1 | 底面が下、サポートなし。裏に MagSafe リングの溝あり。溝が不要な場合は、代わりに `left_bottom_case_no_magsafe`、`right_bottom_case_no_magsafe` |
| `left_top_plate_encoder14` | 1 | 下面が下、XIAO の周りだけツリーサポート。遊舎工房で売っている CKW12(基板 1 枚、組み立て後の高さ約 14mm)用。基板 2 枚で高さ約 19mm の CKW12 なら、代わりに `left_top_plate_encoder19` |
| `right_top_plate` | 1 | 同上 |
| `right_ball_base` | 1 | 底面が下、サポートなし |
| `right_ball_cup` | 1 | 底面が下、サポートなし。ボールが抜けやすいときは `right_ball_cup_tight` |
| `right_ball_spacer_plus0.2` 〜 `plus0.8` | 0〜1 | **最初は不要**。刻印が上、積層 0.2mm |
| `left_leg_back`、`left_leg_front`、`right_leg_back`、`right_leg_front` | 各 1 | 底面が下、サポートなし |
| `power_switch_knob` | 2 | 平らな面が下、0.2mm ノズル・積層 0.08mm を推奨。固さ違いは `_tight` / `_loose` |
| `keycap`、`keycap_home` | 40、2 | 任意(市販のキーキャップでも可)。上面が上、0.2mm ノズル・積層 0.06〜0.08mm、スカートの下だけツリーサポート |

ケースとプレートは PETG、0.4mm ノズル、積層 0.2mm が前提です。

## MagSafe リングの溝

`left_bottom_case` と `right_bottom_case` の裏に、MagSafe スタンドで立てるためのリングシールを貼る溝があります(外径 58.0mm、内径 45.0mm、深さ 0.6mm。左右対称)。外径 57.4mm のシールに合わせた寸法です。`_no_magsafe` は溝がないだけで、ほかの形は同じです。

## 先に試し刷りするもの

- `coupon_leg_hinge`:ピンの圧入の固さを確かめます。ピンは一度入れると抜けません。
- `coupon_leg_snap`:脚を開閉するときの固さを確かめます。

## ボールの高さの調整

**標準はスペーサーなし(±0)です。** 作者の環境では、これがいちばん安定しました。

カーソルが動かない、途切れるときだけ、台座とボール受けの間に 1 枚はさみます。

| 刻印 | ボールの高さ |
|---|---|
| なし | ±0(標準) |
| `+.2` | +0.2mm |
| `+.4` | +0.4mm |
| `+.6` | +0.6mm |
| `+.8` | +0.8mm |

- センサーの許容誤差は ±0.2mm です。`+.2` から順に試してください。
- 底の M2×12 皿ネジを 4 本抜けば、メイン基板を外さずに交換できます。ネジはどの厚さでも同じものを使います。
- 作り直すには、`uv run tools/hardware/make_spacers.py <外形の元になる STL>` を実行します。
