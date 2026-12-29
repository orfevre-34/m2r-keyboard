"""m2r_rf.overlay の BT レイヤーが、2.4GHz 用のキー以外は m2r.keymap と同じことを確かめる。

使い方: uv run --no-project python check_overlay.py
"""

import re
import sys
from pathlib import Path

MODULE = Path(__file__).resolve().parent.parent
KEYMAP = MODULE.parent / "config/boards/shields/m2r/m2r.keymap"
OVERLAY = MODULE / "m2r_rf.overlay"
EXPECTED = {
    18: "&m2r_rf RF_TOG",
    20: "&m2r_rf RF_PAIR",
    21: "&bt BT_CLR",  # 33 から移す
    **{28 + n: f"&m2r_rf RF_SEL_{n}" for n in range(1, 6)},
}


def bt_bindings(path: Path) -> list[str]:
    text = re.sub(r"/\*.*?\*/|//[^\n]*", "", path.read_text(encoding="utf-8"), flags=re.S)
    layer = re.search(r"bt_layer\s*\{.*?(?<!sensor-)bindings\s*=\s*<(.*?)>;", text, re.S)
    assert layer, f"{path.name} に bt_layer がない"
    return [" ".join(b.split()) for b in re.findall(r"&[^&]+", layer.group(1))]


base, overlay = bt_bindings(KEYMAP), bt_bindings(OVERLAY)
errors = []
if len(base) != 43 or len(overlay) != 43:
    errors.append(f"キー数が 43 ではない(keymap {len(base)}、overlay {len(overlay)})")
for pos, (a, b) in enumerate(zip(base, overlay)):
    if pos in EXPECTED:
        if b != EXPECTED[pos]:
            errors.append(f"位置 {pos}: {b} は {EXPECTED[pos]} であるべき")
        if a != ("&bt BT_CLR" if pos == 33 else "&trans"):
            errors.append(f"位置 {pos}: keymap 側で {a} に使われている")
    elif a != b:
        errors.append(f"位置 {pos}: keymap は {a}、overlay は {b}")
print("\n".join(errors) or "OK: 違いは 2.4GHz 用のキーだけ")
sys.exit(bool(errors))
