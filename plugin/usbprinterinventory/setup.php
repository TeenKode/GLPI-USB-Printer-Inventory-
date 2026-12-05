<?php

declare(strict_types=1);

function plugin_init_usbprinterinventory(): void
{
    global $PLUGIN_HOOKS;
    $PLUGIN_HOOKS['csrf_compliant']['usbprinterinventory'] = true;
    $PLUGIN_HOOKS['config_page']['usbprinterinventory'] = 'front/config.php';
}

function plugin_version_usbprinterinventory(): array
{
    return [
        'name' => 'USB Printer Inventory',
        'version' => '0.0.38',
        'author' => 'TeenKode',
        'license' => 'GPLv2+',
        'homepage' => 'https://github.com/TeenKode/GLPI-USB-Printer-Inventory-',
        'requirements' => [
            'glpi' => ['min' => '12.0.0', 'max' => '12.0.99'],
        ],
    ];
}

function plugin_usbprinterinventory_check_prerequisites(): bool
{
    return defined('GLPI_VERSION') && version_compare(GLPI_VERSION, '12.0.0', '>=')
        && version_compare(GLPI_VERSION, '12.0.99', '<') && PHP_INT_SIZE >= 8;
}

function plugin_usbprinterinventory_check_config(bool $verbose = false): bool
{
    return true;
}
