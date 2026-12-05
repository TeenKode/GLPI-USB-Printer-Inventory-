<?php

declare(strict_types=1);

namespace GlpiPlugin\Usbprinterinventory;

use InvalidArgumentException;
use RuntimeException;

/**
 * Internal persistence service. Caller must resolve and authorize the computer
 * from trusted server-side credentials. The client hostname is never identity.
 * Not exposed as a public HTTP endpoint in this version.
 */
final class ReportStore
{
    public const TABLE = 'glpi_plugin_usbprinterinventory_reports';

    public static function record(string $body, int $authorizedComputerId, int $receivedAt): array
    {
        global $DB;
        if ($authorizedComputerId <= 0) {
            throw new InvalidArgumentException('authorized computer required');
        }
        $report = ObservationValidator::validate($body, $receivedAt);
        $payload = json_encode($report, JSON_THROW_ON_ERROR | JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES);
        $fingerprint = hash('sha256', $authorizedComputerId . ':' . $payload);
        $row = [
            'computers_id' => $authorizedComputerId,
            'fingerprint' => $fingerprint,
            'observed_at_unix' => $report['observed_at_unix'],
            'received_at_unix' => $receivedAt,
            'status' => $report['status'],
            'payload' => $payload,
        ];
        // Unique fingerprint enforces retry idempotency even for concurrent inserts.
        $existing = self::find($fingerprint);
        if ($existing !== null) {
            return ['id' => $existing, 'duplicate' => true];
        }
        try {
            $ok = $DB->insert(self::TABLE, $row);
        } catch (\Throwable $e) {
            $existing = self::find($fingerprint);
            if ($existing !== null) {
                return ['id' => $existing, 'duplicate' => true];
            }
            throw $e;
        }
        if (!$ok) {
            $existing = self::find($fingerprint);
            if ($existing !== null) {
                return ['id' => $existing, 'duplicate' => true];
            }
            throw new RuntimeException('report storage failed');
        }
        $id = self::find($fingerprint);
        if ($id === null) {
            throw new RuntimeException('stored report could not be retrieved');
        }
        return ['id' => $id, 'duplicate' => false];
    }

    private static function find(string $fingerprint): ?int
    {
        global $DB;
        foreach ($DB->request(['SELECT' => ['id'], 'FROM' => self::TABLE,
            'WHERE' => ['fingerprint' => $fingerprint], 'LIMIT' => 1]) as $row) {
            return (int) $row['id'];
        }
        return null;
    }
}
