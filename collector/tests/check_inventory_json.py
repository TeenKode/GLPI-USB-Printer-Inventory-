"""Independent JSON parser acceptance test; no USB device required."""
import json
import os
import pathlib
import struct
import subprocess
import sys
import tempfile

exe = pathlib.Path(sys.argv[1]).resolve()
with tempfile.TemporaryDirectory() as directory:
    path = pathlib.Path(directory) / "st2.bin"
    slots = [0xffffffff, 0xffffffff, 44962, 21429, 310, 0xffffffff, 525, 0]
    body = bytes([0x36, 32]) + struct.pack("<8I", *slots) + b'\x40\x04T"\\1'
    path.write_bytes(b"@BDC ST2\r\n" + struct.pack("<H", len(body)) + body)
    result = subprocess.run([str(exe), "--parse-st2-json", str(path)], capture_output=True, check=True)
    report = json.loads(result.stdout)
    assert report["schema_version"] == 1
    assert report["collection_mode"] == "offline_fixture"
    assert report["status"] == "ok"
    assert report["glpi_export_allowed"] is False
    assert len(report["printers"]) == 1
    p = report["printers"][0]
    assert p["serial"] == 'T"\\1'
    assert p["raw_counters"] == [None, None, 44962, 21429, 310, None, 525, 0]
    assert p["semantics_verified"] is False
    assert len(p["counters"]) == 5 and all(v is None for v in p["counters"].values())
    path.write_bytes(b"invalid")
    result = subprocess.run([str(exe), "--parse-st2-json", str(path)], capture_output=True)
    assert result.returncode != 0
    report = json.loads(result.stdout)
    assert report["status"] == "error" and not report["printers"] and report["errors"]
if os.name == "nt":
    # Hosted CI is hardware-free. Never invoke the USB protocol from CI.
    result = subprocess.run([str(exe), "--list-usb"], capture_output=True, check=True)
    assert b"USBPRINT_INTERFACES=" in result.stdout
print("Independent JSON contract tests passed")
