"""公開してはいけない回路データが Git に入っていないかと、部品表の表示が CSV と一致するかを調べる。

    uv run --no-project python tools/hardware/check_public.py          # 検査
    uv run --no-project python tools/hardware/check_public.py --write  # hardware/bom/README.md を作り直す
"""
import csv
import re
import subprocess
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BOM, PAGE = ROOT / "hardware/bom/bom.csv", ROOT / "hardware/bom/README.md"
# KiCad、ガーバー、ドリル、ネットリスト、配線データ
NAME = re.compile(r"\.(kicad_\w+|kicad_sch-bak|g[tb][losp]|g[tb][ps]|gm\d+|gko|gbr|gbrjob|g\d+|drl|xln|net|dsn|ses|brd|sch|pcb(doc)?)$", re.I)
TEXT = re.compile(rb"\(kicad_(pcb|sch|symbol_lib)|\(footprint |%FSLA|TF\.FileFunction|^M48\s", re.M)


def leaks():
    names = subprocess.run(["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard"], cwd=ROOT, check=True,
                           capture_output=True).stdout.decode().split("\0")
    bad = []
    for name in filter(None, names):
        path = ROOT / name
        if not path.is_file() or path == Path(__file__).resolve():
            continue
        if NAME.search(name):
            bad.append(name)
        elif zipfile.is_zipfile(path):
            bad += [f"{name}!{n}" for n in zipfile.ZipFile(path).namelist() if NAME.search(n)]
        elif TEXT.search(path.read_bytes()[:1_000_000]):
            bad.append(name)
    return bad


def page():
    with BOM.open(encoding="utf-8", newline="") as f:
        rows = list(csv.DictReader(f))
    out = ["# 部品表(1 台分)", "", "<!-- bom.csv から自動生成。編集は bom.csv で行う -->", "",
           "作り方は[ビルドガイド](../../docs/build-guide/README.md)にあります。メイン基板と 3D プリント部品は含みません。",
           "", "> **「最低数」は 1 台にちょうど必要な数です。予備を買うことを強くおすすめします。** センサーケーブルは特にちぎれやすく、小さな表面実装部品もなくしたり熱で傷めたりします。「目安」は予備込みの数か、1 袋の入り数です。", "",
           "価格は税込です。価格と在庫は確認日のものなので、注文の前に商品ページで仕様を確かめてください。", ""]
    for group in dict.fromkeys(r["group"] for r in rows):
        out += [f"## {group}", "", "| 部品 | 最低数 | 目安 | 購入先 | 価格(税込) | メモ |", "|---|---:|---:|---|---|---|"]
        for r in (r for r in rows if r["group"] == group):
            shop = (f"[{r['shop']}]({r['url']})" if r["url"] else r["shop"]) + (f"<br>代替:[{r['alt_shop']}]({r['alt_url']})" if r["alt_url"] else "")
            out.append(f"| {r['name']}<br>`{r['part_number']}` | {r['qty']} | {r['buy']} | {shop} | {r['price']} | {r['note']} |")
        out.append("")
    out += [f"リンクの確認日:{max(r['checked'] for r in rows)}", ""]
    return "\n".join(out)


if "--write" in sys.argv:
    PAGE.write_text(page(), encoding="utf-8", newline="\n")
bad = leaks()
for name in bad:
    print("非公開の回路データの可能性:", name)
stale = PAGE.read_text(encoding="utf-8") != page()
if stale:
    print("hardware/bom/README.md が bom.csv と違います。--write で作り直してください。")
print("NG" if bad or stale else "OK")
sys.exit(bool(bad or stale))
