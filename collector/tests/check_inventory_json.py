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
    # Preview must be a valid JSON wrapper, never a directly sendable inventory.
    body = bytes([0x36, 32]) + struct.pack("<8I", *slots) + b"\x40\x08TEST1234"
    path.write_bytes(b"@BDC ST2\r\n" + struct.pack("<H", len(body)) + body)
    result = subprocess.run([str(exe), "--parse-st2-preview", str(path)], capture_output=True, check=True)
    preview = json.loads(result.stdout)
    assert preview["collection_mode"] == "offline_preview_fixture"
    assert preview["glpi_export_allowed"] is False
    assert "itemtype" not in preview
    p = preview["printers"][0]
    assert p["preview_only"] is True and p["glpi_export_allowed"] is False
    assert p["absolute_total_verified"] is False and p["copy_semantics_verified"] is False
    inv = p["proposed_inventory"]
    assert inv["itemtype"] == "Printer" and inv["partial"] is True
    assert inv["content"]["network_device"]["serial"] == "TEST1234"
    assert inv["content"]["pagecounters"] == {"total": 66391, "black": 21429, "color": 44962}
    if len(sys.argv) == 3:
        import jsonschema
        schema = json.loads(pathlib.Path(sys.argv[2]).read_text())
        jsonschema.validate(inv, schema)
        print("Native preview payload matches pinned GLPI inventory schema")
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
