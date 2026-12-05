<?php

declare(strict_types=1);

namespace GlpiPlugin\Usbprinterinventory;

use InvalidArgumentException;

/** Diagnostic-only contract for collector 0.0.35 managed native previews. */
final class PreviewValidator
{
    private static function require(bool $ok, string $reason): void
    {
        if (!$ok) {
            throw new InvalidArgumentException($reason);
        }
    }

    public static function validate(string $body, int $now): array
    {
        self::require(strlen($body) <= 65536, 'preview too large');
        $root = json_decode($body, false, 16, JSON_THROW_ON_ERROR);
        self::require(is_object($root), 'preview object required');
        self::require(($root->schema_version ?? null) === 1
            && ($root->collector_version ?? null) === '0.0.35'
            && ($root->collection_mode ?? null) === 'glpi_native_preview'
            && ($root->status ?? null) === 'ok'
            && ($root->glpi_export_allowed ?? null) === false, 'unsupported or failed preview');
        self::require(is_int($root->observed_at_unix ?? null)
            && $root->observed_at_unix >= $now - 86400
            && $root->observed_at_unix <= $now + 300, 'stale or future preview');
        self::require(($root->errors ?? null) === []
            && is_array($root->printers ?? null)
            && count($root->printers) <= 16
            && ($root->supported_interfaces ?? null) === count($root->printers)
            && is_int($root->usb_interfaces ?? null)
            && $root->usb_interfaces >= count($root->printers)
            && $root->usb_interfaces <= 16, 'inconsistent preview counts');
        $result = [];
        $seen = [];
        foreach ($root->printers as $p) {
            self::require(is_object($p)
                && ($p->preview_only ?? null) === true
                && ($p->glpi_export_allowed ?? null) === false
                && ($p->absolute_total_verified ?? null) === false
                && ($p->copy_semantics_verified ?? null) === false, 'preview flags invalid');
            $usb = $p->usb_identity ?? null;
            self::require(is_object($usb), 'USB identity required');
            foreach (['hardware_serial' => 64, 'inventory_serial' => 128] as $field => $max) {
                self::require(is_string($usb->$field ?? null)
                    && strlen($usb->$field) >= 4 && strlen($usb->$field) <= $max
                    && preg_match('/^[A-Za-z0-9_.-]+$/D', $usb->$field) === 1, 'invalid serial');
            }
            self::require(is_string($usb->container_id ?? null)
                && preg_match('/^\{[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}\}$/iD', $usb->container_id) === 1
                && strtolower($usb->container_id) !== '{00000000-0000-0000-0000-000000000000}'
                && is_string($usb->port ?? null)
                && preg_match('/^USB[0-9]{1,10}$/iD', $usb->port) === 1, 'invalid USB association');
            $inv = $p->proposed_inventory ?? null;
            self::require(is_object($inv) && ($inv->itemtype ?? null) === 'Printer'
                && ($inv->partial ?? null) === true && ($inv->action ?? null) === 'inventory'
                && ($inv->deviceid ?? null) === 'USBPI-PREVIEW-EPSON-L364-' . $usb->inventory_serial,
                'invalid proposed inventory');
            $device = $inv->content->network_device ?? null;
            self::require(is_object($device) && ($device->type ?? null) === 'Printer'
                && ($device->serial ?? null) === $usb->inventory_serial
                && ($device->manufacturer ?? null) === 'EPSON'
                && ($device->model ?? null) === 'L364 Series'
                && ($device->name ?? null) === 'EPSON L364 Series', 'identity mismatch');
            $counters = $inv->content->pagecounters ?? null;
            self::require(is_object($counters) && count(get_object_vars($counters)) === 3, 'invalid candidate counters');
            foreach (['total', 'black', 'color'] as $field) {
                self::require(is_int($counters->$field ?? null) && $counters->$field >= 0
                    && $counters->$field <= 2147483647, 'candidate outside GLPI signed INT range');
            }
            self::require($counters->total === $counters->black + $counters->color, 'candidate total mismatch');
            $key = strtolower($usb->inventory_serial);
            self::require(!isset($seen[$key]), 'duplicate preview serial');
            $seen[$key] = true;
            $result[] = [
                'inventory_serial' => $usb->inventory_serial,
                'hardware_serial' => $usb->hardware_serial,
                'container_id' => $usb->container_id,
                'port' => $usb->port,
                'candidates' => ['total_pages' => $counters->total, 'bw_pages' => $counters->black, 'color_pages' => $counters->color],
            ];
        }
        return $result;
    }
}
