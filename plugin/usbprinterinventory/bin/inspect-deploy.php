<?php

declare(strict_types=1);

// CLI only; no access to this diagnostic via the web server.
if (PHP_SAPI !== 'cli') {
    http_response_code(404);
    exit(1);
}
if ($argc !== 5) {
    fwrite(STDERR, "Usage: php inspect-deploy.php GLPI_ROOT JOB_ID PACKAGE_ID COMPUTER_ID\n");
    exit(2);
}
try {
    $root = realpath($argv[1]);
    if ($root === false || !is_file($root . '/vendor/autoload.php')
        || !is_file($root . '/src/Glpi/Application/ResourcesChecker.php')) {
        throw new RuntimeException('invalid GLPI root');
    }
    $ids = [];
    foreach (array_slice($argv, 2) as $id) {
        if (preg_match('/^[1-9][0-9]{0,9}$/D', $id) !== 1 || (int)$id > 4294967295) {
            throw new InvalidArgumentException('invalid numeric ID');
        }
        $ids[] = (int)$id;
    }
    chdir($root);
    require_once $root . '/src/Glpi/Application/ResourcesChecker.php';
    (new \Glpi\Application\ResourcesChecker($root))->checkResources();
    require_once $root . '/vendor/autoload.php';
    (new \Glpi\Kernel\Kernel())->boot();
    if (!defined('GLPI_VERSION') || !str_starts_with(GLPI_VERSION, '12.0.') || !($DB instanceof DBmysql)) {
        throw new RuntimeException('GLPI 12.0 database required');
    }
    require_once __DIR__ . '/../src/PreviewValidator.php';
    require_once __DIR__ . '/../src/AssetMatcher.php';
    require_once __DIR__ . '/../src/DeployInspector.php';
    $result = \GlpiPlugin\Usbprinterinventory\DeployInspector::inspectLatest($ids[0], $ids[1], $ids[2], time());
    echo json_encode($result, JSON_THROW_ON_ERROR | JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES) . PHP_EOL;
} catch (Throwable $e) {
    fwrite(STDERR, 'INSPECTION_FAILED: ' . $e->getMessage() . PHP_EOL);
    exit(1);
}
