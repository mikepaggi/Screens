# Run from the repository root after build.ps1, in an interactive Windows session.
# Serve one loopback page, then inspect the newly imported screen through UIA.
param([string]$Exe = 'apps/windows/bin/Release/net*/win-x64/Screens.exe')
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$folder=Join-Path ([System.IO.Path]::GetTempPath()) ('Screens-UI-'+[guid]::NewGuid())
$tempRoot = [System.IO.Path]::GetFullPath([System.IO.Path]::GetTempPath()).TrimEnd('\')
$folder = [System.IO.Path]::GetFullPath($folder)
if ([System.IO.Path]::GetDirectoryName($folder) -ne $tempRoot -or (Test-Path -LiteralPath $folder)) {
    throw 'Expected a new test folder inside the temporary directory.'
}
Copy-Item -LiteralPath examples/starter.screens -Destination $folder -Recurse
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
$app=Start-Process -FilePath $exe -ArgumentList ('"{0}"' -f $folder) -PassThru
try {
    for ($i=0; $i -lt 50 -and $app.MainWindowHandle -eq [IntPtr]::Zero; $i++) {
        Start-Sleep -Milliseconds 200
        $app.Refresh()
    }
    if ($app.MainWindowHandle -eq [IntPtr]::Zero) {throw 'Screens did not open a window.'}
    $window=[Windows.Automation.AutomationElement]::FromHandle($app.MainWindowHandle)
    function Find-Control([string]$name) {
        $condition=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty,$name)
        if ($name -eq 'View') {
            # The View menu and the comparison dialog's View button share a name.
            $primary = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::AutomationIdProperty,'PrimaryButton')
            $condition = [Windows.Automation.AndCondition]::new($condition,$primary)
        }
        # WebView2 can take longer on first navigation with a new profile.
        $attempts = if ($name -eq 'Capture') { 60 } else { 24 }
        for ($i=0;$i -lt $attempts;$i++) {
            $control=$window.FindFirst([Windows.Automation.TreeScope]::Descendants,$condition)
            if ($control -and $control.Current.IsEnabled) {return $control}
            Start-Sleep -Milliseconds 300
        }
        $window.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition) | ForEach-Object {$_.Current.Name} | Select-Object -First 60 | Out-Host
        throw "Missing $name"
    }
    function Invoke-Control([string]$name) {
        (Find-Control $name).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
        Start-Sleep -Milliseconds 450
        Write-Output $name
    }
    (Find-Control 'File').GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern).Expand()
    Invoke-Control ('Capture pages'+[char]0x2026)
    (Find-Control 'Page address').GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($url)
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
    Invoke-Control 'Close'
    Write-Output 'UI smoke passed'
} finally {
    $listener.Stop()
    if (!$app.HasExited) {$null=$app.CloseMainWindow()}
    if ($app.WaitForExit(5000)) {
        $actual = (Resolve-Path -LiteralPath $folder).Path
        if ($actual -eq $folder -and [System.IO.Path]::GetDirectoryName($actual) -eq $tempRoot) {
            Remove-Item -LiteralPath $actual -Recurse -Force
        }
    } else {
        Write-Warning "Test window still open. Kept $folder."
    }
}
