# Launcher v2: .NET 4.5+ required for asynchronous pipe reads.
# Diagnostic only; no installation, task creation or GLPI transmission.
param([string]$ReleaseTag = 'diagnostic-v0.0.15-86392c5', [switch]$CollectJson, [switch]$IdentifyOnly, [switch]$Overlapped, [switch]$FleetIdentity, [switch]$PjlSingle, [switch]$VendorSingle, [switch]$HpEws)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$report = New-Object 'System.Collections.Generic.List[string]'
$temp = $null
$code = 1
try {
    if ($ReleaseTag -notmatch '^diagnostic-v[0-9]+\.[0-9]+\.[0-9]+-[a-f0-9]{7}$') { throw 'Invalid diagnostic release tag' }
    $os = Get-WmiObject Win32_OperatingSystem -ErrorAction Stop
    $v = [version]$os.Version
    if (($v.Major -eq 6) -and ($v.Minor -eq 1)) {
        if ([int]$os.ServicePackMajorVersion -lt 1) { throw 'Windows 7 SP1 required' }
        $family = 'windows7'
        $toolchain = '1.77.2'
    } elseif ($v.Major -eq 10) {
        $family = 'windows10-11'
        $toolchain = 'stable'
    } else { throw ('Unsupported Windows version: ' + $v) }
    $cpu = $env:PROCESSOR_ARCHITECTURE
    if ($env:PROCESSOR_ARCHITEW6432) { $cpu = $env:PROCESSOR_ARCHITEW6432 }
    if ($cpu -eq 'AMD64') { $arch = 'x64'; $target = 'x86_64' }
    elseif ($cpu -eq 'x86') { $arch = 'x86'; $target = 'i686' }
    else { throw ('Unsupported CPU: ' + $cpu) }
    $name = 'collector-' + $family + '-' + $arch + '.exe'
    if ($ReleaseTag -eq 'diagnostic-v0.0.15-86392c5') { $name = 'collector-' + $toolchain + '-' + $target + '.exe' }
    $report.Add('=== NATIVE EPSON DIAGNOSTIC (launcher v2) ===')
    $report.Add('COMPUTER=' + $env:COMPUTERNAME)
    $report.Add('WINDOWS=' + $os.Caption + ' ' + $v)
    $report.Add('ARCH=' + $arch)
    $report.Add('RELEASE=' + $ReleaseTag)
    $report.Add('ASSET=' + $name)
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]3072
    $base = 'https://github.com/TeenKode/GLPI-USB-Printer-Inventory-/releases/download/' + $ReleaseTag + '/'
    $temp = Join-Path ([IO.Path]::GetTempPath()) ('usb-printer-diag-' + [Guid]::NewGuid().ToString('N'))
    [void][IO.Directory]::CreateDirectory($temp)
    $exe = Join-Path $temp $name
    $client = New-Object Net.WebClient
    try {
        $manifest = $client.DownloadString($base + 'SHA256SUMS.txt')
        $pattern = '(?m)^([0-9a-fA-F]{64})[ \t]+\*?' + [regex]::Escape($name) + '\r?$'
        $matchesFound = [regex]::Matches($manifest, $pattern)
        if ($matchesFound.Count -ne 1) { throw 'Missing or ambiguous checksum entry' }
        $expected = $matchesFound[0].Groups[1].Value.ToLowerInvariant()
        $client.DownloadFile($base + $name, $exe)
    } finally { $client.Dispose() }
    $sha = [Security.Cryptography.SHA256]::Create()
    $stream = [IO.File]::OpenRead($exe)
    try { $actual = [BitConverter]::ToString($sha.ComputeHash($stream)).Replace('-','').ToLowerInvariant() }
    finally { $stream.Dispose(); $sha.Dispose() }
    if ($actual -ne $expected) { throw 'SHA256 mismatch; executable not started' }
    $report.Add('SHA256=OK')
    # Limit child execution independently of the collector's internal watchdog.
    $commands = @('--version','--list-usb','--probe-auto')
    if (($IdentifyOnly -and $CollectJson) -or ($Overlapped -and ($IdentifyOnly -or $CollectJson)) -or ($FleetIdentity -and ($IdentifyOnly -or $CollectJson -or $Overlapped))) { throw 'Choose one diagnostic mode' }
    if ($HpEws -and ($VendorSingle -or $PjlSingle -or $FleetIdentity -or $IdentifyOnly -or $CollectJson -or $Overlapped)) { throw 'Choose one diagnostic mode' }
    if ($HpEws) { $commands = @('--version','--list-hp-ews','--probe-hp-ews-single') }
    if ($VendorSingle -and ($PjlSingle -or $FleetIdentity -or $IdentifyOnly -or $CollectJson -or $Overlapped)) { throw 'Choose one diagnostic mode' }
    if ($VendorSingle) { $commands = @('--version','--list-usb','--probe-vendor-single') }
    if ($PjlSingle -and ($FleetIdentity -or $IdentifyOnly -or $CollectJson -or $Overlapped)) { throw 'Choose one diagnostic mode' }
    if ($PjlSingle) { $commands = @('--version','--list-usb','--probe-pjl-single') }
    if ($FleetIdentity) { $commands = @('--version','--list-usb','--identify-all-printers') }
    if ($Overlapped) { $commands = @('--version','--list-usb','--probe-overlapped-auto') }
    if ($IdentifyOnly) { $commands = @('--version','--list-usb','--identify-epson') }
    if ($CollectJson) { $commands = @('--version','--list-usb','--collect') }
    foreach ($arg in $commands) {
        $report.Add('=== ' + $arg + ' ===')
        # Own the process handle directly; Start-Process may return a null ExitCode.
        $si = New-Object System.Diagnostics.ProcessStartInfo
        $si.FileName = $exe
        $si.Arguments = $arg
        $si.UseShellExecute = $false
        $si.CreateNoWindow = $true
        $si.RedirectStandardOutput = $true
        $si.RedirectStandardError = $true
        $si.StandardOutputEncoding = [Text.Encoding]::UTF8
        $si.StandardErrorEncoding = [Text.Encoding]::UTF8
        $proc = New-Object System.Diagnostics.Process
        $proc.StartInfo = $si
        try {
            if (-not $proc.Start()) { throw 'Process start failed' }
            # Keep draining both pipes while the process runs.
            $stdoutTask = $proc.StandardOutput.ReadToEndAsync()
            $stderrTask = $proc.StandardError.ReadToEndAsync()
            if (-not $proc.WaitForExit(480000)) {
                $proc.Kill()
                [void]$proc.WaitForExit(3000)
                throw 'Launcher timeout; check printer operation'
            }
            $exit = $proc.ExitCode
            if ($null -eq $exit) { throw 'Process exit status unavailable' }
            if (-not $stdoutTask.Wait(3000) -or -not $stderrTask.Wait(3000)) { throw 'Output drain timeout' }
            $report.Add($stdoutTask.Result)
            $report.Add($stderrTask.Result)
            $report.Add('COMMAND_EXIT=' + $exit)
            if ($exit -ne 0) { throw ('Collector failed: ' + $arg) }
        } finally { $proc.Dispose() }
    }
    $code = 0
} catch { $report.Add('ERROR=' + $_.Exception.Message) }
finally {
    if ($temp -and (Test-Path -LiteralPath $temp)) {
        try { Remove-Item -LiteralPath $temp -Recurse -Force -ErrorAction Stop }
        catch { $report.Add('TEMP_CLEANUP_ERROR=' + $_.Exception.Message) }
    }
    $report.Add('EXIT CODE: ' + $code)
    $report.Add('=== DONE ===')
    [Console]::WriteLine([string]::Join([Environment]::NewLine,$report.ToArray()))
}
