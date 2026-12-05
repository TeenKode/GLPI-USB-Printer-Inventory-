<?php

declare(strict_types=1);

namespace GlpiPlugin\Usbprinterinventory;

use InvalidArgumentException;

/** Read-only: never creates, moves, updates or connects any asset. */
final class AssetMatcher
{
    private static function rows(array $query): array
    {
        global $DB;
        return iterator_to_array((function () use ($DB, $query) {
            foreach ($DB->request($query) as $row) {
                yield $row;
            }
        })(), false);
    }

    private static function reject(string $reason): array
    {
        return ['status' => 'blocked', 'reason' => $reason, 'printer_id' => null, 'write_allowed' => false];
    }

    public static function matchPreview(string $body, int $authorizedComputerId, int $now): array
    {
        if ($authorizedComputerId <= 0) {
            throw new InvalidArgumentException('trusted server-side computer ID required');
        }
        $observations = PreviewValidator::validate($body, $now);
        $computers = self::rows(['FROM' => 'glpi_computers', 'WHERE' => ['id' => $authorizedComputerId], 'LIMIT' => 2]);
        $computer = $computers[0] ?? null;
        if (count($computers) !== 1 || (int)$computer['is_deleted'] !== 0 || (int)$computer['is_template'] !== 0) {
            throw new InvalidArgumentException('computer not active');
        }
        $result = [];
        foreach ($observations as $observation) {
            $result[] = ['inventory_serial' => $observation['inventory_serial']]
                + self::matchOne($observation, $computer);
        }
        return ['mode' => 'read_only', 'write_allowed' => false, 'results' => $result];
    }

    private static function matchOne(array $observation, array $computer): array
    {
        // Do not scope the first lookup by entity; duplicates in other entities
        // or trash must block rather than silently choosing the first record.
        $printers = self::rows(['FROM' => 'glpi_printers', 'WHERE' => [
            'serial' => $observation['inventory_serial'], 'is_template' => 0,
        ], 'LIMIT' => 2]);
        if (count($printers) !== 1) {
            return self::reject(count($printers) === 0 ? 'serial_not_found' : 'duplicate_serial');
        }
        $p = $printers[0];
        if ((string)$p['serial'] !== $observation['inventory_serial']) {
            return self::reject('serial_not_exact');
        }
        if ((int)$p['is_deleted'] !== 0 || (int)$p['is_template'] !== 0) {
            return self::reject('printer_not_active');
        }
        if ((int)$p['entities_id'] !== (int)$computer['entities_id']) {
            return self::reject('entity_mismatch');
        }
        if ((int)$p['have_usb'] !== 1 || (int)$p['have_ethernet'] !== 0 || (int)$p['have_wifi'] !== 0) {
            return self::reject('not_exclusive_usb');
        }
        // Model and manufacturer are unset on some normally inventoried USB
        // cards. Accept exact known queue name only when model is unset.
        if ((int)$p['manufacturers_id'] > 0) {
            $m = self::rows(['FROM' => 'glpi_manufacturers', 'WHERE' => ['id' => (int)$p['manufacturers_id']], 'LIMIT' => 2]);
            if (count($m) !== 1 || !in_array(strtolower(trim((string)$m[0]['name'])), ['epson', 'seiko epson', 'seiko epson corporation'], true)) {
                return self::reject('manufacturer_mismatch');
            }
        }
        if ((int)$p['printermodels_id'] > 0) {
            $m = self::rows(['FROM' => 'glpi_printermodels', 'WHERE' => ['id' => (int)$p['printermodels_id']], 'LIMIT' => 2]);
            if (count($m) !== 1 || !in_array(strtolower(trim((string)$m[0]['name'])), ['l364', 'l364 series', 'epson l364 series', 'epson l364'], true)) {
                return self::reject('model_mismatch');
            }
        } elseif (strcasecmp(trim((string)$p['name']), 'EPSON L364 Series') !== 0) {
            return self::reject('model_unconfirmed');
        }
        $links = self::rows(['FROM' => 'glpi_assets_assets_peripheralassets', 'WHERE' => [
            'itemtype_peripheral' => 'Printer', 'items_id_peripheral' => (int)$p['id'], 'is_deleted' => 0,
        ], 'LIMIT' => 2]);
        if (count($links) !== 1 || $links[0]['itemtype_asset'] !== 'Computer'
            || (int)$links[0]['items_id_asset'] !== (int)$computer['id']
            || (int)$links[0]['is_dynamic'] !== 1) {
            return self::reject('computer_link_not_unique_or_dynamic');
        }
        return [
            'status' => 'matched', 'reason' => 'identity_confirmed', 'printer_id' => (int)$p['id'],
            'candidates' => $observation['candidates'], 'write_allowed' => false,
            'absolute_total_verified' => false,
        ];
    }
}
