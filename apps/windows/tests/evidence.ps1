# Dot-sourced by the desktop runner. Only inspect elements found under its test window.
function Add-Observation($kind, $step, $expected, $observed, $result = 'pass') {
    $Evidence.steps.Add([ordered]@{
        at = [DateTime]::UtcNow.ToString('o')
        kind = $kind
        step = $step
        expected = $expected
        observed = $observed
        result = $result
    })
    if ($result -eq 'fail') { throw "$step failed. Expected $expected" }
}

function Get-ControlFacts($control) {
    $box = $control.BoundingRectangle
    $facts = [ordered]@{
        id = $control.AutomationId
        name = $control.Name
        role = $control.LocalizedControlType
        type = $control.ControlType.ProgrammaticName
        status = $control.ItemStatus
        enabled = $control.IsEnabled
        focused = $control.HasKeyboardFocus
        offscreen = $control.IsOffscreen
        bounds = "$box"
    }
    $facts
}

function Test-FocusTarget($current, $target) {
    $current.HasKeyboardFocus -and ($current.AutomationId -eq $target -or $current.Name -eq $target)
}

function Test-Announcement($step, $expected, $actual, $count) {
    $result = if ($count -eq 1 -and $actual -ceq $expected) { 'pass' } else { 'fail' }
    Add-Observation event $step "One Status LiveRegionChanged with text '$expected'" @{
        eventCount = $count
        statusAfterAction = $actual
    } $result
}

function Read-ProbeLine($process) {
    $read = $process.StandardOutput.ReadLineAsync()
    # Hidden fixture controls live on this thread and must process UIA requests.
    if ($SelfTest) {
        for ($i=0; $i -lt 250 -and !$read.IsCompleted; $i++) {
            [Windows.Forms.Application]::DoEvents()
            Start-Sleep -Milliseconds 20
        }
    }
    if (!$read.Wait(5000) -or $null -eq $read.Result) { throw 'No response from UI Automation listener' }
    $read.Result
}

function Invoke-WithListener($handle, [scriptblock]$check) {
    $start = [Diagnostics.ProcessStartInfo]::new($probe, "listen $handle")
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardOutput = $start.RedirectStandardInput = $true
    $listener = [Diagnostics.Process]::Start($start)
    try {
        if ((Read-ProbeLine $listener) -ne 'ready') { throw 'Listener did not start' }
        & $check
    } finally {
        $listener.StandardInput.Close()
        if (!$listener.WaitForExit(3000)) { $listener.Kill() }
        $listener.Dispose()
    }
}

function Get-EventCount {
    # Allow time for delayed duplicates before draining the counter.
    if ($SelfTest) {
        for ($i=0; $i -lt 40; $i++) {
            [Windows.Forms.Application]::DoEvents()
            Start-Sleep -Milliseconds 20
        }
    } else { Start-Sleep -Milliseconds 750 }
    $listener.StandardInput.WriteLine('count')
    [int](Read-ProbeLine $listener)
}

function Test-EventListener {
    Add-Type -AssemblyName System.Windows.Forms
    $form = [Windows.Forms.Form]::new()
    try {
        # Create HWNDs without showing a window or taking keyboard focus.
        $null = $form.Handle
        foreach ($name in 'Status','Other') {
            $label = [Windows.Forms.Label]::new()
            $label.Name = $name
            $label.LiveSetting = 'Polite'
            $form.Controls.Add($label)
            $null = $label.Handle
        }
        Invoke-WithListener $form.Handle {
            foreach ($expected in 0,1,2) {
                $null = $form.Controls['Other'].AccessibilityObject.RaiseLiveRegionChanged()
                for ($n=0; $n -lt $expected; $n++) {
                    $null = $form.Controls['Status'].AccessibilityObject.RaiseLiveRegionChanged()
                }
                $actual = Get-EventCount
                $result = if ($actual -eq $expected) { 'pass' } else { 'fail' }
                Add-Observation event 'Hidden Status fixture with unrelated event' $expected $actual $result
            }
        }
    } finally { $form.Dispose() }
}

function Test-ToolAnnouncements {
    Invoke-WithListener $window.Current.NativeWindowHandle {
        $status = Find-Entry Status
        $messages = [ordered]@{
            PenTool = 'Click anchors or use arrows and Space. Enter finishes, C closes, Escape cancels.'
            SelectTool = 'Select a layer or drag to move it.'
        }
        foreach ($id in $messages.Keys) {
            $tool = Find-Entry $id
            $selection = $tool.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern)
            $selection.Select()
            for ($i=0; $i -lt 30 -and $status.Current.Name -cne $messages[$id]; $i++) {
                Start-Sleep -Milliseconds 100
            }
            $count = Get-EventCount
            Test-Announcement $id $messages[$id] $status.Current.Name $count
            if (!$selection.Current.IsSelected) { throw "$id is not selected" }
            Add-Observation control "Select $id" 'Selected' (Get-ControlFacts $tool.Current)
        }
    }
}

function Get-RecapResult($counts) {
    if ($counts -ceq '110') { return 'pass' }
    if (!$counts) { return 'skipped' }
    'inconclusive'
}

function Test-Recap {
    $expected = "One '$phrase', one 'Create account', no 'violet satellite compass'"
    if (!(Get-Process Narrator -ErrorAction SilentlyContinue)) {
        Add-Observation transcript 'Speech Recap' $expected 'Narrator is off' skipped
        return
    }
    (Find-Entry Canvas.title).SetFocus()
    Start-Sleep -Seconds 4
    Test-Key End Canvas.create-account
    Start-Sleep -Seconds 4
    Write-Host 'Open Speech Recap now with Narrator+Alt+X and leave it in front for up to 20 seconds.'
    $counts = ''
    for ($i=0; $i -lt 20; $i++) {
        Start-Sleep -Seconds 1
        $counts = & $probe recap $phrase
        if ($counts) { break }
    }
    Add-Observation transcript 'Speech Recap (local OCR)' $expected @{
        headingButtonNegativeCounts = $counts
    } (Get-RecapResult $counts)
}

function Save-DisplayFacts {
    $app.Refresh()
    $renderer = if ($window.Current.Name -match '\[(CPU|D3D) (\d+x\d+)\]$') { $Matches[1] } else { 'unknown' }
    $Evidence.display = @{
        renderer = $renderer
        dpi = [ScreensDisplay]::GetDpiForWindow([IntPtr]$window.Current.NativeWindowHandle)
        window = "$($window.Current.BoundingRectangle)"
    }
}
