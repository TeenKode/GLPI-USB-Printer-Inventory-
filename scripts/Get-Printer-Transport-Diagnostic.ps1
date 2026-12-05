# Windows 7+; read-only WMI diagnostic. No driver install, USB writes, or spooler changes.
$ErrorActionPreference = 'Stop'
$report = New-Object 'System.Collections.Generic.List[string]'
function Add-Line([string]$line) {
    $report.Add(($line -replace '[\r\n]',' '))
}
function Safe-HardwareId([string]$id) {
    # Retain hardware family and interface number, not the instance/serial suffix.
    if ($id -match '^(USB\\VID_[0-9A-F]{4}&PID_[0-9A-F]{4}(?:&[A-Z0-9_]+)*)\\') { return $matches[1] }
    if ($id -match '^USB\\VID_[0-9A-F]{4}&PID_[0-9A-F]{4}(?:&[A-Z0-9_]+)*$') { return $id }
    if ($id -match '^USBPRINT\\([^\\]+)') { return ('USBPRINT\' + $matches[1]) }
    return '(other)'
}
try {
    Add-Line '=== PRINTER TRANSPORT DIAGNOSTIC ==='
    $os = Get-WmiObject Win32_OperatingSystem
    Add-Line ('WINDOWS=' + $os.Version + ' ARCH=' + $os.OSArchitecture)
    $printers = @(Get-WmiObject Win32_Printer | Where-Object { $_.Local -and $_.PortName -match '^(USB|DOT4)' })
    Add-Line ('LOCAL_USB_DOT4_QUEUES=' + $printers.Count)
    foreach ($p in $printers) {
        Add-Line ('DRIVER=' + $p.DriverName + ' PORT=' + $p.PortName + ' BIDI=' + $p.EnableBIDI + ' OFFLINE=' + $p.WorkOffline)
    }
    # Enumerate installed PnP device records; this can include non-present records.
    # No PnP device opens or driver calls. VID is a discovery hint, not proof of
    # protocol support or a guarantee that all interfaces are exposed.
    $devices = @(Get-WmiObject Win32_PnPEntity | Where-Object {
        $_.PNPDeviceID -match '^USB\\VID_(03F0|232B|04B8|04F9|04A9|04E8|0924|0482)&PID_' -or
        $_.PNPDeviceID -match '^USBPRINT\\'
    })
    Add-Line ('PNP_CANDIDATES=' + $devices.Count)
    foreach ($d in $devices) {
        Add-Line ('HW=' + (Safe-HardwareId $d.PNPDeviceID) + ' NAME=' + $d.Name + ' SERVICE=' + $d.Service + ' CLASS=' + $d.PNPClass + ' CONFIG_ERROR=' + $d.ConfigManagerErrorCode)
        foreach ($id in @($d.CompatibleID)) {
            if ($id -match '^USB\\Class_[0-9A-F]{2}(?:&SubClass_[0-9A-F]{2})?(?:&Prot_[0-9A-F]{2})?$') { Add-Line ('COMPATIBLE_ID=' + $id) }
        }
    }
    Add-Line 'COUNTERS_READ=false'
    Add-Line 'GLPI_EXPORT=DISABLED'
} catch {
    Add-Line ('ERROR=' + $_.Exception.Message)
} finally {
    Add-Line '=== DONE ==='
    [Console]::WriteLine([string]::Join([Environment]::NewLine,$report.ToArray()))
}
