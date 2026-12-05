# Epson USB Probe 0.0.2 - read-only Bidi diagnostic.
# Run in Windows PowerShell 5.1 (also intended for PowerShell 2.0).
$r = & {
    '=== EPSON USB PROBE 0.0.2 ==='
    $env:COMPUTERNAME
    try {
        if (-not ('EpsonBidi002' -as [type])) {
            Add-Type -ErrorAction Stop -TypeDefinition 'using System; using System.Runtime.InteropServices; [ComImport, Guid("0E8F51B8-8273-4906-8E7B-BE453FFD2E2B"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] public interface IEpsonBidi002 { [PreserveSig] int BindDevice([MarshalAs(UnmanagedType.LPWStr)] string name, uint access); [PreserveSig] int UnbindDevice(); [PreserveSig] int SendRecvXMLString([MarshalAs(UnmanagedType.BStr)] string request, [MarshalAs(UnmanagedType.BStr)] out string response); } public class EpsonBidi002 { public static string Query(string name, string request) { object obj = Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("2A614240-A4C5-4C33-BD87-1BC709331639"))); try { IEpsonBidi002 b = (IEpsonBidi002)obj; int h = b.BindDevice(name,2); string s = "BIND HRESULT=0x" + h.ToString("X8"); if(h<0) return s; try { string response; h=b.SendRecvXMLString(request,out response); return s + Environment.NewLine + "QUERY HRESULT=0x" + h.ToString("X8") + Environment.NewLine + response; } finally { b.UnbindDevice(); } } finally { Marshal.ReleaseComObject(obj); } } }'
        }
        $printers = @(Get-WmiObject Win32_Printer -ErrorAction Stop | Where-Object { $_.Name -match 'Epson' -and $_.PortName -match '^(USB|DOT4|ESDPRT)' })
        if ($printers.Count -eq 0) { 'NO EPSON USB QUEUE' }
        foreach ($p in $printers) {
            '=== PRINTER: ' + $p.Name + ' ==='
            foreach ($ns in @('https://schemas.microsoft.com/windows/2005/03/printing/bidi','http://schemas.microsoft.com/windows/2005/03/printing/bidi')) {
                'NAMESPACE: ' + $ns
                try { [EpsonBidi002]::Query($p.Name,('<bidi:EnumSchema xmlns:bidi="' + $ns + '"/>')) } catch { $_.Exception.ToString() }
            }
        }
    } catch { $_.Exception.ToString() }
    '=== DONE ==='
} 2>&1 | Out-String -Width 240
Write-Output $r
