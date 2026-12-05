# Test-only: send the synthetic printer already used by the manual import.
# Never run against the production database.
param(
    [Parameter(Mandatory=$true)][string]$InventoryUrl,
    [Parameter(Mandatory=$true)][switch]$ConfirmTestInstance,
    [switch]$AllowHttp
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
if (!$ConfirmTestInstance) { throw 'Explicit test-instance confirmation required' }
$uri = [Uri]$InventoryUrl
if (!$uri.IsAbsoluteUri -or $uri.Scheme -notin @('http','https') -or $uri.UserInfo -or $uri.Query -or $uri.Fragment -or
    ($uri.AbsolutePath -notmatch '(/Inventory|/front/inventory\.php|/(marketplace|plugins)/glpiinventory(?:/index\.php)?)/?$')) {
    throw 'Specify a full HTTP or HTTPS inventory endpoint (native or GLPI Inventory plugin), not a UI or login URL'
}
if ($uri.Scheme -eq 'http' -and !$AllowHttp) { throw 'HTTP requires explicit -AllowHttp; use only on a trusted isolated LAN' }
if ($uri.Scheme -eq 'https') { [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]3072 }
# Synthetic identity and values only. No physical printer access.
$body = '{"deviceid":"USBPI-TEST-ONLY-20261205","itemtype":"Printer","partial":true,"action":"inventory","content":{"versionclient":"USBPrinterInventory-test-0.0.19","network_device":{"type":"Printer","name":"USBPI TEST ONLY - synthetic printer","serial":"USBPI-TEST-ONLY-20261205","manufacturer":"USBPI TEST ONLY","model":"Synthetic printer"},"pagecounters":{"total":109,"black":86,"color":23}}}'
$request = [Net.HttpWebRequest]::Create($uri)
$request.Method = 'POST'
$request.ContentType = 'application/json'
$request.Accept = 'application/json'
$request.UserAgent = 'USBPrinterInventory-test-0.0.19'
$request.Headers.Add('GLPI-Agent-ID','90a47b01-4f6c-44c5-9ad7-91eab14dfe28')
$request.Headers.Add('Pragma','no-cache')
$request.AllowAutoRedirect = $false
$request.Timeout = 30000
$request.ReadWriteTimeout = 30000
$bytes = [Text.Encoding]::UTF8.GetBytes($body)
$request.ContentLength = $bytes.Length
$response = $null
try {
    $stream = $request.GetRequestStream()
    try { $stream.Write($bytes,0,$bytes.Length) } finally { $stream.Dispose() }
    $response = $request.GetResponse()
    $reader = New-Object IO.StreamReader($response.GetResponseStream())
    try { $answer = $reader.ReadToEnd() } finally { $reader.Dispose() }
    'HTTP_STATUS=' + [int]$response.StatusCode
    'RESPONSE=' + $answer
    if ([int]$response.StatusCode -lt 200 -or [int]$response.StatusCode -ge 300) { throw 'Unexpected HTTP status' }
    $json = $answer | ConvertFrom-Json
    if ($json.status -ne 'ok') { throw 'Server did not explicitly confirm success; inspect response' }
    'CHECK_GLPI=Confirm same synthetic printer, counter 109, USB enabled, Ethernet disabled, no duplicate or unwanted agent changes'
} catch {
    if ($_.Exception.Response) {
        $errResponse = $_.Exception.Response
        try {
            'HTTP_STATUS=' + [int]$errResponse.StatusCode
            $reader = New-Object IO.StreamReader($errResponse.GetResponseStream())
            try { 'RESPONSE=' + $reader.ReadToEnd() } finally { $reader.Dispose() }
        } finally { $errResponse.Dispose() }
    }
    throw
} finally {
    if ($response) { $response.Dispose() }
}
