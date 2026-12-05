<?php

declare(strict_types=1);

function plugin_usbprinterinventory_install(): bool
{
    global $DB;
    $migration = new Migration('0.0.38');
    if (!$DB->tableExists('glpi_plugin_usbprinterinventory_reports')) {
        $sql = "CREATE TABLE IF NOT EXISTS glpi_plugin_usbprinterinventory_reports (
            id INT UNSIGNED NOT NULL AUTO_INCREMENT,
            computers_id INT UNSIGNED NOT NULL,
            fingerprint CHAR(64) CHARACTER SET ascii COLLATE ascii_bin NOT NULL,
            observed_at_unix BIGINT UNSIGNED NOT NULL,
            received_at_unix BIGINT UNSIGNED NOT NULL,
            status VARCHAR(16) NOT NULL,
            payload MEDIUMTEXT NOT NULL,
            PRIMARY KEY (id),
            UNIQUE KEY fingerprint (fingerprint),
            KEY computer_observation (computers_id, observed_at_unix)
        ) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci ROW_FORMAT=DYNAMIC";
        $DB->doQuery($sql, $DB->error());
    }
    $migration->executeMigration();
    return $DB->tableExists('glpi_plugin_usbprinterinventory_reports');
}

function plugin_usbprinterinventory_uninstall(): bool
{
    global $DB;
    if ($DB->tableExists('glpi_plugin_usbprinterinventory_reports')) {
        $DB->doQuery('DROP TABLE glpi_plugin_usbprinterinventory_reports', $DB->error());
    }
    return !$DB->tableExists('glpi_plugin_usbprinterinventory_reports');
}
