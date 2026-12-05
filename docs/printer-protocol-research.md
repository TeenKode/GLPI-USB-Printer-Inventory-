# Multivendor hardware counter research

Goal: actual cumulative device counters, not Windows spooler job history. Retain installed Windows printer drivers, Windows 7 SP1/10/11 x86/x64, bounded read-only probes, one collector EXE and existing GLPI injector. Network printers already use GLPI NetInventory; do not duplicate their monitoring by default.

## Candidate references (research, not vendored code)

| Project | Source | Scope / limitation |
|---|---|---|
| Epson Waste Reset | https://github.com/RxNaison/Epson-Waste-Reset | Epson native USB/D4 and device statistics; Apache-2.0 core, database provenance must be audited separately; exclude EEPROM writes/resets. |
| Epson Print Conf | https://github.com/Ircama/epson_print_conf | Epson ST2 and model-specific protocol data; EUPL-1.2, check obligations before reuse. |
| Brother-status-tool | https://github.com/kittennbfive/Brother-status-tool | USB vendor-specific PJL, tested HL-3150CDW, status/toner; AGPL-3.0+, not verified Windows or total-page implementation. |
| HPLIP | https://developers.hp.com/hp-linux-imaging-and-printing | HP USB, PML and LEDM channels; source component license audit and actual counter support needed. |
| Studycapt | https://github.com/mounaiban/studycapt | Canon CAPT USB status/identity; lifetime count and Windows native transport unverified. |
| Libinklevel | https://libinklevel.sourceforge.net/ | HP/Epson/Canon ink status protocols, not proof of lifetime page count. |
| ipp-usb | https://github.com/OpenPrinting/ipp-usb | BSD-2-Clause IPP-over-USB transport, inspect quirks; not a drop-in Windows driver-preserving solution and no guaranteed lifetime counter. |
| GLPI Agent | https://github.com/glpi-project/glpi-agent | Existing SNMP model and counter mappings, NetInventory task; network transport only for those mappings. |
| printer-snmp | https://github.com/joaomangini/printer-snmp | Standard network Printer-MIB lifetime count, verify counter unit. |
| PrintMaster | https://github.com/mstrhakr/printmaster | Network fleet metering, not demonstrated universal USB support. |

## Implementation order

1. Audit Epson read-only source files, license notices and data provenance; reuse only compatible code/data, pin upstream revisions. Do not import maintenance reset logic.
2. Common vendor-independent PJL INFO PAGECOUNT read-only provider on devices advertising compatible capabilities; validate with actual HP/Brother devices. No blanket command spraying, queue interference, or guessing zeros.
3. Brother vendor-specific status parser where standard PJL insufficient; Canon CAPT and HP PML/LEDM based on device capabilities.
4. IPP-over-USB only when existing driver/OS interface supports safe concurrent use and device exposes suitable lifetime metrics.
5. Unknown models are discoverable but not eligible for automatic publishing. Require physical counter comparisons, stable serial matching, cleanup, unit/semantics evidence and regression fixtures. Send only verified cumulative measurements via installed GLPI injector. Never confuse sheets with impressions or jobs with hardware counters.

No third-party code copied or dependency added by this research note. No universal USB counter library verified.


## HP P1100 and Pantum M6500 follow-up (2026-12-05)

- HP P1102w: source https://github.com/danielbchurchill/hp-p1102w-macos-driver (README blob 80f772d8f20d477b71d0f9d03b4c279ece5e3983) documents a separate HP EWS USB interface class/subclass/protocol ff/02/10 and HTTP over that interface. The example uses libusb and is GPL-2.0; no upstream code has been copied. This is evidence for P1102w, not proof for P1102 or for Windows availability with the installed driver. Do not send HTTP on USBPRINT: that may print the request as a page. Confirm the specific EWS interface, driver and read-only lifetime-counter resource before enabling the provider. No Wi-Fi setup, POST, reset, firmware or driver-binding operations.
- Pantum M6500/M6550: manufacturer confirms a lifetime count is available on the information report (https://support.pantum.com/index/productcenter/faqview/id/132.html). DodoPress (https://github.com/killindodo/DodoPress) documents ZjStream print-data generation, not a validated counter-read protocol. No safe USB query established yet. Do not infer a status opcode from print data or send undocumented vendor requests.
- Windows Bidi is another driver-mediated candidate where suitable lifetime properties are actually exposed; the generic schema does not guarantee an engine counter (https://learn.microsoft.com/en-us/windows-hardware/drivers/print/bidirectional-communication).
- New scripts/Get-Printer-Transport-Diagnostic.ps1 surveys installed local USB/DOT4 print queues, relevant PnP hardware families, driver services, and USB class/subclass/protocol compatible IDs through WMI. It does not read counters, open device handles, modify Windows settings or send printer commands. WMI records may include nonpresent hardware; compare against native present-interface enumeration. This is a diagnostic, not a new runtime dependency.
- PJL diagnostic now requires an opening and closing unique ECHO around INFO PAGECOUNT; a missing closing echo or repeated counter fails closed. --probe-pjl-single / launcher -PjlSingle explicitly selects only when exactly one present valid USBPRINT interface exists; the existing PJL-advertised capability gate remains in force. Unknown model semantics stay unverified.
