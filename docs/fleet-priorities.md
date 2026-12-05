# Fleet-driven compatibility roadmap — 2026-12-05

Based on the operator's GLPI printer export: 111 records, including 92 USB-only, 10 Ethernet-only, 9 with neither flag. Excluding one synthetic USB test record yields 91 USB records. These are inventory objects/queues, not a verified unique physical-device count. Copies and shared queues must be deduplicated by verified hardware identity. The Ethernet-only devices should continue using existing GLPI SNMP monitoring. Nine unclassified records (including two FDM printers) are outside the initial scope.

Only aggregate model names and counts are retained here; no site names, serials, hostnames or individual asset identifiers.

## USB model coverage targets

| Manufacturer | Model or driver series | Objects |
|---|---|---:|
| Epson | L3100 | 3 |
| Epson | L3210 | 3 |
| Epson | L3250 | 3 |
| Epson | L120 | 2 |
| Epson | L1250 | 2 |
| Epson | L312 | 2 |
| Epson | L364 | 2 |
| Epson | L1800 | 1 |
| Epson | L18050 | 1 |
| Epson | L200 | 1 |
| Epson | L3050 | 1 |
| Epson | L3070 | 1 |
| Epson | L3150 | 1 |
| Epson | L800 | 1 |
| Epson | L805 | 1 |
| Epson | Stylus TX400 | 1 |
| Epson | SX430 | 1 |
| HP | LaserJet Professional P1102 | 5 |
| HP | LaserJet Professional P1102w | 3 |
| HP | LaserJet P1005 | 2 |
| HP | LaserJet Professional M1132 MFP | 2 |
| HP | Ink Tank Wireless 410 | 1 |
| HP | Laser MFP 131/133/135-138 | 1 |
| HP | LaserJet 1020 | 1 |
| HP | LaserJet MFP M28-M31 | 1 |
| HP | LaserJet P2035 | 1 |
| HP | LaserJet Pro MFP M125-M126 PCLmS | 1 |
| HP | Universal Printing PS (actual model unknown) | 1 |
| Brother | DCP-1600 | 3 |
| Brother | DCP-L2520DW (includes copy queue) | 3 |
| Brother | DCP-1510 | 2 |
| Brother | DCP-1610W | 1 |
| Brother | DCP-7025 | 1 |
| Brother | DCP-L2500D | 1 |
| Brother | DCP-T225 | 1 |
| Brother | DCP-T510W | 1 |
| Brother | MFC-L2700D | 1 |
| Pantum | M6500 | 6 |
| Pantum | M6500W | 3 |
| Pantum | P2200 | 2 |
| Pantum | BM2300 | 1 |
| Pantum | M6550NW | 1 |
| Canon | G2010 | 3 |
| Canon | MF450 UFR II | 2 |
| Canon | G1010 | 1 |
| Canon | G3010 | 1 |
| Canon | MF3010 | 1 |
| Canon | MF3200 | 1 |
| Canon | MG2500 | 1 |
| Samsung | SCX-3400 | 2 |
| Samsung | ML-2850 PCL6 | 1 |
| Samsung | SCX-3200 | 1 |
| Xerox | Phaser 3117 | 1 |
| Xerox | WorkCentre 5021n | 1 |
| Kyocera | FS-1020MFP GX (XPS) | 1 |
| Katusha | M133 (PS) | 1 |

Totals: Epson 27, HP 19, Brother 14, Pantum 13, Canon 10, Samsung 4, Xerox 2, Kyocera 1, Katusha 1. Sum 91. The first five vendors represent 83/91 = 91.2% of USB records, not demonstrated compatibility.

## Priority and acceptance gates

1. Epson: finish L364 regression and confirm counters against the device. Then target L3100/L3210/L3250, L120/L1250/L312 and remaining models. Use EWR read-only protocol references; avoid blindly applying EEPROM mappings from one model to another.
2. HP: prioritize P1102/P1102w (8), P1005 and M1132 (4 more), then other models. Host-based models need explicit bidirectional protocol evidence; do not assume PJL or IPP support. Resolve the actual model behind Universal Printing PS.
3. Brother: DCP-1600/DCP-1510/DCP-1610W and DCP-L2500D/L2520DW/MFC-L2700D families. Validate compatible PJL/vendor status; inkjet T-series may need different transport/protocol.
4. **Pantum (P0, parallel with Epson and HP):** M6500/M6500W (9), then P2200 (2), BM2300 (1) and M6550NW (1). Do not defer until other vendors are finished. PrintVisor's public supported-model list includes M6500NW; the supplied ink.dll has a separate enterprise 33241 SNMP branch (model/serial), but USB lifetime-counter retrieval is not established. Investigate the common USB/PJL dispatch and Windows Bidi path, then the official Pantum driver if needed. Use only read-only queries with actual capability evidence. Validate on M6500 USB-only first; network-only success is not acceptance.
5. Canon: G1010/G2010/G3010 and MG2500 inkjets, MF3010/MF3200, MF450 UFR II. Separate protocol families; no assumption that UFR II and CAPT support the same hardware counters.
6. Samsung, Xerox, Kyocera, Katusha: investigate model-specific protocols after the five major vendors; no automatic cross-model inference.

All model names derived from queue names are discovery hints, not hardware identity. Support means physical count comparison, normal printing after collection, repeatable measurements, verified serial identity, correct counter semantics, and safe native GLPI association. Track per-model status separately. No real counters may be exported before the relevant gates pass.

Prior reference: docs/printer-protocol-research.md. Keep Windows 7 SP1/10/11 x86/x64, existing drivers, one Rust EXE, no reset/maintenance commands, and the installed GLPI Injector.

### Epson L364 physical test — diagnostic 0.0.25

Operator supplied a successful Windows 11 x64 OVERLAPPED trace for VID 04b8/PID 08d1/MI 01. D4 init, EPSON-CTRL open, credit request/grant, ST2 receive, channel close and D4 exit all succeeded; attempted 1, errors 0, exit 0. Candidate color 44962, mono 21429, sum 66391; additional slots 310, 525, 0. Actual serial and host identifiers are omitted. Transport gate passed on this device, but physical counter semantics, post-test printing, controlled deltas and GLPI export remain unverified. Separate IEEE1284 identity test on 0.0.25 failed on length mismatch; 0.0.26 adds bounded length conventions and diagnostic bytes; CI 47508666884 passed, hardware retest pending. Do not mark whole-model support complete.


### L364 controlled print deltas — 2026-12-05

Operator tested diagnostic 0.0.25, same physical USB device, Windows 11 x64. Successful readback after each operation:

| Operation | ST2 slot 2 | ST2 slot 3 | Sum | Slot 4 | Slot 6 | Slot 7 |
|---|---:|---:|---:|---:|---:|---:|
| Baseline | 44962 | 21429 | 66391 | 310 | 525 | 0 |
| One scan | 44962 | 21429 | 66391 | 310 | 525 | 0 |
| One page black text | 44962 | 21430 | 66392 | 310 | 525 | 0 |
| One page colored text | 44963 | 21430 | 66393 | 310 | 525 | 0 |

The controlled deltas establish slot 2 as responsive to color printing and slot 3 to monochrome printing on this device. The sum tracks the tested printed impressions, not necessarily absolute lifetime page count, all copy operations, physical sheets, or every engine impression. Copy and scan counters and additional ST2 slots remain unverified; operator explicitly deferred further tests. Prioritize a restricted pilot using confirmed print deltas; do not emit unknown metrics as zero. Keep export disabled until native GLPI association, metric mapping, missing-field behavior and a real-device pilot are verified. Do not generalize L364 findings to other models or all 08D1 devices. No host or serial identifiers included.
