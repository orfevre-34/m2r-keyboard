"""XIAO nRF52840 application-only DFU, invoked by M2R Console."""
import asyncio
import json
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import zipfile

from bleak import BleakClient, BleakScanner
from serial.tools.list_ports import comports

CONTROL = "00001531-1212-efde-1523-785feabcd123"
PACKET = "00001532-1212-efde-1523-785feabcd123"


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
                             "dfu", *args], capture_output=True, timeout=240)
    # nrfutil 0.5.3.post16 returns zero even after a serial transfer failure.
    if args[0] == "serial" and b"Device programmed." not in result.stdout.splitlines():
        error = next((line for line in result.stdout.splitlines() if b"Failed to upgrade" in line),
                     result.stderr or b"Serial DFU did not confirm completion")
        raise RuntimeError(error.decode(errors="replace"))
    if result.returncode:
        raise RuntimeError((result.stderr or result.stdout).decode(errors="replace")[-600:])


async def ota(client, image, init):
    replies = asyncio.Queue()
    await client.start_notify(CONTROL, lambda _, data: replies.put_nowait(bytes(data)))

    async def control(data):
        await client.write_gatt_char(CONTROL, data, response=True)

    async def packet(data):
        await client.write_gatt_char(PACKET, data, response=False)

    async def expect(value):
        reply = await asyncio.wait_for(replies.get(), 30)
        if reply != value:
            raise RuntimeError(f"DFU response {reply.hex()} (expected {value.hex()})")

    await control(b"\x01\x04")
    await packet(struct.pack("<III", 0, 0, len(image)))
    await expect(b"\x10\x01\x01")
    await control(b"\x02\x00")
    for i in range(0, len(init), 20):
        await packet(init[i:i+20])
    await control(b"\x02\x01")
    await expect(b"\x10\x02\x01")
    await control(b"\x08\x04\x00")
    await control(b"\x03")
    for i in range(0, len(image), 20):
        await packet(image[i:i+20])
        end = i + 20
        if end % 80 == 0 and end < len(image):
            await expect(struct.pack("<BI", 17, end))
    await expect(b"\x10\x03\x01")
    await control(b"\x04")
    await expect(b"\x10\x04\x01")
    await control(b"\x05")


async def main(mode, target=None, file=None):
    if mode == "serial":
        devices = {p.device: p for p in comports()
                   if p.vid == 0x2886 and p.pid in (0x44, 0x45, 0x64)}
    elif mode == "ota":
        found = await BleakScanner.discover(timeout=5, return_adv=True)
        devices = {d.address: d for d, adv in found.values() if adv.local_name == "AdaDFU"}
    else:
        raise ValueError("Unknown DFU mode")
    if target is None:
        print(json.dumps(list(devices)))
        return
    if target not in devices:
        raise ValueError("DFU target disconnected")
    with tempfile.TemporaryDirectory() as tmp:
        binary = Path(tmp) / "app.bin"
        binary.write_bytes(application(Path(file)))
        package = Path(tmp) / "app.zip"
        nrfutil("genpkg", "--dev-type", "0x0052", "--application", binary, package)
        if mode == "serial":
            nrfutil("serial", "--package", package, "-p", target, "-b", "115200", "--singlebank")
        else:
            with zipfile.ZipFile(package) as z:
                image, init = z.read("app.bin"), z.read("app.dat")
            async with BleakClient(devices[target]) as client:
                if not client.services.get_characteristic(PACKET):
                    raise ValueError("Nordic Legacy DFU unavailable")
                model = await client.read_gatt_char("00002a24-0000-1000-8000-00805f9b34fb")
                if not model.startswith(b"XIAO nRF52840"):
                    raise ValueError(f"Unexpected DFU device {model!r}")
                await ota(client, image, init)


if __name__ == "__main__":
    try:
        asyncio.run(main(*sys.argv[1:]))
    except Exception as exc:
        sys.exit(f"{type(exc).__name__} {exc}")
