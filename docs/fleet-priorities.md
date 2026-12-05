# Deployment fleet priorities — provisional, 2026-12-05

The school has a previously reported GLPI inventory of 110 printer objects; this is not a verified count of distinct physical USB printers. The full row-level export is currently unavailable. Known models from operator reports and previous inventory context:

| Family | Known models | Priority / reason |
|---|---|---|
| Epson inkjet | L364, Stylus TX400 Series | P0: USB hardware diagnostics; L364 physical trace, TX400 protocol to validate |
| Pantum | M6500 Series, M6500W Series | P0: known fleet models, verify vendor-specific USB status or PJL before use |
| HP | LaserJet Professional P1102 | P0: host-based model, do not assume PJL PAGECOUNT works; investigate bidirectional driver/protocol |
| Brother | DCP-1600, MFC-L2700DN | P0 for local USB instances; PJL or vendor status protocol only with evidence |
| Epson | L18050 | Verify USB versus existing network SNMP; prioritize USB only if present |
| Canon | MF440 Series, MF450 Series | Known network instances already monitored by GLPI; USB variants still need verification |

Names such as Brother_zav and HP040E3C63B06C are not reliable model identifiers. Other models and quantities remain unknown. No support claim or verified counters are implied by this list. Exclude 3D printers and synthetic test records; do not replace working network SNMP polling. Prioritize actual USB models by distinct physical assets and count after the full export is supplied.

## Read-only GLPI query

```sql
SELECT COALESCE(m.name,'(unknown)') AS manufacturer,
       COALESCE(pm.name,'(unknown)') AS model,
       p.have_usb, p.have_ethernet,
       COUNT(*) AS glpi_objects
FROM glpi_printers p
LEFT JOIN glpi_manufacturers m ON m.id=p.manufacturers_id
LEFT JOIN glpi_printermodels pm ON pm.id=p.printermodels_id
WHERE p.is_deleted=0 AND p.is_template=0
GROUP BY m.name,pm.name,p.have_usb,p.have_ethernet
ORDER BY glpi_objects DESC,manufacturer,model;
```

The USB/Ethernet flags are hints, not proof of live transport. Validate against locally attached interfaces. Unknown models must not be assigned a generic protocol blindly. Physical acceptance requires device total comparison, repeatability, normal printing after query, stable serial matching, correct native GLPI association and preservation of existing agent behavior.
