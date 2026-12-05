<?php

declare(strict_types=1);

require __DIR__ . '/../usbprinterinventory/src/PreviewValidator.php';
require __DIR__ . '/../usbprinterinventory/src/AssetMatcher.php';

use GlpiPlugin\Usbprinterinventory\AssetMatcher;

function check(bool $ok, string $message): void {
    if (!$ok) { throw new RuntimeException($message); }
}
final class ReadOnlyDB {
    public array $tables = [];
    public function request(array $q): array {
        $rows = $this->tables[$q['FROM']] ?? [];
        return array_slice(array_values(array_filter($rows, static function ($row) use ($q) {
            foreach ($q['WHERE'] as $k => $v) {
                if ($row[$k] != $v) { return false; }
            }
            return true;
        })), 0, $q['LIMIT']);
    }
}
$now = 1796457600;
$usb = ['hardware_serial' => 'HW123456', 'inventory_serial' => '41424344',
    'container_id' => '{12345678-1234-1234-1234-123456789abc}', 'port' => 'USB001'];
$report = ['schema_version' => 1, 'collector_version' => '0.0.35', 'host' => 'UNTRUSTED-NAME',
    'observed_at_unix' => $now, 'collection_mode' => 'glpi_native_preview', 'status' => 'ok',
    'usb_interfaces' => 1, 'supported_interfaces' => 1, 'glpi_export_allowed' => false,
    'errors' => [], 'identity_only' => [], 'printers' => [[
        'preview_only' => true, 'glpi_export_allowed' => false, 'absolute_total_verified' => false,
        'copy_semantics_verified' => false, 'usb_identity' => $usb, 'proposed_inventory' => [
            'deviceid' => 'USBPI-PREVIEW-EPSON-L364-41424344', 'itemtype' => 'Printer', 'partial' => true,
            'action' => 'inventory', 'content' => ['versionclient' => 'USBPrinterInventory-0.0.35',
                'network_device' => ['type' => 'Printer', 'name' => 'EPSON L364 Series', 'serial' => '41424344',
                    'manufacturer' => 'EPSON', 'model' => 'L364 Series'],
                'pagecounters' => ['total' => 107, 'black' => 85, 'color' => 22]],
        ],
    ]]];
$DB = new ReadOnlyDB();
$DB->tables = [
    'glpi_computers' => [['id' => 42, 'entities_id' => 3, 'is_deleted' => 0, 'is_template' => 0]],
    'glpi_printers' => [['id' => 17, 'entities_id' => 3, 'is_deleted' => 0, 'is_template' => 0,
        'serial' => '41424344', 'name' => 'EPSON L364 Series', 'have_usb' => 1, 'have_ethernet' => 0,
        'have_wifi' => 0, 'manufacturers_id' => 0, 'printermodels_id' => 0]],
    'glpi_assets_assets_peripheralassets' => [['itemtype_peripheral' => 'Printer', 'items_id_peripheral' => 17,
        'itemtype_asset' => 'Computer', 'items_id_asset' => 42, 'is_deleted' => 0, 'is_dynamic' => 1]],
];
$baseline = $DB->tables;
$run = static fn(array $r = []) => AssetMatcher::matchPreview(json_encode($r ?: $report, JSON_THROW_ON_ERROR), 42, $now);
$a = $run();
check($a['results'][0]['printer_id'] === 17 && $a['results'][0]['status'] === 'matched', 'expected matching existing asset');
check($a['write_allowed'] === false && $a['results'][0]['write_allowed'] === false, 'never authorize write');
$cases = [
    'duplicate_serial' => static function (&$t) { $p = $t['glpi_printers'][0]; $p['id'] = 18; $p['entities_id'] = 4; $t['glpi_printers'][] = $p; },
    'serial_not_found' => static function (&$t) { $t['glpi_printers'] = []; },
    'printer_not_active' => static function (&$t) { $t['glpi_printers'][0]['is_deleted'] = 1; },
    'entity_mismatch' => static function (&$t) { $t['glpi_printers'][0]['entities_id'] = 4; },
    'not_exclusive_usb' => static function (&$t) { $t['glpi_printers'][0]['have_ethernet'] = 1; },
    'model_unconfirmed' => static function (&$t) { $t['glpi_printers'][0]['name'] = 'Another model'; },
    'computer_link_not_unique_or_dynamic' => static function (&$t) { $t['glpi_assets_assets_peripheralassets'][0]['items_id_asset'] = 99; },
];
foreach ($cases as $reason => $mutate) {
    $DB->tables = $baseline;
    $mutate($DB->tables);
    check($run()['results'][0]['reason'] === $reason, 'expected block: ' . $reason);
}
$DB->tables = $baseline;
$DB->tables['glpi_assets_assets_peripheralassets'][] = $DB->tables['glpi_assets_assets_peripheralassets'][0];
check($run()['results'][0]['reason'] === 'computer_link_not_unique_or_dynamic', 'duplicate links blocked');
$DB->tables = $baseline;
foreach ([
    static function (&$r) { $r['glpi_export_allowed'] = true; },
    static function (&$r) { $r['printers'][0]['proposed_inventory']['content']['network_device']['serial'] = 'OTHER'; },
    static function (&$r) { $r['printers'][0]['proposed_inventory']['content']['pagecounters']['total'] = 108; },
    static function (&$r) { $r['observed_at_unix'] -= 86401; },
    static function (&$r) { $r['printers'][] = $r['printers'][0]; $r['usb_interfaces'] = $r['supported_interfaces'] = 2; },
] as $mutate) {
    $bad = $report; $mutate($bad);
    try { $run($bad); throw new RuntimeException('invalid preview accepted'); }
    catch (InvalidArgumentException $expected) {}
}
check($DB->tables === $baseline, 'no data mutated');
echo "Read-only preview matching tests passed\n";


// Exercise the complete inspector-to-matcher path using actual GLPI 12
// table/field names and an operator-selected computer, not report.host.
require __DIR__ . '/../usbprinterinventory/src/DeployInspector.php';
$DB->tables = $baseline + [
    'glpi_agents' => [['id' => 9, 'itemtype' => 'Computer', 'items_id' => 42]],
    'glpi_plugin_glpiinventory_taskjobs' => [['id' => 4, 'method' => 'deployinstall']],
    'glpi_plugin_glpiinventory_deploypackages' => [['id' => 11]],
    'glpi_plugin_glpiinventory_taskjobstates' => [[
        'id' => 23, 'plugin_glpiinventory_taskjobs_id' => 4, 'agents_id' => 9,
        'itemtype' => 'PluginGlpiinventoryDeployPackage', 'items_id' => 11, 'state' => 3,
    ]],
    'glpi_plugin_glpiinventory_taskjoblogs' => [
        ['id' => 1, 'plugin_glpiinventory_taskjobstates_id' => 23, 'state' => 6,
            'items_id' => 11, 'itemtype' => 'PluginGlpiinventoryDeployPackage',
            'comment' => 'Actions:action #1: ' . json_encode($report, JSON_THROW_ON_ERROR)],
        ['id' => 2, 'plugin_glpiinventory_taskjobstates_id' => 23, 'state' => 2,
            'items_id' => 11, 'itemtype' => 'PluginGlpiinventoryDeployPackage',
            'comment' => 'job successfully completed'],
    ],
];
$before = $DB->tables;
$out = \GlpiPlugin\Usbprinterinventory\DeployInspector::inspectLatest(4, 11, 42, $now);
check($out['match']['results'][0]['printer_id'] === 17, 'end-to-end diagnostic match');
check($out['agent_origin_authenticated'] === false && $out['write_allowed'] === false, 'no write authorization');
check($DB->tables === $before, 'inspection does not mutate DB');
echo "Deploy-to-asset diagnostic integration contract passed\n";
