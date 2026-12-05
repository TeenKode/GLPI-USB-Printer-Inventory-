# GLPI-managed USB printer inventory

GLPI 12 and the installed GLPI Agent are the sole production management plane. No Windows service, local scheduled task, self-update, separate web console, database, driver replacement or Internet download on clients.

## First pilot — dry run only

Download the release `glpi-deploy-dry-run.zip` and verify `GLPI-DEPLOY-SHA256.txt`, then extract and verify the four executable hashes in `SHA256SUMS.txt`. Create a GLPI Inventory Deploy package for one test computer, attach the four EXEs and `run-managed.cmd` as package files (not an assumed native GLPI package export format). Set the command action to `cmd.exe /d /c run-managed.cmd` using the actual working directory/file path provided by Deploy. The CMD wrapper selects Windows 7 SP1 (build 7601) or Windows 10/11 (client build >=10240), native x86/x64 even under a 32-bit agent, and returns the collector's exit code. It does not install or download anything. Verify the unpacked-file execution behavior on the installed plugin. Windows 7 runtime is still unverified. Run as the existing agent account, not as a logged-in user. Configure a single test assignment and execution window in GLPI. Keep printer queues idle.

The command enumerates present USBPRINT interfaces, identifies each on an exclusively opened overlapped handle, and only sends D4/BDC requests when VID/PID/MI, manufacturer, exact L364 Series model and advertised capabilities agree. Other devices are identity-only. It stops on the first failure, reports bounded JSON to stdout, returns nonzero on error, and never contacts GLPI or downloads files. The output includes raw counters and serial on successful L364 collection, not approved production metrics. Verify whether the installed Deploy version retains stdout; if not, use its supported result/file retrieval facilities, not a custom server.

## Acceptance sequence

1. Confirm the real L364 identity and successful managed ST2 exchange from the actual GLPI Agent execution context.
2. Confirm Deploy can execute a second time on the same target under the desired schedule and that disabling the GLPI task stops execution. Do not assume package repeat semantics. If recurrence cannot be supported, investigate upstream Agent inventory extension points rather than creating independent schedules without approval.
3. Prepare a native Printer inventory preview (no automatic send) using only physically supported counters; distinguish confirmed deltas from unverified absolute totals and copy semantics. Match a single existing GLPI printer by trusted serial, manufacturer/model and entity; ensure USB/Ethernet locks and computer links stay intact.
4. In a test instance or restored copy, use the existing GLPI Injector and an isolated, stable per-printer identity. Verify missing metrics do not overwrite history or unrelated fields. Check actual daily PrinterLog entries, agent ownership, duplicate prevention and coexistence with standard inventory.
5. Only then enable a centrally assigned pilot send action. Use the same GLPI target and credential policy as the existing deployment, without a second persistent configuration system. Do not assume Injector inherits agent authentication or TLS settings. No production submission is enabled in 0.0.28.

Pantum remains P0 alongside Epson and HP. Extend the provider dispatcher only with capability and model evidence; unknown devices are not silently treated as supported. MeshCentral is a development diagnostic tool, not a production control plane.

## Native inventory preview (0.0.30)

On the single L364 pilot, run the selected executable with `--preview-glpi` instead of `--managed-collect`. This is an explicit read-only diagnostic. It uses the same exact model and capability gate, checks serial and candidate arithmetic, and emits a wrapped proposed Printer inventory containing only total/black/color candidates. The wrapper deliberately is not an injector input; `preview_only=true`, `glpi_export_allowed=false`, absolute total and copy semantics unverified. The preview deviceid is not approved for production use. Do not upload the preview or extract and submit its nested inventory. No new configuration, service, or local schedule. The default Deploy launcher continues to run the original dry-run.

## Operator Deploy transport test — 2026-12-05

On the installed GLPI 12 / GLPI Inventory instance, Agent 1.21 with Deploy 3.8 successfully retrieved a prepared command job after a forced foreground Deploy contact. The agent executed the test echo command in its package workdir, captured stdout, sent output through setStatus, reported processing success and completed with exit 0. This establishes command execution and feedback, not service-context execution of the Rust EXE or automatic recurrence. Server contact response indicated expiration/prolog frequency 4; operator reports taskscheduler and wakeupAgents configured for CLI every minute. Automatic re-preparation and ordinary service pickup remain pending. No internal addresses, host identifiers or agent IDs are published. CI 47511203250 passed for 0.0.30 including archive publication.

## Managed discovery and preview validation (0.0.31)

The managed report adds `identity_only`, a separate array with manufacturer, model and advertised command set for successfully identified but unsupported devices. These records do not increment `supported_interfaces`, contain no measured counters and cannot be sent as inventory. Collection still stops on the first transport or identity failure. This makes centrally returned Deploy diagnostics useful for Pantum and other model research. `--parse-st2-preview FILE` is an offline fixture-only diagnostic, not a live measurement. CI independently parses the generated preview and validates its proposed native payload against the pinned upstream GLPI inventory schema. No automatic Injector invocation or production export is enabled; existing GLPI asset matching and absolute counter semantics remain pilot gates.
