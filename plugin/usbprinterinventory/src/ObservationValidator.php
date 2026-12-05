<?php

declare(strict_types=1);

namespace GlpiPlugin\Usbprinterinventory;

use InvalidArgumentException;
use JsonException;

/** Validate diagnostic reports independently of any client-supplied trust flags. */
final class ObservationValidator
{
    public const MAX_BYTES = 65536;
    private const COUNTERS = ['total_impressions', 'color_impressions', 'monochrome_impressions', 'blank_impressions', 'sheets'];

    private static function require(bool $condition, string $message): void
    {
        if (!$condition) {
            throw new InvalidArgumentException($message);
        }
    }

    private static function boundedString(mixed $value, int $max): bool
    {
        return is_string($value) && strlen($value) <= $max
            && !preg_match('/[\x00-\x1f\x7f]/', $value);
    }

    private static function countValue(mixed $value, int $max): bool
    {
        return is_int($value) && $value >= 0 && $value <= $max;
    }

    public static function validate(string $json, int $receivedAt): array
    {
        self::require(strlen($json) <= self::MAX_BYTES, 'report too large');
        try {
            $root = json_decode($json, false, 16, JSON_THROW_ON_ERROR);
        } catch (JsonException $e) {
            throw new InvalidArgumentException('invalid JSON', 0, $e);
        }
        self::require(is_object($root), 'expected report object');
        self::require(($root->schema_version ?? null) === 1, 'unsupported schema');
        self::require(($root->collection_mode ?? null) === 'live', 'only live observations accepted');
        self::require(($root->glpi_export_allowed ?? null) === false, 'export is disabled');
        self::require(self::boundedString($root->collector_version ?? null, 32)
            && preg_match('/^\d+\.\d+\.\d+$/D', $root->collector_version) === 1, 'invalid collector version');
        self::require(self::boundedString($root->host ?? null, 255) && $root->host !== '', 'invalid host');
        self::require(is_int($root->observed_at_unix ?? null)
            && $root->observed_at_unix > 0
            && $root->observed_at_unix >= $receivedAt - 86400 * 30
            && $root->observed_at_unix <= $receivedAt + 300, 'invalid observation time');
        self::require(self::countValue($root->usb_interfaces ?? null, 65536), 'invalid interface count');
        self::require(self::countValue($root->supported_interfaces ?? null, $root->usb_interfaces), 'invalid supported count');
        self::require(is_array($root->printers ?? null) && count($root->printers) <= 16
            && count($root->printers) <= $root->supported_interfaces, 'invalid printers list');
        self::require(is_array($root->errors ?? null) && count($root->errors) <= 32, 'invalid errors list');
        foreach ($root->errors as $error) {
            self::require(self::boundedString($error, 2048) && $error !== '', 'invalid error');
        }
        $expectedStatus = !$root->errors ? 'ok' : ($root->printers ? 'partial' : 'error');
        self::require(($root->status ?? null) === $expectedStatus, 'inconsistent status');
        if ($expectedStatus === 'ok') {
            self::require(count($root->printers) === $root->supported_interfaces, 'incomplete successful report');
        }
        $printers = [];
        $seen = [];
        foreach ($root->printers as $p) {
            self::require(is_object($p), 'invalid printer');
            self::require(($p->provider ?? null) === 'epson'
                && ($p->hardware_profile ?? null) === '04b8:08d1:mi01'
                && ($p->source ?? null) === 'usb'
                && ($p->raw_format ?? null) === 'st2-paper-36-le32', 'unsupported printer profile');
            self::require(property_exists($p, 'serial') && ($p->serial === null
                || (is_string($p->serial) && preg_match('/^[\x20-\x7e]{1,64}$/D', $p->serial) === 1)), 'invalid serial');
            if ($p->serial !== null) {
                $key = $p->provider . ':' . $p->serial;
                self::require(!isset($seen[$key]), 'duplicate printer serial');
                $seen[$key] = true;
            }
            self::require(is_array($p->raw_counters ?? null)
                && in_array(count($p->raw_counters), [5, 8], true), 'invalid raw counter layout');
            foreach ($p->raw_counters as $counter) {
                self::require($counter === null || self::countValue($counter, 4294967294), 'invalid raw counter');
            }
            self::require(($p->semantics_verified ?? null) === false, 'counter semantics not approved');
            self::require(is_object($p->counters ?? null), 'invalid normalized counters');
            self::require(count(get_object_vars($p->counters)) === count(self::COUNTERS), 'unknown normalized counters');
            foreach (self::COUNTERS as $name) {
                self::require(property_exists($p->counters, $name) && $p->counters->$name === null, 'normalized values prohibited');
            }
            $printers[] = [
                'provider' => 'epson', 'hardware_profile' => $p->hardware_profile,
                'serial' => $p->serial, 'source' => 'usb', 'raw_format' => $p->raw_format,
                'raw_counters' => $p->raw_counters, 'semantics_verified' => false,
                'counters' => array_fill_keys(self::COUNTERS, null),
            ];
        }
        return [
            'schema_version' => 1, 'collector_version' => $root->collector_version,
            'host' => $root->host, 'observed_at_unix' => $root->observed_at_unix,
            'collection_mode' => 'live', 'status' => $expectedStatus,
            'usb_interfaces' => $root->usb_interfaces, 'supported_interfaces' => $root->supported_interfaces,
            'glpi_export_allowed' => false, 'printers' => $printers, 'errors' => $root->errors,
        ];
    }
}
