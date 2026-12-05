<?php

declare(strict_types=1);

require __DIR__ . '/../usbprinterinventory/src/ObservationValidator.php';
require __DIR__ . '/../usbprinterinventory/src/ReportStore.php';

use GlpiPlugin\Usbprinterinventory\ObservationValidator;
use GlpiPlugin\Usbprinterinventory\ReportStore;

function check(bool $ok, string $message): void {
    if (!$ok) {
        throw new RuntimeException($message);
    }
}
$now = 1796457600;
$report = [
    'schema_version' => 1, 'collector_version' => '0.0.18', 'host' => 'TEST-PC',
    'observed_at_unix' => $now, 'collection_mode' => 'live', 'status' => 'ok',
    'usb_interfaces' => 1, 'supported_interfaces' => 1,
    'glpi_export_allowed' => false,
    'printers' => [[
        'provider' => 'epson', 'hardware_profile' => '04b8:08d1:mi01',
        'serial' => 'TEST', 'source' => 'usb', 'raw_format' => 'st2-paper-36-le32',
        'raw_counters' => [null, null, 44962, 21429, 310, null, 525, 0],
        'semantics_verified' => false,
        'counters' => array_fill_keys(['total_impressions', 'color_impressions',
            'monochrome_impressions', 'blank_impressions', 'sheets'], null),
    ]],
    'errors' => [],
];
$normalized = ObservationValidator::validate(json_encode($report, JSON_THROW_ON_ERROR), $now);
check($normalized === $report, 'valid report must retain raw values');
$mutations = [
    function (&$r) { $r['collection_mode'] = 'offline_fixture'; },
    function (&$r) { $r['schema_version'] = 2; },
    function (&$r) { $r['glpi_export_allowed'] = true; },
    function (&$r) { $r['printers'][0]['semantics_verified'] = true; },
    function (&$r) { $r['printers'][0]['counters']['total_impressions'] = 66701; },
    function (&$r) { $r['printers'][0]['raw_counters'][0] = -1; },
    function (&$r) { $r['printers'][0]['raw_counters'][0] = 4294967295; },
    function (&$r) { $r['printers'][0]['raw_counters'][0] = '12'; },
    function (&$r) { $r['printers'][0]['raw_counters'][0] = 1.5; },
    function (&$r) { unset($r['printers'][0]['serial']); },
    function (&$r) { $r['printers'][0]['raw_counters'] = [1]; },
    function (&$r) { $r['printers'][] = $r['printers'][0]; $r['usb_interfaces'] = $r['supported_interfaces'] = 2; },
    function (&$r) { $r['status'] = 'partial'; },
    function (&$r) { $r['observed_at_unix'] += 301; },
    function (&$r) { $r['printers'] = []; },
    function (&$r) { $r['supported_interfaces'] = 2; },
];
foreach ($mutations as $i => $mutate) {
    $bad = $report;
    $mutate($bad);
    try {
        ObservationValidator::validate(json_encode($bad, JSON_THROW_ON_ERROR), $now);
        throw new RuntimeException('accepted invalid mutation ' . $i);
    } catch (InvalidArgumentException $e) {
        // Expected.
    }
}
$empty = $report;
$empty['printers'] = [];
$empty['supported_interfaces'] = 0;
check(ObservationValidator::validate(json_encode($empty), $now)['printers'] === [], 'empty report');
$partial = $report;
$partial['usb_interfaces'] = $partial['supported_interfaces'] = 2;
$partial['status'] = 'partial';
$partial['errors'] = ['device 2 failed'];
check(ObservationValidator::validate(json_encode($partial), $now)['status'] === 'partial', 'partial report');

final class FakeDB
{
    public array $rows = [];
    public function insert(string $table, array $row): bool {
        check($table === ReportStore::TABLE, 'only plugin table allowed');
        $row['id'] = count($this->rows) + 1;
        $this->rows[$row['fingerprint']] = $row;
        return true;
    }
    public function request(array $query): array {
        check($query['FROM'] === ReportStore::TABLE, 'only plugin table allowed');
        $key = $query['WHERE']['fingerprint'];
        return isset($this->rows[$key]) ? [$this->rows[$key]] : [];
    }
}
$DB = new FakeDB();
$body = json_encode($report);
$a = ReportStore::record($body, 42, $now);
$b = ReportStore::record($body, 42, $now + 1);
$c = ReportStore::record($body, 43, $now);
check(!$a['duplicate'] && $b['duplicate'] && $a['id'] === $b['id'], 'retry must be idempotent');
check(!$c['duplicate'] && $c['id'] !== $a['id'], 'trusted computer identity scopes fingerprint');
check(count($DB->rows) === 2, 'expected two records');
try {
    ReportStore::record($body, 0, $now);
    throw new RuntimeException('accepted missing authorized identity');
} catch (InvalidArgumentException $e) {
}
echo "Validator and persistence contract tests passed\n";
