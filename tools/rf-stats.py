# /// script
# requires-python = ">=3.10"
# dependencies = ["hidapi==0.14.0.post4"]
# ///
"""M2R の USB ドングルから、2.4GHz 接続の遅延と再送の統計を読む。

    uv run --script tools/rf-stats.py [--interval 5]

遅延は前回の読み取りからの集計。キーを打ちながら実行する。
  左の区間: 左の無線部が打鍵を受け取ってから、右が受け取るまで(ドングルでの待ちを含む)
  右の区間: 右がレポートを作ってから、PC がドングルから読み終えるまで
  左の打鍵が PC に届くまで = 左の区間 + 右の区間
どちらにも、キースイッチのデバウンス(約 5ms)と、hold-tap などのキーマップの判定時間は含まない。

回数は前回の読み取りからの増分。
  チャネル変更: 損失(再送しても届かない状態)によるチャネルの変更の回数
  うち左: チャネル変更のうち、左の損失で移った回数(古いドングルでは 0)
  探索: 右からの受信が途絶えて、探すためにチャネルを変えた回数(古いドングルでは 0)
"""
import argparse
import struct
import time

import hid

VID, PID, USAGE_PAGE, REPORT_ID = 0x1D50, 0x615E, 0xFF52, 4
FORMAT = "<4B HHI HHI 4I 4H"
UNIT_MS = 0.05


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


def latency(n, worst, total):
    return f"平均 {total / n * UNIT_MS:5.2f}ms 最大 {worst * UNIT_MS:6.2f}ms ({n} 件)" if n else "データなし"


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--interval", type=float, default=5, help="読み取る間隔(秒)")
    args = parser.parse_args()

    dev = find_dongle()
    if not dev:
        raise SystemExit("ドングルが見つかりません")
    before = before16 = None
    while True:
        data = bytes(dev.get_feature_report(REPORT_ID, 1 + struct.calcsize(FORMAT)))[1:]
        version, chan, flags, battery, ln, lmax, lsum, rn, rmax, rsum, *counts, turn, hop_left, search, _ = struct.unpack(FORMAT, data)
        counts16 = (hop_left, search)
        if version != 1:
            raise SystemExit(f"未対応の形式です: {version}")
        if before:
            rx, bad, retry, hop = ((b - a) & 0xFFFFFFFF for a, b in zip(before, counts))
            hop_left, search = ((b - a) & 0xFFFF for a, b in zip(before16, counts16))
            print(f"{2400 + chan}MHz 左{'○' if flags & 1 else '×'} 右{'○' if flags & 2 else '×'} 左の電池 {battery}%"
                  f" | 受信 {rx} 不正 {bad} 再送 {retry} 損失によるチャネル変更 {hop}(うち左 {hop_left})、探索 {search} 折り返し最大 {turn}us")
            print(f"  左の区間 {latency(ln, lmax, lsum)}\n  右の区間 {latency(rn, rmax, rsum)}", flush=True)
        before, before16 = counts, counts16
        time.sleep(args.interval)


if __name__ == "__main__":
    main()
