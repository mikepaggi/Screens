# From the repository root. Only -SelfTest belongs on a headless runner.
param(
    [ValidateSet('all','canvas','inspector','systems','organization','platforms','breakpoints','playback','capture','batch','speech')]
    [string[]]$Workflow = 'all',
    [string]$Report = "$PSScriptRoot/bin/accessibility-$([DateTime]::UtcNow.ToString('yyyyMMdd-HHmmss')).json",
    [string]$Exe = 'apps/windows/bin/Release/net*/win-x64/Screens.exe',
    [string]$Cli = 'target/debug/screens.exe',
    [switch]$Isolated,
    [switch]$SelfTest
)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/evidence.ps1"
$probe = "$PSScriptRoot/bin/access-probe.exe"
if (!(Test-Path $probe) -or (Get-Item "$PSScriptRoot/access-probe.cpp").LastWriteTime -gt (Get-Item $probe).LastWriteTime) {
    pwsh -NoProfile -File "$PSScriptRoot/build-access-probe.ps1"
    if ($LASTEXITCODE) { throw 'Could not build accessibility probe' }
}
if ($Isolated) {
    if ($SelfTest -or $Workflow -contains 'speech' -or $Workflow.Count -ne 1) {
        throw 'Use -Isolated with all or a single non-speech desktop workflow'
    }
    & $probe isolated "$PSHOME\pwsh.exe" -NoProfile -File $PSCommandPath -Workflow $Workflow[0] -Exe $Exe -Cli $Cli -Report $Report
    if ($LASTEXITCODE) { throw "Isolated desktop checks failed. See $Report" }
    Write-Host "Report saved to $Report"
    return
}
function Test-EvidenceChecks {
    Test-EventListener
    Write-Output 'Hidden UIA fixture delivered zero, one and two Status events. Other events excluded.'
    Test-Announcement fixture 'Ready' 'Ready' 1
    foreach ($bad in 0,2,1) {
        $message = if ($bad -eq 1) { 'Wrong' } else { 'Ready' }
        try { Test-Announcement fixture 'Ready' $message $bad }
        catch {
            $step = $Evidence.steps[-1]
            if ($step.result -ne 'fail') { throw }
            $step.step = 'Reject invalid announcement'
            $step.expected = 'Rejected'
            $step.result = 'pass'
            continue
        }
        throw 'Accepted missing, duplicate or incorrect announcement'
    }
    $focus = @{ AutomationId='Canvas.title'; Name='Welcome back'; HasKeyboardFocus=$true }
    if (!(Test-FocusTarget $focus Canvas.title) -or (Test-FocusTarget $focus Canvas.subtitle)) { throw 'Wrong focus' }
    $focus.HasKeyboardFocus = $false
    if (Test-FocusTarget $focus Canvas.title) { throw 'Accepted unfocused heading' }
    foreach ($bad in '000','111','210','100','') {
        if ((Get-RecapResult $bad) -eq 'pass') { throw "Accepted unreliable speech counts $bad" }
    }
    Add-Observation fixture 'Negative controls' 'Reject wrong focus and unreliable transcript counts' 'Rejected'
    $counts = & $probe fixture
    if ($LASTEXITCODE) { throw 'Synthetic OCR probe failed' }
    $result = Get-RecapResult $counts
    Add-Observation fixture 'Synthetic OCR' 'Two single matches and absent control (110)' $counts $result
    if (!$counts) { Write-Warning 'English OCR unavailable. Synthetic image check skipped.' }
    elseif ((Get-RecapResult $counts) -ne 'pass') { throw "Synthetic OCR failed ($counts)" }
    else { Write-Output 'Synthetic OCR found both phrases once and rejected the absent phrase.' }
    Write-Output 'Focus, announcement and transcript negative controls passed.'
    return
}

$workflows = 'canvas','inspector','systems','organization','platforms','breakpoints','playback','capture','batch'
if ($Workflow -contains 'all') { $Workflow = @($workflows) + @($Workflow | Where-Object { $_ -eq 'speech' }) }
if ($SelfTest) { $runs = @('fixture') }
else { $runs = $Workflow; $Exe = (Get-Item $Exe).FullName }
$null = New-Item -ItemType Directory -Force (Split-Path ([IO.Path]::GetFullPath($Report)))
$settings = & $probe settings | ConvertFrom-Json
if (!$settings) { throw 'Could not read Windows accessibility settings' }
Add-Type 'public static class ScreensDisplay {
    [System.Runtime.InteropServices.DllImport("user32.dll")] public static extern uint GetDpiForWindow(System.IntPtr hwnd);
}'
$variations = @()
if ($settings.textPercent -le 100) { $variations += 'Enlarged system text' }
if (!$settings.contrast) { $variations += 'Contrast theme' }
if ($settings.animations) { $variations += 'Reduced motion' }
$light = (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize' -ErrorAction SilentlyContinue).AppsUseLightTheme
$summary = [ordered]@{
    started = [DateTime]::UtcNow.ToString('o')
    checkout = git rev-parse HEAD
    dirty = [bool](git status --porcelain)
    appDllSha256 = if (!$SelfTest) { (Get-FileHash (Join-Path (Split-Path $Exe) Screens.dll)).Hash }
    rendererRequested = if ($SelfTest) { 'No app' } elseif ($env:SCREENS_RENDERER) { $env:SCREENS_RENDERER } else { 'default' }
    windows = [Environment]::OSVersion.VersionString
    textPercent = $settings.textPercent
    contrast = $settings.contrast
    animations = $settings.animations
    skippedVariations = $variations
    lightApps = $light
    skippedWorkflows = @(($workflows + 'speech') | Where-Object { $_ -notin $runs })
    visual = 'Skipped. No screenshots, pointer or clipping review.'
    human = 'Skipped. No listening or live Mac comparison.'
    runs = [Collections.Generic.List[object]]::new()
}
foreach ($part in $runs) {
    $Evidence = [ordered]@{ workflow=$part; steps=[Collections.Generic.List[object]]::new(); result='running' }
    $summary.runs.Add($Evidence)
    Write-Host "Running $part"
    $previous = $env:SCREENS_SHOW_RENDERER
    try {
        $env:SCREENS_SHOW_RENDERER = '1'
        $options = @{ Exe=$Exe; Evidence=$Evidence }
        if ($SelfTest) {
            Test-EvidenceChecks
        } elseif ($part -eq 'speech' -and !(Get-Process Narrator -ErrorAction SilentlyContinue)) {
            Add-Observation transcript 'Speech Recap' 'Narrator running' 'Narrator is off' skipped
        } elseif ($part -in 'capture','batch') {
            & "$PSScriptRoot/capture-ui.ps1" @options -Batch:($part -eq 'batch')
        } else {
            if ($part -in 'speech','inspector') { $options.Cli = (Get-Item $Cli).FullName }
            & "$PSScriptRoot/keyboard-ui.ps1" @options -Platforms:($part -eq 'platforms') -Organization:($part -eq 'organization') -PhaseThirteen:($part -eq 'breakpoints') -PhaseTen:($part -eq 'playback')
        }
        $Evidence.result = if ($part -eq 'speech') { $Evidence.steps[-1].result } else { 'pass' }
    } catch {
        $Evidence.result = 'fail'
        $Evidence.failure = "$($_.Exception.Message) at $([IO.Path]::GetFileName($_.InvocationInfo.ScriptName)) line $($_.InvocationInfo.ScriptLineNumber)"
        $Evidence.remaining = 'Skipped after failure'
        Write-Warning $Evidence.failure
    } finally {
        $env:SCREENS_SHOW_RENDERER = $previous
        Write-Host "$part $($Evidence.result)"
        $summary | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $Report -Encoding utf8
    }
}
Write-Host "Report saved to $Report"
if ($summary.runs.result -contains 'fail') { throw 'Accessibility checks failed' }
