#!/usr/bin/env bash
# 非公開リポジトリの mech/out から、公開する版のケースだけを hardware/case へ写す。
#   bash tools/hardware/sync_case.sh <非公開リポジトリのパス>
set -euo pipefail
src="$1/mech/out"
dst="$(cd "$(dirname "$0")/../.." && pwd)/hardware/case"
while read -r from to; do
  for ext in stl step; do cp "$src/$from.$ext" "$dst/$ext/$to.$ext"; done
done <<'LIST'
m2r_left_bottom_case left_bottom_case
m2r_left_bottom_case_no_magsafe left_bottom_case_no_magsafe
m2r_left_top_plate_conductor_std left_top_plate_encoder19
m2r_left_top_plate_conductor_lp left_top_plate_encoder14
m2r_right_bottom_case right_bottom_case
m2r_right_bottom_case_no_magsafe right_bottom_case_no_magsafe
m2r_right_top_plate_conductor right_top_plate
m2r_right_ball_adj_base right_ball_base
m2r_right_ball_adj_cup_v12 right_ball_cup
m2r_right_ball_adj_cup_v12_tight right_ball_cup_tight
m2r_left_leg_back left_leg_back
m2r_left_leg_front left_leg_front
m2r_right_leg_back right_leg_back
m2r_right_leg_front right_leg_front
m2r_sw1_cover power_switch_knob
m2r_keycap_cyl keycap
m2r_keycap_cyl_jf keycap_home
LIST
uv run "$(dirname "$0")/make_spacers.py" "$src/m2r_right_ball_adj_spacer_+00_2.04mm.stl"
cp "$src/m2r_sw1_cover_tight.stl" "$dst/stl/power_switch_knob_tight.stl"
cp "$src/m2r_sw1_cover_loose.stl" "$dst/stl/power_switch_knob_loose.stl"
for c in leg_hinge leg_snap; do cp "$src/m2r_coupon_$c.stl" "$dst/stl/coupon_$c.stl"; done
