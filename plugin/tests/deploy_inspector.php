<?php

declare(strict_types=1);

require __DIR__ . '/../usbprinterinventory/src/DeployInspector.php';

use GlpiPlugin\Usbprinterinventory\DeployInspector;

function check(bool $ok, string $message): void {
    if (!$ok) { throw new RuntimeException($message); }
}
function logrow(int $id, int $state, string $message): array {
    return ['id' => $id, 'state' => $state, 'comment' => $message,
        'items_id' => 11, 'itemtype' => 'PluginGlpiinventoryDeployPackage'];
}
$json = '{"schema_version":1,"status":"ok"}';
$logs = [logrow(1, 7, 'prepared'), logrow(2, 6, 'Действия:action #1: ' . $json),
    logrow(3, 6, 'Действия:action #1, processing success'), logrow(4, 2, 'job successfully completed')];
check(DeployInspector::extractPreview($logs, 11) === $json, 'localized prefix');
$logs[1]['comment'] = 'Actions:action #1: ' . $json;
check(DeployInspector::extractPreview($logs, 11) === $json, 'English prefix');
$badCases = [
    static function (&$l) { array_pop($l); },
    static function (&$l) { $l[3]['comment'] = 'job skipped'; },
    static function (&$l) { $l[2]['comment'] = $l[1]['comment']; },
    static function (&$l) { $l[1]['items_id'] = 99; },
    static function (&$l) { $l[2]['state'] = 4; },
    static function (&$l) { $l[1]['comment'] = 'Actions:action #2: {"x":1}'; },
    static function (&$l) { $l[1]['comment'] = 'Actions:action #1: <b>{"x":1}</b>'; },
    static function (&$l) { $l[] = logrow(5, 6, 'late message'); },
];
foreach ($badCases as $case) {
    $bad = $logs; $case($bad);
    $rejected = false;
    try { DeployInspector::extractPreview($bad, 11); }
    catch (RuntimeException $e) { $rejected = true; }
    check($rejected, 'invalid log accepted');
}
echo "Deploy log extraction tests passed\n";
