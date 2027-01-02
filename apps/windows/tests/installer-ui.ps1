using namespace System.Windows.Automation
param($LinkPath, $ExpectedExe, $ExpectedHash, $Folder, $Marker, [ValidateSet("Save","Read")]$Operation)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
. "$PSScriptRoot/test-window.ps1"

function Find-InstallerControl($window, $id) {
    $condition = [PropertyCondition]::new([AutomationElement]::AutomationIdProperty,$id)
    for ($i=0; $i -lt 60; $i++) {
        $item = $window.FindFirst([TreeScope]::Descendants,$condition)
        if ($item) { return $item }
        Start-Sleep -Milliseconds 150
    }
    throw "Missing $id"
}

function Test-Shortcut($link, $exe, $project, $note, [switch]$Edit) {
    $shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut($link)
    if ($shortcut.Arguments) { throw 'Unexpected Start shortcut arguments' }
    $target = [Environment]::ExpandEnvironmentVariables($shortcut.TargetPath)
    $working = [Environment]::ExpandEnvironmentVariables($shortcut.WorkingDirectory)
    if (![IO.Path]::IsPathFullyQualified($target) -or [IO.Path]::GetFullPath($target) -ne $exe) {
        throw 'Unexpected Start shortcut executable'
    }
    # MSI directory properties can include a trailing separator.
    if (![IO.Path]::IsPathFullyQualified($working) -or
        [IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetFullPath($working)) -ne (Split-Path $exe)) {
        throw 'Unexpected Start shortcut working directory'
    }
    if ((Get-FileHash -LiteralPath $exe).Hash -ne $ExpectedHash) { throw 'Wrong executable' }

    $state = $env:SCREENS_STATE_DIR
    $process = $window = $null
    try {
        $env:SCREENS_STATE_DIR = "$project-state"
        $start = [Diagnostics.ProcessStartInfo]::new($link, ('"{0}"' -f $project))
        $start.UseShellExecute = $true
        $process = [Diagnostics.Process]::Start($start)
        if (!$process -or $process.Path -ne $exe) { throw 'Unexpected launched process' }
        $window = Wait-TestWindow $process
        (Find-InstallerControl $window Canvas.title).SetFocus()
        $button = Find-InstallerControl $window Edit.behavior.notes
        $button.SetFocus()
        Start-Sleep -Milliseconds 400
        if (!$Edit) {
            if ($button.Current.Name -ne "Notes · $note") { throw 'Missing note on reopen' }
            return
        }
        $button.GetCurrentPattern([InvokePattern]::Pattern).Invoke()
        $value = (Find-InstallerControl $window PropertyValue).GetCurrentPattern([ValuePattern]::Pattern)
        $value.SetValue($note)
        Start-Sleep -Milliseconds 250
        (Find-InstallerControl $window ApplyProperty).GetCurrentPattern([InvokePattern]::Pattern).Invoke()
        for ($i=0; $i -lt 50; $i++) {
            Start-Sleep -Milliseconds 150
            $doc = Get-Content -Raw -LiteralPath "$project\screens\home.json" | ConvertFrom-Json
            if ($doc.behavior.layers.title.notes -eq $note) { return }
        }
        throw 'Edit was not saved'
    } finally {
        $env:SCREENS_STATE_DIR = $state
        if ($process -and !$process.HasExited -and $process.Path -eq $exe) {
            Close-TestWindow $process $window
            if (!$process.WaitForExit(15000)) {
                $process.Kill()
                $null = $process.WaitForExit(5000)
                throw 'Test app did not close normally'
            }
        }
    }
}
Test-Shortcut $LinkPath $ExpectedExe $Folder $Marker -Edit:($Operation -eq "Save")
