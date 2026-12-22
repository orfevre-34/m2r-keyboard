#!/usr/bin/env bash
# ホストで動くプロトコルのテスト。引数は出力先(省略時は一時フォルダ)。
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
out=${1:-$(mktemp -d)}
${CC:-gcc} -std=gnu11 -O2 -g -Wall -Wextra -Werror -fsanitize=address,undefined \
    -fno-sanitize-recover=undefined -I "$here/../core" \
    "$here"/*.c "$here"/../core/*.c -o "$out/test_rf"
"$out/test_rf"
