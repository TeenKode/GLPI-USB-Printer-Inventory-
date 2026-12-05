<?php

declare(strict_types=1);

namespace GlpiPlugin\Usbprinterinventory;

use InvalidArgumentException;
use RuntimeException;

/**
 * Operator-scoped diagnostic adapter, not an authentication boundary.
 * GLPI Inventory job/log metadata is not proof of authenticated agent origin.
 * No persistence, no metrics writes, no public endpoint.
 */
final class DeployInspector
{
    private const PREFIX = 'glpi_plugin_glpiinventory_';

    private static function rows(array $query): array
    {
        global $DB;
        $rows = [];
        foreach ($DB->request($query) as $row) {
            $rows[] = $row;
        }
        return $rows;
    }

    private static function one(string $table, array $where): array
    {
        $rows = self::rows(['FROM' => $table, 'WHERE' => $where, 'LIMIT' => 2]);
        if (count($rows) !== 1) {
            throw new RuntimeException('missing or ambiguous ' . $table . ' record');
        }
        return $rows[0];
    }

    public static function inspectLatest(int $jobId, int $packageId, int $computerId, int $now): array
    {
        if (min($jobId, $packageId, $computerId) <= 0) {
            throw new InvalidArgumentException('explicit positive job, package and computer IDs required');
        }
        $job = self::one(self::PREFIX . 'taskjobs', ['id' => $jobId]);
        if ($job['method'] !== 'deployinstall') {
            throw new RuntimeException('job is not package deployment');
        }
        self::one(self::PREFIX . 'deploypackages', ['id' => $packageId]);
        // The operator chooses the computer; report.host is never authority.
        $agent = self::one('glpi_agents', ['itemtype' => 'Computer', 'items_id' => $computerId]);
        $runs = self::rows(['FROM' => self::PREFIX . 'taskjobstates', 'WHERE' => [
            'plugin_glpiinventory_taskjobs_id' => $jobId, 'agents_id' => (int)$agent['id'],
            'itemtype' => 'PluginGlpiinventoryDeployPackage', 'items_id' => $packageId,
        ], 'ORDER' => ['id DESC'], 'LIMIT' => 1]);
        if (count($runs) !== 1 || (int)$runs[0]['state'] !== 3) {
            throw new RuntimeException('latest matching deployment has not finished successfully');
        }
        $run = $runs[0];
        $logs = self::rows(['FROM' => self::PREFIX . 'taskjoblogs', 'WHERE' => [
            'plugin_glpiinventory_taskjobstates_id' => (int)$run['id'],
        ], 'ORDER' => ['id ASC'], 'LIMIT' => 257]);
        $body = self::extractPreview($logs, $packageId);
        $match = AssetMatcher::matchPreview($body, $computerId, $now);
        return [
            'mode' => 'read_only_deploy_inspection',
            'job_id' => $jobId, 'package_id' => $packageId,
            'computer_id' => $computerId, 'agent_id' => (int)$agent['id'],
            'run_id' => (int)$run['id'],
            'agent_origin_authenticated' => false, 'write_allowed' => false,
            'match' => $match,
        ];
    }

    /** Extract exactly one preview line from a completed, non-skipped run. */
    public static function extractPreview(array $logs, int $packageId): string
    {
        if (!$logs || count($logs) > 256) {
            throw new RuntimeException('missing or excessive job logs');
        }
        $body = null;
        $finished = false;
        $lastId = 0;
        foreach ($logs as $log) {
            if ((int)$log['id'] <= $lastId) {
                throw new RuntimeException('inconsistent job log');
            }
            // GLPI Inventory 1.7.0 inserts a single unbound, empty PREPARED
            // marker at the beginning of a run. It is not agent output.
            $prepared = $lastId === 0
                && (int)$log['state'] === 7
                && (int)$log['items_id'] === 0
                && $log['itemtype'] === null
                && $log['comment'] === '';
            $lastId = (int)$log['id'];
            if ($prepared) {
                continue;
            }
            if ((int)$log['items_id'] !== $packageId
                || $log['itemtype'] !== 'PluginGlpiinventoryDeployPackage') {
                throw new RuntimeException('inconsistent job log');
            }
            $comment = (string)$log['comment'];
            $state = (int)$log['state'];
            if ($state === 4 || $finished) {
                throw new RuntimeException('failed or inconsistent job completion');
            }
            if ($state === 2) {
                if ($comment !== 'job successfully completed' || $body === null) {
                    throw new RuntimeException('no successful preview completion');
                }
                $finished = true;
                continue;
            }
            // GLPI prefixes the action message with its translated step
            // label (Actions/Действия/etc.). Never decode arbitrary HTML.
            if ($state === 6 && preg_match('/^[^:\r\n]{1,120}:action #1: (\{[^\r\n]*\})$/uD', $comment, $m) === 1) {
                if ($body !== null || strlen($m[1]) > 65536) {
                    throw new RuntimeException('multiple or oversized preview records');
                }
                $body = $m[1];
            }
        }
        if (!$finished || $body === null) {
            throw new RuntimeException('no complete preview in deployment logs');
        }
        return $body;
    }
}
