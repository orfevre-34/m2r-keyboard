"""XIAO nRF52840 application-only DFU, invoked by M2R Console.

serial [ポート UF2]        USB シリアル DFU。引数がなければ更新先の一覧を JSON で返す
ota UF2 restart|retry      Bluetooth OTA。進み具合を 1 行ずつ JSON で標準出力に書く
  restart: {"phase": "reboot"} を書いた後、標準入力の go を待つ。Console が本体を再起動させる
  標準入力の cancel か切断で中止する。消去を始めた後は、最後まで続ける
"""
import asyncio
import contextlib
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import threading
import zipfile

from bleak import BleakClient, BleakScanner
from serial.tools.list_ports import comports

CONTROL = "00001531-1212-efde-1523-785feabcd123"
PACKET = "00001532-1212-efde-1523-785feabcd123"
MODEL = "00002a24-0000-1000-8000-00805f9b34fb"

STAGES = {"search": "検索", "reboot": "再起動", "connect": "接続", "erase": "消去",
          "transfer": "転送", "verify": "検証"}
STATUS = {2: "状態が不正", 3: "未対応", 4: "大きさの上限を超過", 5: "CRC の不一致", 6: "処理の失敗"}
WAITING = ("本体は更新の待ち受けのままです。「再試行」を押すか、リセットを 1 回押すと、"
           "元のファームウェアで起動します。")
ERASED = ("元のファームウェアは消去されている可能性があります。リセットを 1 回押しても動かなければ、"
          "リセットを 2 回押し、USB (UF2) で書き込んでください。")


def application(path):
    if path.stat().st_size > 2 * 0xc5000:
        raise ValueError("UF2 too large")
    raw = path.read_bytes()
    if not 0 < len(raw) <= 2 * 0xc5000 or len(raw) % 512:
        raise ValueError("Invalid UF2 length")
    image = bytearray()
    for i in range(len(raw) // 512):
        block = raw[i*512:(i+1)*512]
        expected = (0x0a324655, 0x9e5d5157, 0x2000, 0x27000 + i*256,
                    256, i, len(raw)//512, 0xada52840)
        if struct.unpack_from("<8I", block) != expected or block[-4:] != b"0o\xb1\x0a":
            raise ValueError(f"Invalid M2R UF2 block {i}")
        image += block[32:288]
    stack, reset = struct.unpack_from("<II", image)
    if not 0x20000000 < stack <= 0x20040000 or not 0x27000 < reset < 0x27000 + len(image) or not reset & 1:
        raise ValueError("Invalid application vectors")
    return image


def nrfutil(*args):
    result = subprocess.run([str(Path(sys.executable).parent /
                             ("adafruit-nrfutil.exe" if sys.platform == "win32" else "adafruit-nrfutil")),
                             "dfu", *args], stdin=subprocess.DEVNULL, capture_output=True, timeout=240)
    # nrfutil 0.5.3.post16 returns zero even after a serial transfer failure.
    if args[0] == "serial" and b"Device programmed." not in result.stdout.splitlines():
        error = next((line for line in result.stdout.splitlines() if b"Failed to upgrade" in line),
                     result.stderr or b"Serial DFU did not confirm completion")
        raise RuntimeError(error.decode(errors="replace"))
    if result.returncode:
        raise RuntimeError((result.stderr or result.stdout).decode(errors="replace")[-600:])


def package(path, tmp):
    binary, archive = Path(tmp) / "app.bin", Path(tmp) / "app.zip"
    binary.write_bytes(application(Path(path)))
    nrfutil("genpkg", "--dev-type", "0x0052", "--application", binary, archive)
    return archive


class Progress:
    def __init__(self):
        self.stage = "search"

    def __call__(self, stage, done=0, total=0):
        self.stage = stage
        print(json.dumps({"phase": stage, "done": done, "total": total}), flush=True)

    @property
    def erased(self):
        return self.stage in ("erase", "transfer", "verify")


async def ota(client, image, init, progress, slow=60, reply_timeout=20):
    replies = asyncio.Queue()
    await client.start_notify(CONTROL, lambda _, data: replies.put_nowait(bytes(data)))

    async def control(data):
        await asyncio.wait_for(client.write_gatt_char(CONTROL, data, response=True), reply_timeout)

    async def packet(data):
        await asyncio.wait_for(client.write_gatt_char(PACKET, data, response=False), reply_timeout)

    async def expect(value, timeout=reply_timeout):
        reply = await asyncio.wait_for(replies.get(), timeout)
        if reply == value:
            return
        if len(reply) == 3 and reply[:2] == value[:2]:
            raise RuntimeError(f"ブートローダーが拒否しました ({STATUS.get(reply[2], reply[2])})")
        raise RuntimeError(f"応答が違います (受信 {reply.hex()}、予定 {value.hex()})")

    progress("erase")
    await control(b"\x01\x04")
    await packet(struct.pack("<III", 0, 0, len(image)))
    await expect(b"\x10\x01\x01", slow)  # アプリ領域の消去が終わると応答する
    await control(b"\x02\x00")
    for i in range(0, len(init), 20):
        await packet(init[i:i+20])
    await control(b"\x02\x01")
    await expect(b"\x10\x02\x01")
    # 受領通知の間隔。ブートローダーの受信バッファ (32 バイト x 8) に収まる 4 個ずつにする
    await control(b"\x08\x04\x00")
    await control(b"\x03")
    progress("transfer", 0, len(image))
    for i in range(0, len(image), 20):
        await packet(image[i:i+20])
        end = i + 20
        if end % 80 == 0 and end < len(image):
            await expect(struct.pack("<BI", 17, end))
            if end % 2000 == 0:
                progress("transfer", end, len(image))
    progress("transfer", len(image), len(image))
    await expect(b"\x10\x03\x01", slow)
    progress("verify")
    await control(b"\x04")
    await expect(b"\x10\x04\x01", slow)
    try:
        await control(b"\x05")
    except Exception:
        pass  # 検証は済んでいる。再起動が応答より先になると、切断のエラーになる


def speed_up(client):
    """通信間隔を短くするよう Windows 11 に求める。既定の約 60 ms では、転送に 6 分ほどかかる。
    ほかの OS や古い Windows では何もしない。返した要求は、更新が終わるまで保持する"""
    if sys.platform != "win32":
        return None
    try:
        from winrt.windows.devices.bluetooth import BluetoothLEPreferredConnectionParameters as Params
        return client._backend._requester.request_preferred_connection_parameters(Params.throughput_optimized)
    except Exception:
        return None


async def search(seconds, settle=2.0):
    """AdaDFU を探す。1 台目が見つかってから settle 秒は、ほかの 1 台がないかを確かめる"""
    found = {}
    seen = asyncio.Event()

    def detected(device, adv):
        if adv.local_name == "AdaDFU":
            found[device.address] = device
            seen.set()

    try:
        scanner = BleakScanner(detected)
        await scanner.start()
    except Exception as exc:
        raise RuntimeError(f"この PC の Bluetooth を使えません。オンになっているか確かめてください ({exc})")
    try:
        await asyncio.wait_for(seen.wait(), seconds)
        await asyncio.sleep(settle)
    except asyncio.TimeoutError:
        pass
    finally:
        await scanner.stop()
    if len(found) > 1:
        raise RuntimeError("更新の待ち受け中の機器 (AdaDFU) が複数あります。左右を取り違えないように"
                           "中止しました。更新しない側のリセットを 1 回押してください")
    return next(iter(found.values()), None)


async def update(path, mode, go, progress, seconds=30):
    with tempfile.TemporaryDirectory() as tmp:
        with zipfile.ZipFile(package(path, tmp)) as z:
            image, init = z.read("app.bin"), z.read("app.dat")
    progress("search")
    if mode == "restart":
        # 先に待ち受けている機器があると、再起動させた側と区別できない
        if await search(3, 0):
            raise RuntimeError("別の機器 (AdaDFU) がすでに更新を待ち受けています。その機器のリセットを"
                               " 1 回押してから、やり直してください")
        progress("reboot")
        await asyncio.wait_for(go.wait(), 30)
        progress("search")
    device = await search(seconds)
    if not device:
        raise RuntimeError(f"{seconds} 秒以内に、更新の待ち受け (AdaDFU) が見つかりません。"
                           "本体を PC に近づけてください")
    progress("connect")
    async with BleakClient(device, timeout=20) as client:
        if not client.services.get_characteristic(PACKET):
            raise RuntimeError("対応するブートローダーではありません")
        model = bytes(await asyncio.wait_for(client.read_gatt_char(MODEL), 10))
        if not model.startswith(b"XIAO nRF52840"):
            raise RuntimeError(f"XIAO nRF52840 ではありません ({model!r})")
        fast = speed_up(client)
        try:
            await ota(client, image, init, progress)
        finally:
            if fast:
                fast.close()


def failure(progress, exc, restarted):
    detail = "応答がありません" if isinstance(exc, asyncio.TimeoutError) else str(exc) or type(exc).__name__
    message = f"{STAGES[progress.stage]}中に失敗しました。{detail.rstrip('。')}。"
    waiting = restarted and not progress.erased
    if progress.erased:
        message += ERASED
    elif waiting:
        message += WAITING
    return {"phase": "failed", "message": message, "waiting": waiting}


async def ota_main(path, mode):
    loop, task = asyncio.get_running_loop(), asyncio.current_task()
    go, progress = asyncio.Event(), Progress()

    def cancel():
        if not progress.erased:
            task.cancel()

    def listen():
        # sys.stdin を待つスレッドが残ると、終了時に Python がエラーになるので、直接読む
        with contextlib.suppress(RuntimeError):  # すでに終わっていれば、することはない
            while os.read(0, 64).strip() == b"go":
                loop.call_soon_threadsafe(go.set)
            loop.call_soon_threadsafe(cancel)

    threading.Thread(target=listen, daemon=True).start()
    try:
        await update(path, mode, go, progress)
        result = {"phase": "done"}
    except asyncio.CancelledError:
        waiting = mode == "retry" or go.is_set()
        result = {"phase": "failed", "waiting": waiting,
                  "message": "更新を中止しました。" + (WAITING if waiting else "")}
    except Exception as exc:
        result = failure(progress, exc, mode == "retry" or go.is_set())
    print(json.dumps(result), flush=True)


def serial_main(target=None, file=None):
    devices = [p.device for p in comports() if p.vid == 0x2886 and p.pid in (0x44, 0x45, 0x64)]
    if target is None:
        print(json.dumps(devices))
        return
    if target not in devices:
        raise ValueError("DFU target disconnected")
    with tempfile.TemporaryDirectory() as tmp:
        nrfutil("serial", "--package", package(file, tmp), "-p", target, "-b", "115200", "--singlebank")


if __name__ == "__main__":
    try:
        if sys.argv[1] == "ota":
            asyncio.run(ota_main(*sys.argv[2:]))
        else:
            serial_main(*sys.argv[2:])
    except Exception as exc:
        sys.exit(f"{type(exc).__name__} {exc}")
