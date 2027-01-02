# Run from the repository root after build.ps1, in an interactive Windows session.
# Serve a page or a selected batch on loopback, then check the import through UIA.
param([string]$Exe = 'apps/windows/bin/Release/net*/win-x64/Screens.exe', [switch]$Batch, $Evidence, [switch]$Popup)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$folder=Join-Path ([System.IO.Path]::GetTempPath()) ('Screens-UI-'+[guid]::NewGuid())
$tempRoot = [System.IO.Path]::GetFullPath([System.IO.Path]::GetTempPath()).TrimEnd('\')
$folder = [System.IO.Path]::GetFullPath($folder)
if ([System.IO.Path]::GetDirectoryName($folder) -ne $tempRoot -or (Test-Path -LiteralPath $folder)) {
    throw 'Expected a new test folder inside the temporary directory.'
}
Copy-Item -LiteralPath examples/starter.screens -Destination $folder -Recurse
if ($Batch) {
    # Seed discovery input before the app opens this disposable fixture.
    $manifest = Join-Path $folder 'screens.json'
    [IO.File]::WriteAllText($manifest, (Get-Content $manifest -Raw).Replace('"name": "Starter"', '"name": "Starter", "codeRoot": "web"'))
    foreach ($route in 'cart','orders','skip','slow') {
        $dir = New-Item -ItemType Directory -Path (Join-Path $folder "web/app/$route") -Force
        Set-Content (Join-Path $dir 'page.tsx') ''
    }
    Set-Content (Join-Path $folder 'web/package.json') '{"name":"sample","dependencies":{"next":"16"}}'
}
git -C $folder init -q
if ($LASTEXITCODE -or !(Test-Path -LiteralPath (Join-Path $folder '.git'))) {throw 'init'}
git -C $folder add .
if ($LASTEXITCODE) {throw 'fixture staging'}
git -C $folder -c user.name=Test -c user.email=test@example.invalid -c commit.gpgsign=false -c core.hooksPath=.no-hooks commit -qm Initial
if ($LASTEXITCODE) {throw 'fixture commit'}
$listener=[Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0)
$listener.Start()
$url="http://127.0.0.1:$($listener.LocalEndpoint.Port)/sample"
$exe=(Get-Item $Exe).FullName
$stateDirectory = $env:SCREENS_STATE_DIR
try {
    $env:SCREENS_STATE_DIR = Join-Path $folder '.git/screens-state'
    $app=Start-Process -FilePath $exe -ArgumentList ('"{0}"' -f $folder) -PassThru
} finally {
    $env:SCREENS_STATE_DIR = $stateDirectory
}
try {
    . "$PSScriptRoot/test-window.ps1"
    $window = Wait-TestWindow $app
    function Find-Control([string]$name) {
        $condition=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty,$name)
        if ($name -eq 'View') {
            # The View menu and the comparison dialog's View button share a name.
            $primary = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::AutomationIdProperty,'PrimaryButton')
            $condition = [Windows.Automation.AndCondition]::new($condition,$primary)
        }
        # WebView2 can take longer on first navigation with a new profile.
        $attempts = if ($name -eq 'Capture' -or $name -like 'Imported *') { 60 } else { 24 }
        for ($i=0;$i -lt $attempts;$i++) {
            $control=$window.FindFirst([Windows.Automation.TreeScope]::Descendants,$condition)
            if ($control -and $control.Current.IsEnabled) {
                if ($Evidence) {
                    if (!$Evidence.display -or $Evidence.display.renderer -eq 'unknown') { Save-DisplayFacts }
                    Add-Observation control "Find $name" 'Enabled' (Get-ControlFacts $control.Current)
                }
                return $control
            }
            Start-Sleep -Milliseconds 300
        }
        $window.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition) | ForEach-Object {$_.Current.Name} | Select-Object -First 60 | Out-Host
        throw "Missing $name"
    }
    function Invoke-Control([string]$name) {
        if ($name -eq 'Undo') {
            (Find-Control 'Edit').GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern).Expand()
        }
        (Find-Control $name).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
        Start-Sleep -Milliseconds 450
        Write-Output $name
    }
    (Find-Control 'File').GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern).Expand()
    Invoke-Control ('Capture pages'+[char]0x2026)
    (Find-Control 'Page address').GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($url)
    function Send-PageResponse([string]$expected, [int]$code, [string]$body = "<h1>$expected</h1>") {
        # WebView2 can preconnect and then close an unused socket.
        do {
            $next = $listener.AcceptTcpClientAsync()
            if (!$next.Wait(30000)) { throw "No request for $expected" }
            $connection = $next.Result
            try {
                $stream = $connection.GetStream()
                $stream.ReadTimeout = 5000
                $request = [IO.StreamReader]::new($stream).ReadLine()
                if (!$request) { continue }
                Write-Output $request
                if ($request -notlike "GET /$expected *") { throw "Unexpected request $request" }
                $html = "<html><head><title>$expected</title><link rel='icon' href='data:,'></head><body>$body</body></html>"
                $response = [Text.Encoding]::ASCII.GetBytes("HTTP/1.1 $code Test`r`nContent-Type: text/html`r`nConnection: close`r`n`r`n$html")
                $stream.Write($response,0,$response.Length)
            } finally { $connection.Close() }
        } while (!$request)
    }
    if ($Popup) {
        # Requires the input desktop. A real user gesture is necessary for window.open.
        Add-Type -AssemblyName System.Windows.Forms
        Add-Type 'public class CaptureFocus {
            [System.Runtime.InteropServices.DllImport("user32.dll")] public static extern System.IntPtr GetForegroundWindow();
        }'
        Invoke-Control Go
        Send-PageResponse sample 200 @'
<button onclick="window.open('/authorize', 'popup', 'width=400,height=500')">Sign in</button>
<script>onmessage = e => { if (e.origin === location.origin && e.data === 'ok') location = '/done' }</script>
'@
        (Find-Control Capture).SetFocus()
        foreach ($key in '{TAB}','{ENTER}') {
            Start-Sleep -Milliseconds 400
            if ([CaptureFocus]::GetForegroundWindow() -ne $window.Current.NativeWindowHandle) { throw 'Lost test window' }
            [Windows.Forms.SendKeys]::SendWait($key)
        }
        Send-PageResponse authorize 200 "<script>opener.postMessage('ok', location.origin); close()</script>"
        Send-PageResponse done 200
        $null = Find-Control Capture
        $address = (Find-Control 'Page address').GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern)
        if ($address.Current.Value -ne $url.Replace('/sample','/done')) { throw 'Did not return to the opener' }
        Write-Output 'Sign-in popup notified its opener and closed.'
        return
    }
    if ($Batch) {
        Invoke-Control 'Discover app screens'
        foreach ($name in "/cart $([char]0xb7) app/cart/page.tsx","/orders $([char]0xb7) app/orders/page.tsx",'Include all breakpoints','Include dark colors') {
            (Find-Control $name).GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle()
        }
        Invoke-Control 'Capture selected'
        Send-PageResponse cart 200
        Send-PageResponse orders 503
        $null = Find-Control 'Imported 1 of 2. Retry checked pages with Capture selected. Undo once per page.'
        Invoke-Control 'Capture selected'
        Send-PageResponse orders 200
        $null = Find-Control 'Imported 1 of 1. Retry checked pages with Capture selected. Undo once per page.'
        # Hold the next response open until the user cancels.
        (Find-Control "/slow $([char]0xb7) app/slow/page.tsx").GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle()
        Invoke-Control 'Capture selected'
        $pending = $listener.AcceptTcpClientAsync()
        if (!$pending.Wait(8000)) { throw 'No slow connection' }
        try {
            Invoke-Control 'Cancel batch'
            $null = Find-Control 'Canceled. Imported 0 of 1. Retry checked pages with Capture selected. Undo once per page.'
        } finally { $pending.Result.Close() }
        if (Test-Path (Join-Path $folder 'screens/slow.json')) { throw 'Imported canceled page' }
        Invoke-Control 'Finish batch'
        foreach ($route in 'cart','orders') {
            $screen = Get-Content (Join-Path $folder "screens/$route.json") -Raw | ConvertFrom-Json
            if (!$screen.breakpoints) { throw "Missing widths for $route" }
        }
        if (Test-Path (Join-Path $folder 'screens/skip.json')) { throw 'Imported skipped page' }
        Invoke-Control Undo
        if ((Test-Path (Join-Path $folder 'screens/orders.json')) -or !(Test-Path (Join-Path $folder 'screens/cart.json'))) { throw 'Expected undo of retry only' }
        Invoke-Control Undo
        if (Test-Path (Join-Path $folder 'screens/cart.json')) { throw 'Expected undo of first import' }
        Write-Output 'Batch capture, retry and undo passed'
        return
    }
    $client=$listener.AcceptTcpClientAsync()
    Invoke-Control 'Go'
    if (!$client.Wait(8000)) {throw 'No local connection'}
    $stream=$client.Result.GetStream()
    $stream.ReadTimeout=4000
    $null=$stream.Read([byte[]]::new(8192),0,8192)
    $response=[Text.Encoding]::ASCII.GetBytes("HTTP/1.1 200 OK`r`nContent-Type: text/html`r`nConnection: close`r`n`r`n<html><head><title>Sample</title><link rel='icon' href='data:,'></head><body><h1>Local sample</h1></body></html>")
    $stream.Write($response,0,$response.Length)
    $client.Result.Close()
    foreach ($name in 'Include all breakpoints','Include dark colors') {
        (Find-Control $name).GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle()
    }
    Invoke-Control 'Capture'
    Invoke-Control 'Add screen'
    $null=Find-Control 'Page added'
    Invoke-Control 'Close'
    Invoke-Control ('Changes'+[char]0x2026)
    (Find-Control 'Action').GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern).Expand()
    (Find-Control 'Compare screens').GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select()
    Invoke-Control 'Continue'
    Invoke-Control 'View'
    Invoke-Control 'Compare'
    $null=Find-Control 'Sample After'
    $null=Find-Control 'Changed layer'
    $null=Find-Control 'File diff'
    Invoke-Control 'Cancel'
    Write-Output 'UI smoke passed'
} finally {
    $listener.Stop()
    if (!$app.HasExited) {Close-TestWindow $app $window}
    if ($app.WaitForExit(5000)) {
        $actual = (Resolve-Path -LiteralPath $folder).Path
        if ($actual -eq $folder -and [System.IO.Path]::GetDirectoryName($actual) -eq $tempRoot) {
            Remove-Item -LiteralPath $actual -Recurse -Force
        }
    } else {
        Write-Warning "Test window still open. Kept $folder."
    }
}
