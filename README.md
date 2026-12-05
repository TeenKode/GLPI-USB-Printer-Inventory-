# GLPI USB Printer Inventory

Read-only collection of hardware printer counters from Windows USB devices for GLPI 12. First target: Epson L364 (VID 04B8, PID 08D1). Brother follows once test hardware is available.

## Current status — 0.0.17 D4 prefix replay diagnostic

USB detection confirmed on physical L364. Original Bidi test returned invalid argument because access was set to 8 rather than BIDI_ACCESS_USER (2). Corrected probe reports separate bind and query HRESULTs. Physical L364 test: bind and EnumSchema succeed with the HTTP namespace; seven identity properties exposed, no advertised counter. v0.0.3 enumerates native USBPRINT paths and tests opening only matching L364 paths while no queued jobs exist, with immediate close and no protocol I/O. Hardware counters not yet verified. No GLPI writes are implemented.

## Roadmap

1. Verify Bidi schema on L364; if counters are unavailable, evaluate read-only Epson D4 via native Windows USBPRINT, without replacing drivers.
2. Verify hardware counter semantics against the printer's own report, including printing/copying where possible. Distinguish fed sheets from impressions and use null for unavailable fields.
3. Define a vendor-neutral provider interface and normalized inventory format; implement Epson, then Brother, then additional vendors. Target Windows 7/10/11 x86/x64; validate separately.
4. Build a self-contained collector with bounded timeouts, idle checks, diagnostics and no device configuration or reset operations.
5. Integrate with GLPI 12 using supported inventory/model interfaces; verify identity matching, counter units, daily history and duplicate prevention before writing PrinterLog data.
6. Add tests and deployment via MeshCentral/GPO/GLPI Agent Deploy.

## Diagnostics

Run `scripts/Epson-USB-Probe.ps1` in Windows PowerShell. For MeshCentral paste the script as a single statement block, accumulating output before printing. No additional packages required for this probe. No print jobs or EEPROM writes. Do not infer counters from queue statistics. Do not claim support before physical verification.

References: https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/bidispl/nf-bidispl-ibidispl2-binddevice ; https://docs.rs/crate/winapi/latest/source/src/um/winspool.rs ; https://github.com/Ircama/epson_print_conf

### Deployment target

Native self-contained Windows x86/x64 executable, no external runtimes, additional drivers or services. Deploy via GLPI Inventory Deploy; scheduled task under SYSTEM with install/update/uninstall and version detection. Windows 7 compatibility is a test target, not verified. Fail closed on busy devices and ambiguous mapping. Never send raw commands to the print spooler. USB I/O must have deadlines and cancellation before protocol reads are enabled.

Physical v0.0.3 result: one USBPRINT interface on MI_01, no active print jobs, exclusive read/write open succeeded. v0.0.4 adds experimental EJL/D4 Init, EPSON-CTRL service lookup, D4 Exit and a 25-second process watchdog. No hardware counter reads yet. Test on idle printer only; validate normal printing after diagnostic. Source protocol references: https://github.com/abrasive/epson-reversing/blob/master/dirty4.py and https://github.com/RxNaison/Epson-Waste-Reset/issues/55 .

Physical v0.0.4 result: EJL acknowledgement, D4 Init, GetSocketID (02 with echoed EPSON-CTRL name), and Exit succeeded. Probe rejected valid extended socket reply. v0.0.5 accepts it and attempts OpenChannel, credit negotiation, read-only st status query, raw ST2 TLV decoding, CloseChannel and Exit. Paper count field 0x36 is not interpreted as a validated lifetime counter. No physical v0.0.5 verification yet.

Physical v0.0.5 acceptance: full D4 OpenChannel, credit, ST2 read, CloseChannel and Exit successful, exit code 0. ST2 includes paper-count tag 0x36 (32 bytes), serial tag 0x40, ink tag 0x0f. v0.0.6 displays eight candidate little-endian uint32 slots; all-ones treated as unavailable. Baseline slots: unavailable, unavailable, 44962, 21429, 310, unavailable, 525, 0. Semantics and units require controlled printing/copying and comparison with vendor driver counters; no GLPI writes until verified. Avoid publishing unique serial number or machine name in fixtures.

Physical v0.0.6 ST2 baseline repeated unchanged. Physical v0.0.7 EEPROM read at 0x0018 succeeded, returned 0x9C and clean channel/exit. v0.0.8 experimentally scans 512 addresses in L364 profile, read-only, verifies echoed address for each response, limits duration and emits candidate numeric matches only. No actual counter semantics have been confirmed by this scan yet. Sources: https://github.com/0TvvT0/epson-waste-ink-reset/blob/main/vendor/reinkpy/epson.toml and https://github.com/abrasive/epson-reversing/blob/master/dirty4.py .

Physical v0.0.8: all 512 EEPROM reads verified, clean exit. Exact LE matches: 0x0198=525 (ST2 slot 6), 0x019C=21429 (slot 3), 0x01A4=310 (slot 4); no exact match for slot 2 (44962). v0.0.9 reads only 0x0190–0x01AF to inspect nearby fields including 0x01A0. Independent L380 research also identifies 0x019C/0x01A0/0x01A4 as ST2-correlated fields, but model and semantic differences remain possible: https://github.com/DonobanR/epson-l380-waste-reset/blob/main/docs/eeprom-map.md . No counter labels or GLPI writes are accepted yet.

Physical v0.0.9: targeted 32-byte read succeeded, clean exit. EEPROM LE32: 0190=0, 0194=0, 0198=525, 019C=21429, 01A0=44437, 01A4=310, 01A8=256, 01AC=0. Observed ST2 slot 2 equals EEPROM 01A0 + 0198 (44962); this relationship is a hypothesis until repeated with changed counters. Epson ET-4500 programming manual §7.11 documents the first five ST2 paper-count fields as sheets, faces, color faces, monochrome faces, blank faces; L364 extended 32-byte layout is not independently documented. v0.0.10 shows these provisional labels and candidate sums 66391 (nonblank faces) and 66701 (all faces), never exports to GLPI. Further controlled or naturally observed print increments and/or driver counter comparison needed before acceptance. Source: https://www.manualslib.com/manual/1600069/Epson-Et-4500.html . Production should prefer one ST2 read over full EEPROM scans.

Physical v0.0.10: ST2 collection repeated successfully, same values and clean exit. Counter meanings are still provisional; no controlled changes observed. v0.0.11 introduces C++17 ST2 parsing with bounds checks, duplicate detection, null sentinel handling, anonymized physical counter fixture and malformed-input tests. CI matrix covers Linux and Windows Win32/x64. The native target is a parser test executable only, not a deployable collector. Windows 7 compatibility and native USB transport are still pending. Build with `cmake -S collector -B build`, `cmake --build build --config Release`, and `ctest --test-dir build -C Release --output-on-failure`.

### Rust migration (0.0.12)

The active collector is now a dependency-free Rust 2021 crate. ST2 parsing and regression cases have been ported; D4 framing and control replies have pure unit tests based on the physical trace. The CLI only supports --version and offline --parse-st2 FILE. It does not yet perform USB I/O or transmit to GLPI. The C++ implementation remains historical reference only; its CI passed at a35b8d5. Active CI now builds/tests stable Rust on Linux and Windows x86/x64, plus Rust 1.77.2 on Windows x86/x64 as a provisional legacy compatibility profile. Static MSVC CRT is requested. Rust 1.78 changed standard Windows targets to Windows 10; 1.77.2 is a transitional legacy compiler, not a maintained security branch. Actual Windows 7 SP1 tests, import audits and evaluation of modern Tier 3 win7 targets are required before claiming Windows 7 support. See https://blog.rust-lang.org/2024/02/26/Windows-7/ and https://doc.rust-lang.org/rustc/platform-support/win7-windows-msvc.html. Do not deploy the parser-only binary. Next: bounded native USB transport, provider discovery, hardware validation, GLPI plugin, versioned Deploy packages.

Build from collector/: `cargo test --locked`, `cargo build --release --locked`.

### Native USB diagnostic (0.0.13)

Rust CI for v0.0.12 passed all five jobs (run 47494358110). v0.0.13 ports the read-only Epson D4 ST2 exchange, fragmented-read framing, cleanup and regression trace. Windows uses the existing USBPRINT interface with exclusive read/write access; local print queues must be empty. Use `usb-printer-collector.exe --probe-epson '<USBPRINT path from v0.0.3>'` on an idle L364 only. No auto-discovery yet. The public command supervises a child process with a 25-second watchdog; the internal worker is not a supported CLI. If interrupted, verify normal printing. No EEPROM or print configuration writes. Raw ST2 slots are reported; semantic verification and GLPI export remain disabled. CI uploads diagnostic binaries, not production deployment packages. Actual native hardware test and Windows 7 runtime validation are pending. Next: automatic discovery, confirmed counter semantics, GLPI ingestion and Deploy integration.

### Automatic USB discovery (0.0.14)

v0.0.13 CI passed all matrix jobs (run 47494762681). Native physical USB testing remains pending. v0.0.14 enumerates present USBPRINT interfaces through cfgmgr32, with bounded allocation, buffer retry and MULTI_SZ regression tests. `--list-usb` only lists devices; `--probe-auto` probes matching Epson VID 04B8/PID 08D1/MI_01 interfaces sequentially, accumulating output and stopping on the first failed exchange. VID/PID identifies a hardware family rather than a unique retail model; only L364 has been tested through the earlier PowerShell prototype. Manual paths must also match a present interface. No unsupported vendor is contacted. CLI remains diagnostic only: no GLPI export, installation or scheduling. The Windows CI runs discovery smoke tests and publishes diagnostic binaries. No additional runtime is required by design; actual Windows 7 execution remains unverified. Check normal printing after an interrupted diagnostic. CI cancels obsolete builds on the same ref.

### Diagnostic candidate (0.0.15)

v0.0.14 CI failed on four Windows targets due to a missing zero byte in the USBPRINT GUID (seven instead of eight bytes in Data4). Corrected GUID and added a regression test for its exact textual representation and ABI size. Linux tests passed in v0.0.14. The diagnostic release job is gated on all matrix jobs passing, a push to main and an explicit [diagnostic-release] commit marker. It publishes four standalone Windows EXEs and SHA256SUMS.txt to a commit-specific prerelease, without marking it stable. This is not a GLPI deployment package. Test --version, --list-usb, then --probe-auto on an idle L364 and verify normal printing afterwards; report raw output and do not write counters to GLPI until meanings are independently verified. Windows 7 runtime support is not yet confirmed.

### Release naming and physical diagnostic launcher

v0.0.15 CI and prerelease publication succeeded (run 47495242204, tag diagnostic-v0.0.15-86392c5). Future releases MUST label binary filenames by Windows family and bitness: `collector-windows7-x86.exe`, `collector-windows7-x64.exe`, `collector-windows10-11-x86.exe`, `collector-windows10-11-x64.exe`. State Windows 7 SP1 runtime validation explicitly; do not imply support from a compiler-only test. The old v0.0.15 filenames are retained for reproducibility. `scripts/Run-Native-Diagnostic.ps1` selects the appropriate release asset by Windows version and native CPU architecture, verifies the release SHA256 checksum, then runs --version, --list-usb and --probe-auto, buffering all output and cleaning temporary files. The checksum detects corruption, not an independently signed publisher identity. Run only on an idle test printer. No installation or GLPI upload. Launcher and native hardware exchange still require physical acceptance.

### Physical Windows 11 diagnostic (0.0.16)

v0.0.15 launcher v2 passed checksum, version and USB enumeration on Windows 11 x64 with one matching Epson L364. Native exchange failed with an unlocalized empty USB read; physical counter collection is not accepted yet. v0.0.16 uses explicit synchronous CreateFileW/ReadFile/WriteFile with the same flags as the successful C# prototype, RAII handle ownership, bounded raw TX/RX logging, stage-specific errors, and up to three consecutive zero-length read attempts without retransmitting commands. Parent drains worker output concurrently. Test case checks EJL empty-read failure without additional sends. New prerelease uses OS/bitness filenames. Do not deploy or export to GLPI until hardware acceptance. If prior exchange interrupted, verify normal printing before retrying. No EEPROM writes.

### D4 incomplete-prefix replay (0.0.17)

v0.0.16 CI and diagnostic publication passed (run 47495989037). Physical Windows 11 x64 test confirmed exclusive native USB opening and EJL ACK. The D4 Init response arrived as two reads: 00-00-00-09-01-00-80-00, followed by 00-00-00-09-01-00-80-00-10. The previous stream parser incorrectly concatenated them, interpreting the first byte of the replay as revision and leaving stale bytes before the Exit acknowledgement. v0.0.17 recognizes an incomplete frame with a header when a subsequent read starts with the identical prefix and contains the complete declared frame. It replaces the prefix, logs D4_RX_PREFIX_REPLAY, and preserves normal fragmentation/coalescing. The regression test preserves read boundaries and verifies both replay and ordinary continuation through complete ST2 collection and cleanup without additional writes. Physical native ST2 collection remains pending; counter semantics and GLPI export remain disabled. Do not attempt a new probe until normal printer operation is confirmed after an interrupted session.
