import asyncio
import io
import json
from contextlib import redirect_stdout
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
            asyncio.run(dfu.main("serial"))
        self.assertEqual(json.loads(output.getvalue()), ["COM7"])

    def test_ota_checks_receipts_before_activation(self):
        image = bytes(range(160))
        client = Peripheral()
        asyncio.run(dfu.ota(client, image, bytes(14)))
        self.assertEqual(client.firmware, image)
        self.assertEqual(client.phase, 5)
        client = Peripheral(79)
        with self.assertRaises(RuntimeError):
            asyncio.run(dfu.ota(client, image, bytes(14)))
        self.assertEqual(client.phase, 3)

    def test_serial_zero_exit_is_not_success(self):
        with patch("subprocess.run", return_value=subprocess.CompletedProcess([], 0, b"Failed to upgrade", b"")):
            with self.assertRaises(RuntimeError):
                dfu.nrfutil("serial")


if __name__ == "__main__":
    unittest.main()
