# /// script
# requires-python = ">=3.10"
# dependencies = ["hidapi==0.14.0.post4"]
# ///
"""M2R の USB ドングルが、挿した PC の OS をどう推定したかを読む。

    uv run --script tools/host-os.py [--watch] [--right]

ドングルは、PC が USB の文字列記述子を読むときの要求の長さ(wLength)の並びから OS を推定する。
規則が合わない PC では「要求の並び」を控えて、m2r-rf/tests/test_rf.c の SEQS に加える。

  列挙の番号: USB リセットのたびに変わる。変わると、右手は前の PC の Console の通知を使わなくなる
  要求の並び: 先頭の 18 件(16 進)。判定が決まった後に届いた要求も含む
  判定に使った数: 最後に判定したときの要求の数。0 なら、まだ判定していない

macOS では、実行するターミナルに「入力監視」の許可が要る(ないと open failed になる)。

--right を付けると、右手がいま使っている OS と、その根拠も読む。M2R Console と同じ中継を使うので、
Console で設定を変えている間は実行しない(どちらかの要求が失敗することがある)。
"""
import argparse
import os
import struct
import time

import hid

VID, PID, USAGE_PAGE = 0x1D50, 0x615E, 0xFF52
REPORT_LIVE, REPORT_HOST = 6, 7
SIZE = 45  # レポート ID を含む長さ
FORMAT = "<6B H 18H"
OS = {0: "不明", 1: "Windows", 2: "macOS"}


def read_host(dev):
    try:
        data = bytes(dev.get_feature_report(REPORT_HOST, SIZE))
    except OSError as e:
        raise SystemExit(f"レポート 7 を読めません(対応していない古いドングルの可能性があります): {e}")
    if len(data) < 1 + struct.calcsize(FORMAT) or data[0] != REPORT_HOST or data[1] != 1:
        raise SystemExit("レポート 7 に対応していないドングルです")
    _, guess, configured, count, judged, _, epoch, *lengths = struct.unpack_from(FORMAT, data, 1)
    return guess, configured, count, judged, epoch, lengths[:count]


def read_right(dev):
    """右手のホスト OS の状態(GATT 7d2e0005 と同じ形式)を、ドングルの中継で読む"""
    request = int.from_bytes(os.urandom(2), "little") or 1
    dev.send_feature_report(bytes([REPORT_LIVE, 5, *struct.pack("<HH", request, 0), 3 | 0x80]).ljust(SIZE, b"\0"))
    result, until = b"", time.monotonic() + 2
    while time.monotonic() < until:
        data = bytes(dev.get_feature_report(REPORT_LIVE, SIZE))
        ident, flags, size = struct.unpack_from("<HBB", data, 1)
        if ident != request or flags > 1:
            raise OSError("要求が拒否されました")
        result += data[5:5 + size]
        if flags == 1:
            return result
        time.sleep(0.003)
    raise OSError("応答がありません")


def show_right(dev):
    try:
        state = read_right(dev)
    except (OSError, ValueError) as e:
        print(f"  右手: 読めませんでした({e})")
        return
    extra = state[5 + state[4]:] if len(state) >= 5 else b""
    if len(extra) < 5:
        print("  右手: ドングル用の OS 設定に対応していないファームウェアです")
        return
    _, manual, notified, guess, last = extra[:5]
    print(f"  右手: 使っている OS {'macOS' if state[1] else 'Windows'}"
          f" | 手動設定 {OS.get(manual, manual) if manual else '自動'}、Console の通知 {OS.get(notified, notified) if notified else 'なし'}、"
          f"ドングルの推定 {OS.get(guess, guess)}、最後の判定 {OS.get(last, last) if last else 'なし'}")


def find_dongle():
    """キーボードの右手がつながっているドングルを優先して開く。"""
    best = None
    for info in hid.enumerate(VID, PID):
        if info["usage_page"] != USAGE_PAGE:
            continue
        dev = hid.device()
        dev.open_path(info["path"])
        try:
            linked = dev.get_feature_report(5, 9)[2] & 2
        except (OSError, IndexError):
            linked = 0
        if best is None or linked:
            if best:
                best.close()
            best = dev
        else:
            dev.close()
    return best


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--watch", action="store_true", help="変化を監視して表示し続ける(挿し直しやスリープ復帰の確認用)")
    parser.add_argument("--right", action="store_true", help="右手が使っている OS も読む")
    args = parser.parse_args()

    dev = before = None
    while True:
        try:
            if dev is None:
                dev = find_dongle()
                if not dev:
                    raise OSError("ドングルが見つかりません")
            state = read_host(dev)
        except (OSError, SystemExit) as e:
            if not args.watch:
                raise SystemExit(str(e))
            dev = None
            if before != str(e):
                before = str(e)
                print(f"{time.strftime('%H:%M:%S')} {e}", flush=True)
            time.sleep(1)
            continue
        if state != before:
            before = state
            guess, configured, count, judged, epoch, lengths = state
            print(f"{time.strftime('%H:%M:%S')} 推定 {OS.get(guess, guess)} | 列挙の番号 {epoch}、"
                  f"設定{'済み' if configured else '待ち'}、要求 {count} 件(判定に使った数 {judged})")
            print(f"  要求の並び: {' '.join(f'{n:02X}' for n in lengths) or 'なし'}{' ...' if count > len(lengths) else ''}")
            if args.right:
                show_right(dev)
            print(end="", flush=True)
        if not args.watch:
            return
        time.sleep(0.5)


if __name__ == "__main__":
    main()
