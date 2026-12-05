<?php

declare(strict_types=1);

use GlpiPlugin\Usbprinterinventory\DeployInspector;

Session::checkLoginUser();
Session::checkRight('config', UPDATE);
// Matching searches all entities, including trash. Only a recursive root
// administrator may run it; never expose cross-entity results to local admins.
if ((int)($_SESSION['glpiactive_entity'] ?? -1) !== 0
    || empty($_SESSION['glpiactive_entity_recursive'])
    || !Session::haveAccessToEntity(0)
    || !Plugin::isPluginActive('usbprinterinventory')) {
    Html::displayRightError();
    exit;
}

require_once __DIR__ . '/../src/PreviewValidator.php';
require_once __DIR__ . '/../src/AssetMatcher.php';
require_once __DIR__ . '/../src/DeployInspector.php';

$fields = [
    'job_id' => 'Deploy job ID (not task ID)',
    'package_id' => 'Deploy package ID',
    'computer_id' => 'Computer ID',
];
$values = [];
foreach ($fields as $key => $label) {
    $value = $_GET[$key] ?? '';
    $values[$key] = is_string($value) && preg_match('/^[0-9]{0,10}$/D', $value) === 1 ? $value : '';
}
$result = null;
$error = null;
if (isset($_GET['inspect'])) {
    try {
        if (!Plugin::isPluginActive('glpiinventory')) {
            throw new RuntimeException('GLPI Inventory must be active');
        }
        $ids = [];
        foreach ($values as $value) {
            if ($value === '' || (int)$value <= 0 || (int)$value > 4294967295) {
                throw new InvalidArgumentException('All three positive IDs are required');
            }
            $ids[] = (int)$value;
        }
        $result = DeployInspector::inspectLatest($ids[0], $ids[1], $ids[2], time());
    } catch (InvalidArgumentException | RuntimeException | JsonException $e) {
        // Do not expose DB exceptions, paths, or client-supplied strings.
        $error = 'Inspection failed. Verify the IDs, active plugin and recent successful preview. Use the server CLI for details.';
    } catch (Throwable $e) {
        $error = 'Inspection unavailable. Check GLPI server logs and installed plugin compatibility.';
    }
}

Html::header('USB Printer Inventory', '', 'config', 'plugin');
echo '<div class="card mx-auto my-3" style="max-width: 900px"><div class="card-body">';
echo '<h2 class="card-title">USB Printer Inventory — diagnostic mode</h2>';
echo '<p>Read-only inspection of a recent successful collector 0.0.35 preview. No assets or counters are written. Select the root entity recursively.</p>';
echo '<form method="get" class="mb-3">';
foreach ($fields as $key => $label) {
    echo '<div class="mb-3"><label class="form-label" for="' . htmlescape($key) . '">' . htmlescape($label) . '</label>';
    echo '<input class="form-control" type="number" min="1" max="4294967295" required name="' . htmlescape($key)
        . '" id="' . htmlescape($key) . '" value="' . htmlescape($values[$key]) . '"></div>';
}
echo '<button class="btn btn-primary" type="submit" name="inspect" value="1">Inspect deployment</button></form>';
if ($error !== null) {
    echo '<div class="alert alert-warning" role="alert">' . htmlescape($error) . '</div>';
}
if ($result !== null) {
    echo '<h3>Inspection result</h3>';
    echo '<p>Origin is not authenticated by this adapter. Candidate counters are unverified. Writes remain disabled.</p>';
    echo '<pre class="border rounded p-3 text-wrap">' . htmlescape(json_encode($result, JSON_THROW_ON_ERROR | JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_INVALID_UTF8_SUBSTITUTE)) . '</pre>';
}
echo '</div></div>';
Html::footer();
