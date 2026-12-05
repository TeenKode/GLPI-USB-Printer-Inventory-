# Native GLPI 12 import experiment — TEST DATABASE ONLY

Goal: verify whether the built-in inventory path can write PrinterLog without a custom plugin, core patch, or SQL writes.

These two JSON files are deliberately synthetic. Do not upload them to a production GLPI instance. No actual USB counter values or device serials are included.

## Procedure

1. Use a disposable GLPI 12 instance or a restored copy of the database with agents and mail notifications isolated from production. Enable native inventory.
2. Record existing printers and agents. Import `01-baseline.json` through Administration > Inventory > Import from file. Verify whether a single synthetic Printer is created (if the local import rules refuse creation, use test-only rules or precreate the synthetic record with the identical serial).
3. Find the created printer and note its ID, serial, name, entity, USB/Ethernet flags, associated computers, agent relations, and page-counter history.
4. On the same server calendar day import `02-update.json`. Verify the same printer ID is selected, not a duplicate, and one daily history row now contains total=107, black=85, color=22. Reimport to verify no additional daily row.
5. In the test copy only, evaluate updating a pre-existing USB-linked printer using a corresponding synthetic serial and name. Compare before and after its metadata, links, agent ownership, and native inventory data. Even a partial inventory is NOT assumed to protect all fields.
6. Stop if import changes USB/Ethernet flags, creates duplicates, removes links, or changes unrelated inventory. Do not enable automatic sending until the test passes and actual counter semantics are independently validated.

Read-only inspection, using test database:

```sql
SELECT id, name, serial, entities_id, have_usb, have_ethernet, last_pages_counter
FROM glpi_printers
WHERE serial = 'USBPI-TEST-ONLY-20261205';

SELECT l.id, l.items_id, l.date, l.total_pages, l.bw_pages, l.color_pages
FROM glpi_printerlogs AS l
JOIN glpi_printers AS p ON p.id = l.items_id
WHERE l.itemtype = 'Printer' AND p.serial = 'USBPI-TEST-ONLY-20261205'
ORDER BY l.date, l.id;
```

Expected baseline: 100/80/20. Expected same-day update: 107/85/22. These are invented values, not measurements.

## Evidence and caveats

- GLPI 12.0.0 source: https://github.com/glpi-project/glpi/blob/12.0.0/src/Glpi/Inventory/MainAsset/Printer.php
- MainAsset rule and agent association: https://github.com/glpi-project/glpi/blob/12.0.0/src/Glpi/Inventory/MainAsset/MainAsset.php
- Schema pinned in CI: https://github.com/glpi-project/inventory_format/blob/19e213003f82d1343bfbb304f99d38ae795c0871/inventory.schema.json

Schema validation is not a GLPI runtime test. The standalone printer importer unconditionally sets have_usb=0 and have_ethernet=1 in its prepared input; whether locks or inventory rules preserve the existing record needs testing. MainAsset can also change agent associations. A successful PrinterLog update alone is insufficient. Existing native inventory and production collector behavior remain unchanged. The separate plugin is retained as a fallback, not required for this experiment.

## Operator acceptance — 2026-12-05

Operator confirmed five checks on synthetic imports after manual correction and field locking: USB remained enabled, Ethernet remained disabled, counter 107, no duplicate printer, and data visible in page counters. This confirms the native file-import path for the test case. Computer associations, agent ownership, production identity matching and automatic HTTPS submission are not yet independently verified. Native GLPI is the preferred route; custom plugin is fallback only. Real counter mapping remains blocked pending validation.

## Native HTTP transport acceptance — 2026-12-05

The operator ran the synthetic submission via the Marketplace GLPI Inventory endpoint over HTTP. HTTP 200, response `{"expiration":"4","status":"ok"}`. The GLPI history shows the current page counter updated from 107 to 109 by `inventory` at 18:25 and no subsequent USB/Ethernet changes after the manual corrections at 18:17. This confirms the native HTTP path on the tested installation. The earlier manual import checks confirmed no duplicate and visible history. Still verify agent ownership, computer association and daily history after HTTP submission; do not infer those from HTTP 200 or field history. Production export remains disabled until model-specific counter semantics and safe identity matching are validated. Keep native GLPI Inventory as the primary architecture; no custom server plugin or core patch needed for the demonstrated path.

## Installed GLPI Agent injector acceptance — 2026-12-05

On the Windows 11 test computer, GLPI Agent 1.21 is installed with its service running and the stock `glpi-injector.bat` present. The operator submitted the synthetic Printer inventory using `--file <stable UUID>.json --url <Marketplace endpoint> --no-compression --debug`. Injector reported the expected separate test agent UUID, `OK`, server response `{"expiration":"4","status":"ok"}` and exit code 0. GLPI field history shows current counter 109 -> 111 at 18:51 by `inventory`. This confirms the installed injector can submit the standalone Printer inventory over HTTP without our own HTTP client. Prefer installed injector; do not reuse the computer agent identity. Daily history, associations and normal computer inventory coexistence remain explicit checks. Real Epson counter semantics are still unverified; no production submission enabled.
