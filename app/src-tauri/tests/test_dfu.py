import asyncio
import io
import struct
import json
from contextlib import redirect_stdout
import tempfile
import threading
import zipfile
from types import SimpleNamespace
from pathlib import Path
import subprocess
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))
import dfu


class Peripheral:
    def __init__(self, receipt=80):
        self.receipt = receipt
        self.firmware = bytearray()
        self.phase = 0

    async def start_notify(self, uuid, callback):
        self.notify = callback

    async def write_gatt_char(self, uuid, data, response):
        if uuid == dfu.CONTROL:
            self.phase = data[0]
            if data in (b"\x02\x01", b"\x04"):
                self.notify(None, bytes([16, self.phase, 1]))
        elif self.phase == 1:
            self.notify(None, b"\x10\x01\x01")
        elif self.phase == 3:
            self.firmware.extend(data)
            if len(self.firmware) == 80:
                self.notify(None, bytes([17, self.receipt, 0, 0, 0]))
            if len(self.firmware) == 160:
                self.notify(None, b"\x10\x03\x01")


class TestDfu(unittest.TestCase):
    def test_xiao_plus_dfu_excludes_application_ports(self):
        ports = [
            SimpleNamespace(device="COM7", vid=0x2886, pid=0x0064),
            SimpleNamespace(device="COM6", vid=0x2886, pid=0x8064),
            SimpleNamespace(device="COM8", vid=0x1D50, pid=0x615E),
            SimpleNamespace(device="COM9", vid=0x1234, pid=0x0064),
        ]
        with patch.object(dfu, "comports", return_value=ports), redirect_stdout(io.StringIO()) as output:
            dfu.serial_main()
        self.assertEqual(json.loads(output.getvalue()), ["COM7"])

    def test_ota_checks_receipts_before_activation(self):
        image = bytes(range(160))
        client = Peripheral()
        steps = []
        asyncio.run(dfu.ota(client, image, bytes(14), lambda *a: steps.append(a)))
        self.assertEqual(steps, [("erase",), ("transfer", 0, 160), ("transfer", 160, 160), ("verify",)])
        self.assertEqual(client.firmware, image)
        self.assertEqual(client.phase, 5)
        client = Peripheral(79)
        with self.assertRaises(RuntimeError):
            asyncio.run(dfu.ota(client, image, bytes(14), lambda *a: None))
        self.assertEqual(client.phase, 3)

    def test_serial_zero_exit_is_not_success(self):
        with patch("subprocess.run", return_value=subprocess.CompletedProcess([], 0, b"Failed to upgrade", b"")):
            with self.assertRaises(RuntimeError):
                dfu.nrfutil("serial")


def uf2(size=0x1000):
    image = bytearray(range(256)) * (size // 256)
    struct.pack_into("<II", image, 0, 0x20008000, 0x27101)
    count = size // 256
    return image, b"".join(
        struct.pack("<8I", 0x0a324655, 0x9e5d5157, 0x2000, 0x27000 + i*256, 256, i, count, 0xada52840)
        + image[i*256:(i+1)*256] + bytes(220) + b"0o\xb1\x0a" for i in range(count))


class Bootloader:
    """ブートローダー 0.9.2 の応答を模した BleakClient。fault で異常を起こす段階を選ぶ"""
    model = b"XIAO nRF52840 Plus"

    def __init__(self, fault=None, reply=None):
        self.fault, self.reply = fault, reply
        self.firmware, self.op, self.size, self.active = bytearray(), 0, 0, False
        self.services = SimpleNamespace(get_characteristic=lambda uuid: uuid == dfu.PACKET)

    async def __aenter__(self):
        if self.fault == "connect":
            raise RuntimeError("Unreachable")
        return self

    async def __aexit__(self, *_):
        pass

    async def read_gatt_char(self, uuid):
        return self.model

    async def start_notify(self, uuid, callback):
        self.notify = lambda data: callback(None, data)

    def answer(self, op):
        if self.fault == op:
            if self.reply:
                self.notify(self.reply)
            return
        self.notify(bytes([16, op, 1]))

    async def write_gatt_char(self, uuid, data, response):
        if self.fault == "gone":
            raise RuntimeError("Not connected")
        if uuid == dfu.CONTROL:
            self.op = data[0]
            if data in (b"\x02\x01", b"\x04"):
                self.answer(data[0])
            if data == b"\x05":
                self.active = True
                raise RuntimeError("Disconnected")  # 応答の前に再起動した場合
        elif self.op == 1:
            self.size = struct.unpack("<III", data)[2]
            self.answer(1)
        elif self.op == 3:
            self.firmware.extend(data)
            if self.fault == "cut" and len(self.firmware) >= 2000:
                self.fault = "gone"
            if len(self.firmware) >= self.size:
                self.answer(3)
            elif len(self.firmware) % 80 == 0:
                self.notify(struct.pack("<BI", 17, len(self.firmware)))


class Air:
    """BleakScanner の代わり。scans は、検索ごとに見つかる機器のアドレス"""
    def __init__(self, *scans, error=None):
        self.scans, self.error = list(scans), error

    def __call__(self, detected):
        self.detected = detected
        return self

    async def start(self):
        if self.error:
            raise self.error
        for address in self.scans.pop(0):
            self.detected(SimpleNamespace(address=address), SimpleNamespace(local_name="AdaDFU"))
        self.detected(SimpleNamespace(address="other"), SimpleNamespace(local_name="Mouse"))

    async def stop(self):
        pass


class TestOta(unittest.TestCase):
    def run_ota(self, air, client=None, mode="restart", stdin=(b"go\n",)):
        """標準出力の各行と、Console が go を送った回数を返す"""
        image, raw = uf2()
        client = client or Bootloader()
        fed, hold = list(stdin), threading.Event()

        def read(fd, n):
            if fed:
                if fed[0] == b"go\n":  # reboot の行が出てから送る
                    while '"reboot"' not in output.getvalue() and not hold.wait(0.005):
                        pass
                return fed.pop(0)
            hold.wait()
            return b""

        def genpkg(*args):
            with zipfile.ZipFile(args[-1], "w") as z:
                z.writestr("app.bin", Path(args[-2]).read_bytes())
                z.writestr("app.dat", bytes(14))

        ota, search = dfu.ota, dfu.search
        with tempfile.TemporaryDirectory() as tmp, redirect_stdout(io.StringIO()) as output, \
                patch.object(dfu, "BleakScanner", air), patch.object(dfu.os, "read", read), \
                patch.object(dfu, "BleakClient", lambda device, timeout: client), \
                patch.object(dfu, "nrfutil", genpkg), \
                patch.object(dfu, "ota", lambda *a: ota(*a, slow=0.05, reply_timeout=0.05)), \
                patch.object(dfu, "search", lambda s, settle=0: search(0.05, 0)):
            path = Path(tmp) / "m2r_left.uf2"
            path.write_bytes(raw)
            try:
                asyncio.run(dfu.ota_main(str(path), mode))
            finally:
                hold.set()
        lines = [json.loads(line) for line in output.getvalue().splitlines()]
        self.assertEqual(sum(l["phase"] in ("done", "failed") for l in lines), 1)
        if lines[-1]["phase"] == "done":
            self.assertEqual(client.firmware, image)
            self.assertTrue(client.active)
        else:
            self.assertFalse(client.active)
        return lines

    def phases(self, lines):
        return [l["phase"] for i, l in enumerate(lines) if not i or lines[i-1]["phase"] != l["phase"]]

    def test_normal_update_reports_every_stage(self):
        lines = self.run_ota(Air([], ["A"]))
        self.assertEqual(self.phases(lines),
                         ["search", "reboot", "search", "connect", "erase", "transfer", "verify", "done"])
        sent = [(l["done"], l["total"]) for l in lines if l["phase"] == "transfer"]
        self.assertEqual((sent[0], sent[-1]), ((0, 0x1000), (0x1000, 0x1000)))

    def test_retry_goes_to_the_waiting_device_without_reboot(self):
        self.assertNotIn("reboot", self.phases(self.run_ota(Air(["A"]), mode="retry", stdin=())))

    def failed(self, stage, text, waiting, *args, **kwargs):
        last = self.run_ota(*args, **kwargs)[-1]
        self.assertEqual(last["phase"], "failed")
        self.assertIn(stage, last["message"])
        self.assertIn(text, last["message"])
        self.assertEqual(last["waiting"], waiting, last["message"])

    def test_search_failures(self):
        self.failed("検索中", "Bluetooth を使えません", False, Air(error=OSError("off")))
        self.failed("検索中", "すでに更新を待ち受けています", False, Air(["A"]))
        self.failed("検索中", "見つかりません", True, Air([], []))
        self.failed("検索中", "複数あります", True, Air([], ["A", "B"]))

    def test_connect_failures_can_be_retried(self):
        self.failed("接続中", "Unreachable", True, Air([], ["A"]), Bootloader("connect"))
        other = Bootloader()
        other.model = b"Feather"
        self.failed("接続中", "XIAO nRF52840 ではありません", True, Air([], ["A"]), other)

    def test_transfer_failures_name_the_stage(self):
        for fault, reply, stage, text in [
            (1, None, "消去中", "応答がありません"),
            (1, b"\x10\x01\x02", "消去中", "状態が不正"),
            ("cut", None, "転送中", "Not connected"),
            (3, b"\x11\0\0\0\0", "転送中", "応答が違います"),
            (4, b"\x10\x04\x05", "検証中", "CRC の不一致"),
        ]:
            with self.subTest(fault=fault, reply=reply):
                self.failed(stage, text, False, Air([], ["A"]), Bootloader(fault, reply))
                self.failed(stage, "USB (UF2)", False, Air([], ["A"]), Bootloader(fault, reply))

    def test_cancel_before_reboot_leaves_the_keyboard_running(self):
        last = self.run_ota(Air([], []), stdin=(b"",))[-1]
        self.assertEqual((last["phase"], last["waiting"]), ("failed", False))
        self.assertIn("中止", last["message"])


if __name__ == "__main__":
    unittest.main()
