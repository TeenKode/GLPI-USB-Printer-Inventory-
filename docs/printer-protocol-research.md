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
