# Run from the repository root after build.ps1 on an interactive Windows desktop.
using namespace System.Windows.Automation
param([string]$Cli, [string]$Exe = 'apps/windows/bin/Release/net*/win-x64/Screens.exe', [switch]$Organization, [switch]$PhaseThirteen, [switch]$Platforms,
      [ValidateSet('cpu','d3d')][string]$Renderer, [switch]$TestClipboard, [switch]$PhaseTen, $Evidence,
      [switch]$ToolContrast, [switch]$Settings)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

public static class ScreensKeys {
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
    [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint thread, ref GuiInfo info);
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr window, int message, int key, int data);
    [DllImport("user32.dll")] static extern uint MapVirtualKey(uint key, uint type);
    [StructLayout(LayoutKind.Sequential)]
    struct GuiInfo {
        public int size, flags;
        public IntPtr active, focus, capture, menu, move, caret;
        public int left, top, right, bottom;
    }
    // Never send global input. Only post to the test app's focused HWND.
    public static void Press(IntPtr window, uint pid, int key) {
        uint owner;
        var info = new GuiInfo { size = Marshal.SizeOf(typeof(GuiInfo)) };
        uint thread = GetWindowThreadProcessId(window, out owner);
        if (thread == 0 || !GetGUIThreadInfo(thread, ref info) ||
            GetWindowThreadProcessId(info.focus, out owner) == 0 || owner != pid)
            throw new Exception("Test window lost focus");
        int data = 1 | ((int)MapVirtualKey((uint)key, 0) << 16);
        if (!PostMessage(info.focus, 0x100, key, data) ||
            !PostMessage(info.focus, 0x101, key, data | unchecked((int)0xc0000000)))
            throw new Exception("Could not post key");
    }
}
'@
$base = [IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\')
$folder = Join-Path $base ('Screens-Keys-' + [guid]::NewGuid())
if ((Test-Path -LiteralPath $folder) -or (Test-Path -LiteralPath "$folder-state")) { throw 'Test directory already exists' }
$fixture = if ($Platforms) { 'design/screens.screens' } else { 'examples/starter.screens' }
Copy-Item -LiteralPath $fixture -Destination $folder -Recurse
if ($Evidence.workflow -eq 'speech') {
    $phrase = (Get-Random -Count 4 -InputObject @('amber','maple','garden','river','copper','summer','silver','apple','plum','cherry','lake','sunset')) -join ' '
    & $Cli set -C $folder home title text $phrase
    if ($LASTEXITCODE) { throw 'Could not seed speech heading' }
} elseif ($Cli) {
    # Seed a deliberately unnamed button in just one state of this test copy.
    & $Cli set -C $folder home logo a11y.hidden false --state empty
    if ($LASTEXITCODE) { throw 'Could not reveal test logo' }
    & $Cli set -C $folder home logo a11y.role button --state empty --force
    if ($LASTEXITCODE) { throw 'Could not create test diagnostic' }
}
$exe = (Get-Item $Exe).FullName
function Start-TestApp([switch]$WithoutFolder) {
    $previous = $env:SCREENS_SHOW_RENDERER
    $stateDirectory = $env:SCREENS_STATE_DIR
    try {
        $env:SCREENS_STATE_DIR = "$folder-state"
        if ($Renderer) { $env:SCREENS_SHOW_RENDERER = '1' }
        if ($WithoutFolder) { Start-Process -FilePath $exe -PassThru }
        else { Start-Process -FilePath $exe -ArgumentList ('"{0}"' -f $folder) -PassThru }
    } finally {
        $env:SCREENS_STATE_DIR = $stateDirectory
        $env:SCREENS_SHOW_RENDERER = $previous
    }
}
. "$PSScriptRoot/test-window.ps1"
$app = Start-TestApp
try {
    $window = Wait-TestWindow $app
    function Find-Entry($id) {
        $condition = [PropertyCondition]::new([AutomationElement]::AutomationIdProperty,$id)
        for ($i=0; $i -lt 40; $i++) {
            $item = $window.FindFirst([TreeScope]::Descendants,$condition)
            if ($item -and !$item.Current.BoundingRectangle.IsEmpty) {
                if ($Evidence) { Add-Observation control "Find $id" 'Nonempty bounds' (Get-ControlFacts $item.Current) }
                return $item
            }
            Start-Sleep -Milliseconds 200
        }
        if ($Evidence) {
            Save-DisplayFacts
            $Evidence.controlCount = $window.FindAll([TreeScope]::Descendants,[Condition]::TrueCondition).Count
        }
        throw "Missing $id"
    }
    function Test-Key([ConsoleKey]$key, $expected) {
        [ScreensKeys]::Press([IntPtr]$window.Current.NativeWindowHandle,$app.Id,[int]$key)
        # WinUI's host HWND can report focus as well as the actual control.
        $condition = [PropertyCondition]::new([AutomationElement]::HasKeyboardFocusProperty,$true)
        for ($i=0; $i -lt 40; $i++) {
            Start-Sleep -Milliseconds 75
            $focus = ($window.FindAll([TreeScope]::Descendants,$condition) | Select-Object -Last 1).Current
            if ($Evidence) {
                if (Test-FocusTarget $focus $expected) {
                    Add-Observation focus "Press $key" $expected (Get-ControlFacts $focus)
                    return
                }
            } elseif ($focus.AutomationId -eq $expected -or $focus.Name -eq $expected) { return }
        }
        if ($Evidence) { Add-Observation focus "Press $key" $expected (Get-ControlFacts $focus) fail }
        throw "After $key expected $expected, got $($focus.AutomationId) $($focus.Name)"
    }
    if ($Settings) {
        function Show-Settings {
            (Find-Entry FileMenu).GetCurrentPattern([ExpandCollapsePattern]::Pattern).Expand()
            $entry = Find-Entry SettingsButton
            $entry.SetFocus()
            [ScreensKeys]::Press([IntPtr]$window.Current.NativeWindowHandle,$app.Id,[int][ConsoleKey]::Enter)
            $null = Find-Entry ReopenLast
        }
        function Save-Settings {
            (Find-Entry PrimaryButton).GetCurrentPattern([InvokePattern]::Pattern).Invoke()
            Start-Sleep -Milliseconds 850
        }
        function Set-ColorField($id, $value) {
            (Find-Entry $id).GetCurrentPattern([ValuePattern]::Pattern).SetValue($value)
        }
        $null = Find-Entry Canvas.title
        $manifest = Join-Path $folder screens.json
        $before = (Get-FileHash $manifest).Hash
        Show-Settings
        (Find-Entry ReopenLast).SetFocus()
        Test-Key Tab AppearanceChoice
        (Find-Entry FollowAppearance).GetCurrentPattern([TogglePattern]::Pattern).Toggle()
        (Find-Entry RequireTokens).GetCurrentPattern([TogglePattern]::Pattern).Toggle()
        Set-ColorField CanvasLight '#285680'
        Set-ColorField CanvasDark 'bad-color'
        Save-Settings
        $null = Find-Entry SettingsError
        if ((Get-FileHash $manifest).Hash -ne $before) { throw 'Invalid color changed the project' }
        Set-ColorField CanvasDark '#285680'
        Save-Settings
        $saved = Get-Content $manifest -Raw | ConvertFrom-Json
        if ($saved.canvas.background -ne '#285680' -or $saved.canvas.backgroundDark -ne '#285680' -or
            $saved.rules.strictTokens -ne $false) { throw 'Missing saved settings' }
        Close-TestWindow $app $window
        if (!$app.WaitForExit(5000)) { throw 'Could not close Starter' }
        $app = Start-TestApp -WithoutFolder
        $window = Wait-TestWindow $app
        $null = Find-Entry Canvas.title
        if ((Find-Entry SystemButton).Current.Name -notmatch 'Preview . (light|dark)') { throw 'Missing automatic preview' }
        Show-Settings
        (Find-Entry ReopenLast).GetCurrentPattern([TogglePattern]::Pattern).Toggle()
        Set-ColorField CanvasDark ''
        Save-Settings
        if ((Get-Content $manifest -Raw | ConvertFrom-Json).canvas.backgroundDark) { throw 'Did not reset dark color' }
        Close-TestWindow $app $window
        if (!$app.WaitForExit(5000)) { throw 'Could not close reopened project' }
        $app = Start-TestApp -WithoutFolder
        $window = Wait-TestWindow $app
        if ((Find-Entry CanvasNote).Current.Name -ne 'Open a project to begin.') { throw 'Reopened after opt-out' }
        Write-Output 'Settings validation, project save, automatic preview, reopen, reset and opt-out passed.'
        return
    }
    if ($Platforms) {
        $resize = $window.GetCurrentPattern([TransformPattern]::Pattern)
        $resize.Resize(1500,900)
        function Test-ActivePlatform($id) {
            for ($i=0; $i -lt 30; $i++) {
                $item = Find-Entry "Thumbnail.main-window-$id"
                if ($item.Current.Name -match 'editing' -and $item.Current.ItemStatus -eq 'Editing') {
                    if ($Evidence) { Add-Observation control "Active thumbnail $id" 'Editing' (Get-ControlFacts $item.Current) }
                    return
                }
                Start-Sleep -Milliseconds 100
            }
            throw "Inactive $id"
        }
        function Wait-PlatformStatus($expected) {
            for ($i=0; $i -lt 50; $i++) {
                $status = (Find-Entry Status).Current.Name
                if ($status -like "$expected*") { return }
                Start-Sleep -Milliseconds 100
            }
            throw "Expected $expected, got $status"
        }
        Wait-PlatformStatus 'Main window, Mac'
        if ($Evidence) { Save-DisplayFacts }
        $before = Get-ChildItem $folder -File -Recurse | Get-FileHash
        $null = Find-Entry Platform.main-window-mac
        (Find-Entry StripToggle).GetCurrentPattern([TogglePattern]::Pattern).Toggle()
        Test-ActivePlatform mac
        (Find-Entry Platform.main-window-mac).SetFocus()
        Test-Key RightArrow Platform.main-window-ipad
        Test-ActivePlatform ipad
        Wait-PlatformStatus 'Main window, iPad'
        Test-Key RightArrow Platform.main-window-windows
        Test-ActivePlatform windows
        Wait-PlatformStatus 'Main window, Windows'
        Test-Key RightArrow Platform.All
        Wait-PlatformStatus 'All platforms · Editing Main window, Windows'
        (Find-Entry Thumbnail.main-window-mac).GetCurrentPattern([InvokePattern]::Pattern).Invoke()
        Test-ActivePlatform mac
        if (!(Find-Entry Platform.All).GetCurrentPattern([SelectionItemPattern]::Pattern).Current.IsSelected) {
            throw 'Thumbnail left comparison'
        }
        Wait-PlatformStatus 'All platforms · Editing Main window, Mac'
        function Invoke-PlatformMenu($id) {
            Start-Sleep -Milliseconds 400
            (Find-Entry ViewMenu).GetCurrentPattern([ExpandCollapsePattern]::Pattern).Expand()
            Start-Sleep -Milliseconds 250
            (Find-Entry $id).SetFocus()
            [ScreensKeys]::Press([IntPtr]$window.Current.NativeWindowHandle,$app.Id,[int][ConsoleKey]::Enter)
        }
        Invoke-PlatformMenu NextPlatform
        Wait-PlatformStatus 'All platforms · Editing Main window, iPad'
        Invoke-PlatformMenu PreviousPlatform
        Wait-PlatformStatus 'All platforms · Editing Main window, Mac'
        $resize.Resize(260,900)
        $null = Find-Entry PlatformPicker
        $resize.Resize(1500,900)
        $null = Find-Entry Platform.All
        Test-ActivePlatform mac
        Invoke-PlatformMenu OverviewButton
        (Find-Entry OverviewClose).GetCurrentPattern([InvokePattern]::Pattern).Invoke()
        Wait-PlatformStatus 'Main window, Mac'
        if (!(Find-Entry Platform.main-window-mac).GetCurrentPattern([SelectionItemPattern]::Pattern).Current.IsSelected) {
            throw 'All Screens did not return to one platform'
        }
        function Wait-PlatformRows($expected) {
            $condition = [PropertyCondition]::new([AutomationElement]::ControlTypeProperty,[ControlType]::ListItem)
            for ($i=0; $i -lt 30; $i++) {
                $rows = (Find-Entry ScreenList).FindAll([TreeScope]::Descendants,$condition)
                $names = @($rows | ForEach-Object { $_.Current.Name } | Where-Object { $_ -like 'Main window*' })
                if ($names.Count -eq $expected) { return }
                Start-Sleep -Milliseconds 100
            }
            throw "Expected $expected Main window rows, got $names"
        }
        Wait-PlatformRows 1
        Invoke-PlatformMenu CombineMenu
        Wait-PlatformRows 3
        Invoke-PlatformMenu CombineMenu
        Wait-PlatformRows 1
        (Find-Entry Thumbnail.main-window-ipad).SetFocus()
        Test-Key Spacebar Thumbnail.main-window-ipad
        Wait-PlatformStatus 'Main window, iPad'
        Close-TestWindow $app $window
        if (!$app.WaitForExit(5000)) { throw 'Could not close the test project' }
        $app = Start-TestApp
        $window = Wait-TestWindow $app
        Wait-PlatformStatus 'Main window, iPad'
        Test-ActivePlatform ipad
        $after = Get-ChildItem $folder -File -Recurse | Get-FileHash
        if (Compare-Object $before $after -Property Path,Hash) { throw 'Browsing changed project files' }
        Write-Output 'Windows platform keyboard, comparison, strip labels, compact picker, reopen and read-only browsing passed.'
        return
    }
    $title = Find-Entry 'Canvas.title'
    if ($ToolContrast) {
        # UIA can report a checked button even when its fill is invisible. Compare
        # just the two buttons with focus on the same heading in both frames.
        Add-Type -AssemblyName System.Drawing
        Add-Type 'public class ToolImage {
            [System.Runtime.InteropServices.DllImport("user32.dll")]
            public static extern bool PrintWindow(System.IntPtr window, System.IntPtr dc, int flags);
        }'
        function Read-Tools($selected) {
            (Find-Entry $selected).GetCurrentPattern([SelectionItemPattern]::Pattern).Select()
            Start-Sleep -Milliseconds 400
            (Find-Entry Canvas.title).SetFocus()
            Start-Sleep -Milliseconds 600
            $bounds = $window.Current.BoundingRectangle
            $bitmap = [Drawing.Bitmap]::new([int]$bounds.Width, [int]$bounds.Height)
            $graphics = [Drawing.Graphics]::FromImage($bitmap)
            try {
                $dc = $graphics.GetHdc()
                try {
                    if (![ToolImage]::PrintWindow($window.Current.NativeWindowHandle,$dc,2)) { throw 'No test frame' }
                } finally { $graphics.ReleaseHdc($dc) }
                $pixels = @{}
                foreach ($id in 'SelectTool','PenTool') {
                    $button = Find-Entry $id
                    if ($button.GetCurrentPattern([SelectionItemPattern]::Pattern).Current.IsSelected -ne ($id -eq $selected)) {
                        throw "Wrong selection on $id"
                    }
                    $box = $button.Current.BoundingRectangle
                    $pixels[$id] = for ($x=0; $x -lt $box.Width; $x++) {
                        for ($y=0; $y -lt $box.Height; $y++) {
                            $bitmap.GetPixel($box.X-$bounds.X+$x,$box.Y-$bounds.Y+$y).ToArgb()
                        }
                    }
                }
                return $pixels
            } finally { $graphics.Dispose(); $bitmap.Dispose() }
        }
        $before = Read-Tools SelectTool
        $after = Read-Tools PenTool
        foreach ($id in $before.Keys) {
            $count = $before[$id].Count
            $changed = 0
            for ($i=0; $i -lt $count; $i++) {
                if ($before[$id][$i] -ne $after[$id][$i]) { $changed++ }
            }
            Write-Output "$id changed $changed of $count pixels"
            # A selected plate should change a substantial area, beyond edge antialiasing.
            if (!$count -or $count -ne $after[$id].Count -or $changed -lt $count / 4) { throw "Indistinct $id" }
        }
        return
    }
    if ($Evidence) { Save-DisplayFacts }
    if ($Evidence.workflow -eq 'speech') {
        if ($title.Current.Name -ne $phrase) { throw 'Wrong test heading' }
        Test-Recap
        return
    }
    if ($Renderer) {
        # A GPU build shows a CPU frame while it prepares Direct3D.
        for ($i=0; $i -lt 80; $i++) {
            $app.Refresh()
            if ($window.Current.Name -match "\[$Renderer \d+x\d+\]$") { break }
            Start-Sleep -Milliseconds 100
        }
        if ($window.Current.Name -notmatch "\[$Renderer \d+x\d+\]$") {
            throw "Expected $Renderer, got $($window.Current.Name)"
        }
        Write-Output $window.Current.Name
        $before = $window.Current.Name
        $bounds = $window.Current.BoundingRectangle
        $window.GetCurrentPattern([TransformPattern]::Pattern).Resize($bounds.Width - 64, $bounds.Height - 32)
        for ($i=0; $i -lt 40; $i++) {
            Start-Sleep -Milliseconds 100
            $app.Refresh()
            if ($window.Current.Name -ne $before -and $window.Current.Name -match "\[$Renderer \d+x\d+\]$") { break }
        }
        if ($i -eq 40) { throw "Resize failed: $($window.Current.Name)" }
        Write-Output $window.Current.Name
        $title = Find-Entry 'Canvas.title'
    }
    if ($title.Current.Name -ne 'Welcome back' -or $title.Current.LocalizedControlType -ne 'heading') {
        throw 'Missing accessible heading'
    }
    $entries = [PropertyCondition]::new([AutomationElement]::ClassNameProperty,'CanvasEntry')
    $items = $window.FindAll([TreeScope]::Descendants,$entries)
    $order = foreach ($item in $items) {
        if (!$item.Current.IsKeyboardFocusable -or $item.Current.BoundingRectangle.IsEmpty) {
            throw "Unreachable $($item.Current.Name)"
        }
        $item.Current.AutomationId
    }
    $expectedOrder = 'Canvas.title Canvas.subtitle Canvas.card Canvas.card-title Canvas.card-body Canvas.sign-in Canvas.create-account'
    if ($Evidence) {
        $result = if (($order -join ' ') -eq $expectedOrder) { 'pass' } else { 'fail' }
        Add-Observation control 'Canvas reading order' $expectedOrder @($items | ForEach-Object { Get-ControlFacts $_.Current }) $result
    }
    if (($order -join ' ') -ne $expectedOrder) {
        throw "Unexpected canvas order $order"
    }
    $button = Find-Entry 'Canvas.sign-in'
    if ($button.Current.ControlType -ne [ControlType]::Button -or $button.Current.Name -ne 'Sign in' -or
        $button.Current.BoundingRectangle.Top -le $title.Current.BoundingRectangle.Top) { throw 'Button semantics or bounds' }
    # The two pane toggles reclaim space without changing the current design.
    function Switch-Pane($id, $expected) {
        $toggle = (Find-Entry $id).GetCurrentPattern([TogglePattern]::Pattern)
        $toggle.Toggle()
        for ($i=0; $i -lt 30; $i++) {
            Start-Sleep -Milliseconds 100
            if ($toggle.Current.ToggleState -eq $expected) {
                if ($Evidence) { Add-Observation control "Toggle $id" "$expected" "$($toggle.Current.ToggleState)" }
                return
            }
        }
        throw "$id did not switch to $expected"
    }
    $start = $title.Current.BoundingRectangle.Left
    Switch-Pane SidebarToggle ([ToggleState]::Off)
    (Find-Entry SidebarToggle).SetFocus()
    Test-Key F6 Width.Base
    if ($title.Current.BoundingRectangle.Left -ge $start) { throw 'Sidebar space was not reclaimed' }
    Switch-Pane InspectorToggle ([ToggleState]::Off)
    (Find-Entry Width.Base).SetFocus()
    Test-Key F6 Canvas.title
    Test-Key F6 SidebarToggle
    Switch-Pane SidebarToggle ([ToggleState]::On)
    Switch-Pane InspectorToggle ([ToggleState]::On)
    $workspaceBounds = $window.Current.BoundingRectangle
    $resize = $window.GetCurrentPattern([TransformPattern]::Pattern)
    $resize.Resize(560, $workspaceBounds.Height)
    Start-Sleep -Milliseconds 450
    Switch-Pane SidebarToggle ([ToggleState]::On)
    $null = Find-Entry ScreenList
    Switch-Pane InspectorToggle ([ToggleState]::On)
    $null = Find-Entry Details
    Switch-Pane InspectorToggle ([ToggleState]::Off)
    $null = Find-Entry Canvas.title
    (Find-Entry Width.Base).SetFocus()
    Test-Key RightArrow Width.md
    $resize.Resize(305, $workspaceBounds.Height)
    Start-Sleep -Milliseconds 450
    $compact = Find-Entry Breakpoints
    if ($compact.Current.Name -notmatch 'md.*768') { throw "Compact breakpoint lost md: $($compact.Current.Name)" }
    if ((Find-Entry ZoomLabel).Current.BoundingRectangle.Bottom -gt (Find-Entry FrameTool).Current.BoundingRectangle.Top) {
        throw 'Zoom and drawing tools overlap in the narrow window'
    }
    $resize.Resize($workspaceBounds.Width, $workspaceBounds.Height)
    $wide = Find-Entry Width.md
    if (!$wide.GetCurrentPattern([SelectionItemPattern]::Pattern).Current.IsSelected) { throw 'Resize lost the active breakpoint' }
    $wide.SetFocus()
    Test-Key LeftArrow Width.Base
    Start-Sleep -Milliseconds 450
    Write-Output 'Breakpoint keyboard navigation, compact picker and zoom layout passed.'
    $null = Find-Entry ScreenList
    $null = Find-Entry Details
    $title = Find-Entry Canvas.title
    Write-Output 'Pane toggles and keyboard navigation passed.'
    (Find-Entry 'States').SetFocus()
    Test-Key Tab Languages
    Test-Key Tab PlaybackButton
    Test-Key Tab Canvas.title
    Test-Key DownArrow Canvas.subtitle
    Test-Key RightArrow Canvas.card
    Test-Key LeftArrow Canvas.subtitle
    Test-Key End Canvas.create-account
    Test-Key UpArrow Canvas.sign-in
    Test-Key Home Canvas.title
    Test-Key Tab DesignTab
    Test-Key Tab AccessibilityTab
    Test-Key Tab ChecksTab
    Test-Key Tab Details
    Test-Key Tab EditTextButton
    if ($Evidence.workflow -eq 'canvas') { Test-ToolAnnouncements }
    foreach ($id in 'PenTool','PencilTool','Languages','PlaybackButton','Span','Extract') {
        $condition = [PropertyCondition]::new([AutomationElement]::AutomationIdProperty,$id)
        $control = $window.FindFirst([TreeScope]::Descendants,$condition)
        if (!$control) { throw "Missing $id" }
        $control.SetFocus()
        Start-Sleep -Milliseconds 200
        if (!$control.Current.Name -or !$control.Current.IsEnabled -or !$control.Current.HasKeyboardFocus -or $control.Current.IsOffscreen) {
            throw "Unreachable Phase 10 control $id"
        }
    }
    if ($PhaseTen) {
        function Find-NamedControl([string]$name, [ControlType]$kind) {
            $condition = [PropertyCondition]::new([AutomationElement]::ControlTypeProperty,$kind)
            for ($i=0; $i -lt 25; $i++) {
                $match = $window.FindAll([TreeScope]::Descendants,$condition) |
                    Where-Object { $_.Current.Name -eq $name } | Select-Object -First 1
                if ($match) { return $match }
                Start-Sleep -Milliseconds 150
            }
            $names = $window.FindAll([TreeScope]::Descendants,$condition) | ForEach-Object { $_.Current.Name }
            throw "Missing $name among $names"
        }
        function Invoke-PhaseButton($id) {
            $condition = [PropertyCondition]::new([AutomationElement]::AutomationIdProperty,$id)
            $item = $window.FindFirst([TreeScope]::Descendants,$condition)
            if (!$item) { throw "Missing $id" }
            $item.SetFocus()
            Start-Sleep -Milliseconds 200
            $item.GetCurrentPattern([InvokePattern]::Pattern).Invoke()
            Start-Sleep -Milliseconds 500
        }
        foreach ($label in 'Play from start','Pause','Resume','Show still frames') {
            Invoke-PhaseButton PlaybackButton
            (Find-NamedControl $label ([ControlType]::MenuItem)).GetCurrentPattern([InvokePattern]::Pattern).Invoke()
            Start-Sleep -Milliseconds 200
        }
        Write-Output 'Explicit playback, pause, resume and still controls passed.'
        Invoke-PhaseButton Span
        $inputBox = Find-NamedControl 'Select words' ([ControlType]::Edit)
        $inputBox.SetFocus()
        $range = $inputBox.GetCurrentPattern([TextPattern]::Pattern).DocumentRange.FindText('Welcome',$false,$false)
        $range.Select()
        Invoke-PhaseButton PrimaryButton
        $null = Find-Entry 'RemoveSpan.welcome'
        Invoke-PhaseButton Extract
        Invoke-PhaseButton PrimaryButton
        Invoke-PhaseButton Translate
        (Find-NamedControl 'Language tag' ([ControlType]::Edit)).GetCurrentPattern([ValuePattern]::Pattern).SetValue('ar')
        Invoke-PhaseButton PrimaryButton
        $translation = ([string][char]0x645) * 120
        (Find-NamedControl 'Translation' ([ControlType]::Edit)).GetCurrentPattern([ValuePattern]::Pattern).SetValue($translation)
        Invoke-PhaseButton PrimaryButton
        $source = Join-Path $folder 'strings/en.arb'
        $hash = (Get-FileHash $source).Hash
        $languages = Find-Entry Languages
        $languages.SetFocus()
        $languages.GetCurrentPattern([ExpandCollapsePattern]::Pattern).Expand()
        $null = Find-NamedControl ('ar '+[char]0xb7+' RTL') ([ControlType]::ListItem)
        foreach ($key in 'Home','DownArrow','Enter') {
            [ScreensKeys]::Press([IntPtr]$window.Current.NativeWindowHandle,$app.Id,[int][ConsoleKey]$key)
            Start-Sleep -Milliseconds 150
        }
        Start-Sleep -Milliseconds 500
        (Find-Entry ChecksTab).GetCurrentPattern([SelectionItemPattern]::Pattern).Select()
        Start-Sleep -Milliseconds 300
        $issue = [PropertyCondition]::new([AutomationElement]::AutomationIdProperty,'Overflow.title')
        $overflow = $window.FindFirst([TreeScope]::Descendants,$issue)
        if (!$overflow) { throw 'Missing overflow control for translated title' }
        $overflow.SetFocus()
        $overflow.GetCurrentPattern([InvokePattern]::Pattern).Invoke()
        if ($hash -ne (Get-FileHash $source).Hash) { throw 'Language preview changed the source' }
        Write-Output 'Selected range, string creation, RTL translation and overflow navigation passed.'
        return
    }
    (Find-Entry Span).GetCurrentPattern([InvokePattern]::Pattern).Invoke()
    $null = Find-Entry PrimaryButton
    [ScreensKeys]::Press([IntPtr]$window.Current.NativeWindowHandle,$app.Id,[int][ConsoleKey]::Escape)
    Start-Sleep -Milliseconds 500
    (Find-Entry EditTextButton).SetFocus()
    Test-Key F6 SidebarToggle
    Test-Key F6 LayersTab
    Test-Key Tab LibraryTab
    Test-Key Tab SectionToggle
    Test-Key Tab Home
    Test-Key DownArrow Settings
    for ($i=0; $i -lt 40; $i++) {
        Start-Sleep -Milliseconds 100
        $items = $window.FindAll([TreeScope]::Descendants,$entries)
        if ($items.Count -and $items[0].Current.AutomationId -ne 'Canvas.title') { break }
    }
    if (!$items.Count -or ($items | Where-Object { $_.Current.AutomationId -eq 'Canvas.title' })) {
        throw 'Screen switch left stale canvas entries'
    }
    $rows = Find-Entry 'Canvas.account-section/rows'
    $rows.SetFocus()
    $slot = Find-Entry 'PlaceSlot.rows'
    if (!$slot.Current.Name.Contains('rows')) { throw 'Missing slot name' }
    $slot.GetCurrentPattern([InvokePattern]::Pattern).Invoke()
    $null = Find-Entry SlotComponent
    [ScreensKeys]::Press([IntPtr]$window.Current.NativeWindowHandle,$app.Id,[int][ConsoleKey]::Escape)
    Start-Sleep -Milliseconds 500
    (Find-Entry LibraryTab).SetFocus()
    Test-Key Tab SectionToggle
    Test-Key Tab Settings
    Test-Key UpArrow Home
    $null = Find-Entry 'Canvas.title'
    Test-Key F6 Width.Base
    Test-Key F6 Canvas.title
    if ($Cli) {
        & $Cli set -C $folder home title text 'Updated heading'
        if ($LASTEXITCODE) { throw 'Outside edit failed' }
        for ($i=0; $i -lt 50; $i++) {
            Start-Sleep -Milliseconds 150
            try {
                $current = (Find-Entry 'Canvas.title').Current
                if ($current.Name -eq 'Updated heading' -and $current.HasKeyboardFocus) { break }
            } catch [ElementNotAvailableException] { continue }
        }
        if ($i -eq 50) { throw 'Reload did not preserve the focused heading' }
        if ($Evidence) { Add-Observation focus 'Outside edit' 'Updated heading retains focus' (Get-ControlFacts $current) }
    }
    Test-Key Escape 'title, text, level 5'
    function Send-AppKey([ConsoleKey]$key) {
        [ScreensKeys]::Press([IntPtr]$window.Current.NativeWindowHandle,$app.Id,[int]$key)
    }
    function Set-Field($id, $value) {
        $field = Find-Entry $id
        $field.GetCurrentPattern([ValuePattern]::Pattern).SetValue($value)
    }
    function Wait-Design([scriptblock]$ready) {
        for ($i=0; $i -lt 60; $i++) {
            Start-Sleep -Milliseconds 120
            if (Test-Path -LiteralPath $draft) {
                $doc = Get-Content -LiteralPath $draft -Raw | ConvertFrom-Json
                if (& $ready $doc) {
                    if ($Evidence) { Add-Observation file ([IO.Path]::GetFileName($draft)) "$ready" 'Matched saved JSON' }
                    return
                }
            }
        }
        throw "Did not observe $ready"
    }
    function Select-PanelTab($id) {
        (Find-Entry $id).GetCurrentPattern([SelectionItemPattern]::Pattern).Select()
        Start-Sleep -Milliseconds 250
    }
    function Open-AppMenu($id) {
        (Find-Entry $id).GetCurrentPattern([ExpandCollapsePattern]::Pattern).Expand()
        Start-Sleep -Milliseconds 250
    }
    function Invoke-Control($id) {
        if ($id -in 'UndoButton','RedoButton') { Open-AppMenu EditMenu }
        (Find-Entry $id).GetCurrentPattern([InvokePattern]::Pattern).Invoke()
    }
    $draft = Join-Path $folder 'screens\home.json'
    $hash = (Get-FileHash -LiteralPath $draft).Hash
    function Focus-Property($id) {
        $condition = [PropertyCondition]::new([AutomationElement]::AutomationIdProperty,$id)
        for ($i=0; $i -lt 40; $i++) {
            Start-Sleep -Milliseconds 100
            $item = $window.FindFirst([TreeScope]::Descendants,$condition)
            if ($item) {
                $item.SetFocus()
                Start-Sleep -Milliseconds 300
                if ($item.Current.HasKeyboardFocus -and !$item.Current.IsOffscreen) {
                    if ($Evidence) { Add-Observation focus "Focus $id" 'Focused and onscreen' (Get-ControlFacts $item.Current) }
                    return
                }
            }
        }
        throw "Could not scroll to $id. Focus $($item.Current.HasKeyboardFocus), bounds $($item.Current.BoundingRectangle), status $((Find-Entry Status).Current.Name)"
    }
    if ($PhaseThirteen) {
        $before = (Find-Entry Canvas.title).Current.BoundingRectangle.Width
        Switch-Pane ShowWidths ([ToggleState]::On)
        Start-Sleep -Milliseconds 600
        if ((Find-Entry Canvas.title).Current.BoundingRectangle.Width -ge $before) { throw 'Fit did not include all widths' }
        (Find-Entry Width.Base).SetFocus()
        Test-Key RightArrow Width.md
        Start-Sleep -Milliseconds 400
        $lg = (Get-Content $draft -Raw | ConvertFrom-Json).breakpoints.lg | ConvertTo-Json -Depth 90
        Invoke-Control RemoveWidth
        $null = Find-Entry PrimaryButton
        Send-AppKey Escape
        Start-Sleep -Milliseconds 500
        if ($hash -ne (Get-FileHash -LiteralPath $draft).Hash) { throw 'Cancel removed a breakpoint' }
        if ($Evidence) { Add-Observation file 'Cancel removal' 'Unchanged Home' 'Same SHA-256' }
        Invoke-Control RemoveWidth
        Invoke-Control PrimaryButton
        Wait-Design { param($d) !$d.breakpoints.md -and $d.breakpoints.lg }
        Invoke-Control UndoButton
        Wait-Design { param($d) $d.breakpoints.md -and $d.breakpoints.lg }
        Invoke-Control RedoButton
        Wait-Design { param($d) !$d.breakpoints.md -and ($d.breakpoints.lg | ConvertTo-Json -Depth 90) -ceq $lg }
        if ($Evidence) {
            # Read the saved design in a new instance without losing the first one's undo stack.
            $reader = Start-TestApp
            $reopened = $null
            try {
                $reopened = Wait-TestWindow $reader
                $large = [PropertyCondition]::new([AutomationElement]::AutomationIdProperty,'Width.lg')
                $medium = [PropertyCondition]::new([AutomationElement]::AutomationIdProperty,'Width.md')
                for ($i=0; $i -lt 40 -and !$reopened.FindFirst([TreeScope]::Descendants,$large); $i++) {
                    Start-Sleep -Milliseconds 200
                }
                if ($i -eq 40 -or $reopened.FindFirst([TreeScope]::Descendants,$medium)) {
                    throw 'Reopening the saved design did not keep only the wider breakpoint'
                }
                Add-Observation control 'Reopen after redo' 'lg present, md absent' 'lg present, md absent'
            } finally {
                Close-TestWindow $reader $reopened
                if (!$reader.WaitForExit(5000)) { throw 'Reopened copy did not close' }
            }
        }
        Invoke-Control UndoButton
        Wait-Design { param($d) $d.breakpoints.md }
        Open-AppMenu ViewMenu
        Invoke-Control OverviewButton
        Focus-Property Open.home
        Send-AppKey Enter
        $null = Find-Entry Canvas.title
        Write-Output 'Windows breakpoint board, Fit, removal history and All Screens keyboard checks passed.'
        return
    }
    if ($Organization) {
        function Open-ReviewAction($id) {
            if ($id -in 'OrganizeButton','StatesButton') { Open-AppMenu ScreenMenu }
            if ($id -eq 'OverviewButton') { Open-AppMenu ViewMenu }
            Focus-Property $id
            Send-AppKey Enter
            Start-Sleep -Milliseconds 400
        }
        function Save-ReviewDialog {
            Invoke-Control PrimaryButton
            Start-Sleep -Milliseconds 800
        }
        Open-ReviewAction OrganizeButton
        Open-ReviewAction AddPlatform
        Save-ReviewDialog
        Send-AppKey Escape
        Start-Sleep -Milliseconds 500
        Open-ReviewAction OrganizeButton
        Open-ReviewAction NewSection
        Set-Field SectionName Journey
        Set-Field Columns 2
        Save-ReviewDialog
        Switch-Pane SectionToggle ([ToggleState]::On)
        Open-ReviewAction AddNote.journey
        Set-Field NoteText 'Check flow'
        Save-ReviewDialog
        $null = Find-Entry Arrange.journey.note
        Open-ReviewAction Arrange.journey
        Open-ReviewAction RemoveNote.note
        Save-ReviewDialog
        Invoke-Control UndoButton
        $null = Find-Entry Arrange.journey.note
        Open-ReviewAction Arrange.journey
        Open-ReviewAction RemoveSection
        Save-ReviewDialog
        Invoke-Control UndoButton
        $null = Find-Entry Arrange.journey.note
        Switch-Pane SectionToggle ([ToggleState]::Off)
        Open-ReviewAction OverviewButton
        # On a smaller window the note starts below the viewport.
        Focus-Property Read.journey.note
        if ((Find-Entry Read.journey.note).Current.Name -ne 'Check flow') { throw 'Missing note' }
        Open-ReviewAction Open.home
        $focused = [PropertyCondition]::new([AutomationElement]::HasKeyboardFocusProperty,$true)
        $row = (Find-Entry ScreenList).FindFirst([TreeScope]::Descendants,$focused)
        if (!$row -or $row.Current.Name -ne 'Home') { throw "Expected focus on Home, got $($row.Current.Name)" }
        if ($Evidence) { Add-Observation focus 'Return from All Screens' Home (Get-ControlFacts $row.Current) }
        Open-ReviewAction CommentsButton
        Open-ReviewAction PinComment
        Set-Field CommentText 'Review this pin'
        Save-ReviewDialog
        Wait-Design { param($d) $d.comments[0].text -eq 'Review this pin' }
        $pin = Find-Entry Pin.c1
        if ($pin.Current.Name -notmatch 'Review this pin') { throw 'Missing accessible pin name' }
        Open-ReviewAction Pin.c1
        Open-ReviewAction ReplyComment
        Set-Field ReplyText 'Confirmed'
        Save-ReviewDialog
        Wait-Design { param($d) $d.comments[0].replies[0].text -eq 'Confirmed' }
        Open-ReviewAction CommentsButton
        Open-ReviewAction PinComment
        Set-Field CommentText 'Second pin'
        Set-Field PinX 180
        Save-ReviewDialog
        function Get-PinDistance {
            (Find-Entry Pin.c2).Current.BoundingRectangle.Left - (Find-Entry Pin.c1).Current.BoundingRectangle.Left
        }
        $distance = Get-PinDistance
        Invoke-Control ZoomOutButton
        Start-Sleep -Milliseconds 450
        if ($distance -le 0 -or [Math]::Abs((Get-PinDistance) - 0.8 * $distance) -gt 2) {
            throw 'Zoom did not keep both pins anchored to the screen'
        }
        Open-ReviewAction CommentsButton
        if ((Find-Entry CopyOpen).Current.Name -notmatch '2') { throw 'Missing open threads' }
        if ($TestClipboard) {
            Open-ReviewAction CopyOpen
            if ((Get-Clipboard -Raw) -notmatch '(?s)home.*Review this pin.*Confirmed.*Second pin') { throw 'Incomplete request' }
            Open-ReviewAction CommentsButton
        }
        Open-ReviewAction Thread.c1
        Open-ReviewAction NextThread
        Open-ReviewAction PreviousThread
        if ((Find-Entry CopyAgent).Current.Name -ne 'Copy for Agent') { throw 'Missing copy action' }
        if ($TestClipboard) {
            Open-ReviewAction CopyAgent
            if ((Get-Clipboard -Raw) -notmatch '(?s)home.*Review this pin.*Confirmed') { throw 'Wrong request' }
            Open-ReviewAction CommentsButton
            Open-ReviewAction Thread.c1
        }
        Open-ReviewAction ResolveComment
        Wait-Design { param($d) $d.comments[0].resolved }
        Open-ReviewAction OrganizeButton
        Open-ReviewAction ExploreCopy
        Open-ReviewAction StatesButton
        Open-ReviewAction NewState
        Set-Field StateName checking
        Set-Field Trigger 'While checking'
        Save-ReviewDialog
        Open-ReviewAction OrganizeButton
        Open-ReviewAction Promote
        Save-ReviewDialog
        Wait-Design { param($d) $d.states.checking.when -eq 'While checking' }
        function Write-OutsideEdits {
            foreach ($id in 'home','settings') {
                $file = Join-Path $folder "screens\$id.json"
                $edited = Get-Content -LiteralPath $file -Raw | ConvertFrom-Json
                $edited.children[0] | Add-Member -NotePropertyName opacity -NotePropertyValue 0.99 -Force
                [IO.File]::WriteAllText($file, ($edited | ConvertTo-Json -Depth 90))
            }
            Start-Sleep -Milliseconds 2400
        }
        Write-OutsideEdits
        Open-ReviewAction OutsideButton
        $null = Find-Entry Outside.settings
        Open-ReviewAction Outside.home
        Open-ReviewAction OutsideButton
        Open-ReviewAction UndoOutside
        Wait-Design { param($d) !$d.children[0].opacity -and $d.states.checking }
        Write-OutsideEdits
        Open-ReviewAction OutsideButton
        Open-ReviewAction DismissOutside
        Wait-Design { param($d) $d.children[0].opacity -eq 0.99 }
        Write-Output 'Windows project organization UIA checks passed.'
        return
    }
    Select-PanelTab LibraryTab
    Set-Field LibrarySearch 'color.accent.default'
    $library = Find-Entry LibraryEntries
    $rows = [PropertyCondition]::new([AutomationElement]::ControlTypeProperty,[ControlType]::ListItem)
    for ($i=0; $i -lt 40; $i++) {
        Start-Sleep -Milliseconds 100
        $matchesFound = $library.FindAll([TreeScope]::Children,$rows)
        if ($matchesFound.Count -eq 1 -and $matchesFound[0].Current.Name -like '*color.accent.default*') { break }
    }
    if ($i -eq 40) { throw 'Expected a single matching library token' }
    $matchesFound[0].SetFocus()
    Send-AppKey Enter
    $null = Find-Entry CopyToken
    Send-AppKey Escape
    Start-Sleep -Milliseconds 450
    Write-Output 'Library filtering and token details passed.'
    Select-PanelTab LayersTab
    Select-PanelTab ChecksTab
    $null = Find-Entry Diagnostics
    Select-PanelTab DesignTab
    Focus-Property SystemButton
    Send-AppKey Enter
    if ((Find-Entry SystemToken).Current.Name -ne 'Token') { throw 'Missing token picker name' }
    Invoke-Control TokenDetails
    if (!(Find-Entry CopyToken).Current.Name.StartsWith('Copy {')) { throw 'Missing token reference' }
    Send-AppKey Escape
    Start-Sleep -Milliseconds 450
    Invoke-Control SystemButton
    Invoke-Control Preview.color-mode
    (Find-Entry ModeChoice).SetFocus()
    Send-AppKey Enter
    Send-AppKey End
    Send-AppKey Enter
    Invoke-Control PrimaryButton
    Start-Sleep -Milliseconds 600
    if ((Find-Entry SystemButton).Current.Name -notmatch 'dark' -or $hash -ne (Get-FileHash -LiteralPath $draft).Hash) {
        throw 'Dark preview must change only the view'
    }
    Invoke-Control SystemButton
    Invoke-Control Preview.color-mode
    (Find-Entry ModeChoice).SetFocus()
    Send-AppKey Enter
    Send-AppKey Home
    Send-AppKey Enter
    Invoke-Control PrimaryButton
    Start-Sleep -Milliseconds 600
    (Find-Entry Canvas.sign-in).SetFocus()
    Focus-Property Prop.label
    Send-AppKey Enter
    Set-Field PropertyValue 'Continue'
    Invoke-Control PrimaryButton
    Wait-Design { param($d) $d.children[0].children[-1].children[0].props.label -eq 'Continue' }
    if ((Find-Entry Canvas.create-account).Current.Name -ne 'Create account') { throw 'Sibling prop changed' }
    Invoke-Control UndoButton
    Wait-Design { param($d) $d.children[0].children[-1].children[0].props.label -eq 'Sign in' }
    # The file can change before the inspector and canvas finish reloading.
    for ($i=0; $i -lt 40; $i++) {
        Start-Sleep -Milliseconds 100
        try {
            $signIn = Find-Entry Canvas.sign-in
            if ($signIn.Current.Name -eq 'Sign in') { $signIn.SetFocus(); break }
        } catch [ElementNotAvailableException] { continue }
    }
    if ($i -eq 40) { throw 'Undo did not restore the Sign in control' }
    Focus-Property InstanceContract
    Invoke-Control InstanceContract
    $null = Find-Entry PlaceInstance
    Focus-Property Look.focus
    Send-AppKey Enter
    Focus-Property AllLooks
    (Find-Entry VariantPreview).SetFocus()
    Send-AppKey Enter
    Send-AppKey End
    Send-AppKey Enter
    Focus-Property Usage.0
    Send-AppKey Enter
    Focus-Property UsageBack
    Send-AppKey Enter
    Start-Sleep -Milliseconds 450
    $null = Find-Entry Prop.label
    if ($Evidence.workflow -eq 'systems') { return }
    (Find-Entry Canvas.title).SetFocus()
    Focus-Property Edit.style.color
    Test-Key Enter PropertyValue
    function Pick-Last($id) {
        Focus-Property $id
        Send-AppKey Enter
        Send-AppKey End
        Send-AppKey Enter
        Start-Sleep -Milliseconds 300
    }
    function Draft-Value {
        (Find-Entry PropertyValue).GetCurrentPattern([ValuePattern]::Pattern).Current.Value
    }
    function Apply-Property {
        Focus-Property ApplyProperty
        Send-AppKey Enter
    }
    Set-Field PropertyValue ''
    Pick-Last CompatibleTokens
    if ((Draft-Value) -notmatch '^\{.+\}$') { throw 'Token picker did not set a reference' }
    Focus-Property ColorPicker
    Send-AppKey Enter
    Focus-Property UseColor
    Send-AppKey Enter
    Start-Sleep -Milliseconds 300
    if ((Draft-Value) -notmatch '^#[0-9a-f]{6,8}$') { throw 'Color picker did not set a color' }
    Focus-Property PropertyValue
    Test-Key Escape Edit.style.color
    Focus-Property Edit.style.fontFamily
    Test-Key Enter PropertyValue
    Set-Field PropertyValue ''
    Pick-Last FontPicker
    if (!(Draft-Value)) { throw 'Font picker did not set a family' }
    Focus-Property PropertyValue
    Test-Key Escape Edit.style.fontFamily
    Start-Sleep -Milliseconds 450
    $hash = (Get-FileHash -LiteralPath $draft).Hash
    Write-Output 'Token details, mode preview, instance prop isolation, undo and state preview passed.'
    Focus-Property 'Edit.style.fontWeight'
    Invoke-Control 'Edit.style.fontWeight'
    Set-Field PropertyValue '600'
    Focus-Property PreviewProperty
    Send-AppKey Enter
    Start-Sleep -Milliseconds 250
    Send-AppKey Escape
    Start-Sleep -Milliseconds 400
    if ($hash -ne (Get-FileHash -LiteralPath $draft).Hash) { throw 'Preview wrote to disk' }
    Focus-Property 'Edit.opacity'
    Invoke-Control 'Edit.opacity'
    Set-Field PropertyValue '2'
    Apply-Property
    Start-Sleep -Milliseconds 500
    if (!(Find-Entry PropertyValidation).Current.Name) { throw 'Missing inline refusal' }
    if ($hash -ne (Get-FileHash -LiteralPath $draft).Hash) { throw 'Invalid opacity saved' }
    Focus-Property CancelProperty
    Send-AppKey Enter
    Focus-Property Edit.behavior.notes
    Send-AppKey Enter
    Set-Field PropertyValue 'Discard this draft'
    (Find-Entry Canvas.card).SetFocus()
    Start-Sleep -Milliseconds 400
    if ($window.FindFirst([TreeScope]::Descendants,[PropertyCondition]::new([AutomationElement]::AutomationIdProperty,'ApplyProperty')) -or
        $hash -ne (Get-FileHash -LiteralPath $draft).Hash) { throw 'Draft survived a selection change' }
    (Find-Entry Canvas.title).SetFocus()
    Focus-Property Edit.behavior.notes
    Send-AppKey Enter
    Set-Field PropertyValue 'Announce the title'
    Apply-Property
    Wait-Design { param($d) $d.behavior.layers.title.notes -eq 'Announce the title' }
    $focusCondition = [PropertyCondition]::new([AutomationElement]::HasKeyboardFocusProperty,$true)
    for ($i=0; $i -lt 40; $i++) {
        Start-Sleep -Milliseconds 100
        $focused = ($window.FindAll([TreeScope]::Descendants,$focusCondition) | Select-Object -Last 1).Current
        if ($focused.AutomationId -eq 'Edit.behavior.notes' -and !$focused.IsOffscreen) { break }
    }
    if ($i -eq 40) { throw "After Apply, focus was on $($focused.AutomationId) $($focused.Name), offscreen $($focused.IsOffscreen)" }
    if ($Evidence) { Add-Observation focus 'Apply notes' 'Edit.behavior.notes onscreen' (Get-ControlFacts $focused) }
    Focus-Property Edit.behavior.notes
    Send-AppKey Enter
    Set-Field PropertyValue ''
    Apply-Property
    Wait-Design { param($d) !$d.behavior.layers.title.notes }
    Write-Output 'Inline pickers, cancel, refusal, selection change and behavior notes passed.'
    Focus-Property InspectorText
    Send-AppKey Enter
    Send-AppKey End
    Send-AppKey Enter
    Select-PanelTab AccessibilityTab
    Focus-Property 'Edit.a11y.hint'
    Select-PanelTab DesignTab
    Select-PanelTab Width.md
    if (!(Find-Entry Width.md).GetCurrentPattern([SelectionItemPattern]::Pattern).Current.IsSelected) {
        throw 'The md breakpoint is not selected'
    }
    Start-Sleep -Milliseconds 500
    (Find-Entry Canvas.card).SetFocus()
    Focus-Property 'Edit.layout.gap'
    Send-AppKey Enter
    Set-Field PropertyValue '{space.lg}'
    Focus-Property PropertyValue
    Send-AppKey Enter
    Wait-Design { param($d) $d.breakpoints.md.overrides.card.layout.gap -eq '{space.lg}' }
    Focus-Property ResetLayer
    Send-AppKey Enter
    Wait-Design { param($d) !$d.breakpoints.md.overrides.card }
    $null = Find-Entry Canvas.card
    Write-Output 'Large inspector focus, wide gap and reset passed.'
    if ($Cli) {
        function Find-NameIssue {
            $buttons = [PropertyCondition]::new([AutomationElement]::ControlTypeProperty,[ControlType]::Button)
            $window.FindAll([TreeScope]::Descendants,$buttons) |
                Where-Object { $_.Current.Name -match 'empty.*[\s\S]*logo.*no accessible name' } |
                Select-Object -First 1
        }
        Select-PanelTab ChecksTab
        $issue = Find-NameIssue
        if (!$issue) { throw 'Missing state diagnostic' }
        $issue.SetFocus()
        Send-AppKey Enter
        $null = Find-Entry Canvas.logo
        Invoke-Control 'Edit.a11y.label'
        Set-Field PropertyValue 'Open account'
        Apply-Property
        Wait-Design { param($d) $d.states.empty.overrides.logo.a11y.label -eq 'Open account' }
        for ($i=0; $i -lt 40; $i++) {
            Start-Sleep -Milliseconds 150
            $all = $window.FindAll([TreeScope]::Descendants,$entries)
            if ($all.Count -and $all[0].Current.Name -eq 'Open account' -and !(Find-NameIssue)) { break }
        }
        if ($i -eq 40) { throw 'Stale diagnostic or reading order' }
        Select-PanelTab DesignTab
        Write-Output 'State diagnostic navigation and accessible name passed.'
    }
    if ($Evidence.workflow -eq 'inspector') { return }
    $draft = Join-Path $folder 'screens\keyboard.json'
    Open-AppMenu FileMenu
    (Find-Entry 'NewScreenButton').GetCurrentPattern([InvokePattern]::Pattern).Invoke()
    Set-Field 'ScreenName' 'Keyboard'
    Set-Field 'ScreenId' 'keyboard'
    (Find-Entry 'PrimaryButton').GetCurrentPattern([InvokePattern]::Pattern).Invoke()
    Wait-Design { param($d) $d.name -eq 'Keyboard' }
    # Keep the focus established by creating the screen. Enter on a toolbar
    # button would activate that button instead of placing the first frame.
    $focused = [PropertyCondition]::new([AutomationElement]::HasKeyboardFocusProperty,$true)
    for ($i=0; $i -lt 40; $i++) {
        Start-Sleep -Milliseconds 100
        $focus = ($window.FindAll([TreeScope]::Descendants,$focused) | Select-Object -Last 1).Current
        if ($focus.Name -eq 'Keyboard' -and (Find-Entry 'FrameTool').Current.IsEnabled) { break }
    }
    if ($i -eq 40) { throw "New screen did not receive focus. Focused $($focus.Name)" }
    Send-AppKey F
    Send-AppKey Enter
    Wait-Design { param($d) $d.children.id -contains 'frame' }
    # Use the keyboard through the menu and dialog. Paste availability depends
    # on the desktop clipboard, so follow focus instead of counting arrows.
    (Find-Entry 'LayerButton').SetFocus()
    Send-AppKey Enter
    $resize = Find-Entry 'Action.Resize'
    for ($i=0; $i -lt 16 -and !$resize.Current.HasKeyboardFocus; $i++) {
        Send-AppKey DownArrow
        Start-Sleep -Milliseconds 100
    }
    if (!$resize.Current.HasKeyboardFocus) { throw 'Cannot reach Resize by keyboard' }
    Send-AppKey Enter
    $null = Find-Entry PrimaryButton
    Send-AppKey UpArrow
    Send-AppKey Tab
    Send-AppKey UpArrow
    Test-Key Tab PrimaryButton
    Send-AppKey Enter
    Wait-Design { param($d) $frame = $d.children | Where-Object id -eq frame
        $frame.width -eq 201 -and $frame.height -eq 121 }
    Write-Output 'Keyboard resize passed.'
    (Find-Entry 'TextTool').SetFocus()
    Send-AppKey T
    Send-AppKey Enter
    Set-Field 'InlineText' 'Keyboard card'
    (Find-Entry 'Heading').GetCurrentPattern([TogglePattern]::Pattern).Toggle()
    (Find-Entry 'InlineText').SetFocus()
    Send-AppKey Enter
    Wait-Design { param($d) ($d.children | Where-Object id -eq frame).children[0].text -eq 'Keyboard card' }
    $heading = Find-Entry 'Canvas.text'
    if ($heading.Current.LocalizedControlType -ne 'heading') { throw 'Expected an accessible heading' }
    $before = $heading.Current.BoundingRectangle
    Write-Output "Heading at fit: $before"
    Invoke-Control ZoomLabel
    Invoke-Control Zoom.100
    Start-Sleep -Milliseconds 500
    $heading = Find-Entry 'Canvas.text'
    Write-Output "Heading at actual size: $($heading.Current.BoundingRectangle)"
    if ($heading.Current.BoundingRectangle.Height -le $before.Height) { throw 'Zoom did not enlarge heading bounds' }
    Invoke-Control ZoomInButton
    Start-Sleep -Milliseconds 300
    if ((Find-Entry ZoomLabel).Current.Name -notmatch '125') { throw 'Zoom in should reach 125%' }
    Invoke-Control ZoomOutButton
    Start-Sleep -Milliseconds 300
    if ((Find-Entry ZoomLabel).Current.Name -notmatch '100') { throw 'Zoom out should return to 100%' }
    $heading.SetFocus()
    Send-AppKey C
    Start-Sleep -Milliseconds 250
    Send-AppKey Enter
    $null = Find-Entry CommentText
    Send-AppKey Escape
    Start-Sleep -Milliseconds 450
    $heading.SetFocus()
    Send-AppKey Enter
    Set-Field 'InlineText' 'Discard'
    $hash = (Get-FileHash -LiteralPath $draft).Hash
    Send-AppKey Escape
    Start-Sleep -Milliseconds 300
    if ($hash -ne (Get-FileHash -LiteralPath $draft).Hash) { throw 'Cancelled edit changed disk' }
    # F6 leaves the tools row for the canvas, as from the layout controls below it.
    (Find-Entry 'SelectTool').SetFocus()
    Test-Key F6 Canvas.text
    # Enter presses a focused button even while a drawing tool is active.
    (Find-Entry 'FrameTool').SetFocus()
    Send-AppKey F
    (Find-Entry 'ZoomLabel').SetFocus()
    Send-AppKey Enter
    Invoke-Control Action.Zoomtofit
    Start-Sleep -Milliseconds 500
    if ($hash -ne (Get-FileHash -LiteralPath $draft).Hash) { throw 'Enter on Fit placed a layer' }
    if ((Find-Entry 'Canvas.text').Current.BoundingRectangle.Height -gt $before.Height + 1) { throw 'Enter did not press Fit' }
    Send-AppKey Escape
    function Invoke-LayerAction($id) {
        Invoke-Control LayerButton
        Invoke-Control "Action.$id"
    }
    Invoke-LayerAction Duplicate
    Wait-Design { param($d) ($d.children | Where-Object id -eq frame).children.Count -eq 2 }
    $null = Find-Entry 'Canvas.text-2'
    Open-AppMenu LayerActions
    Invoke-Control Action.Sendbackward
    Wait-Design { param($d) ($d.children | Where-Object id -eq frame).children[0].id -eq 'text-2' }
    $null = Find-Entry 'Canvas.text-2'
    Invoke-Control UndoButton
    Wait-Design { param($d) ($d.children | Where-Object id -eq frame).children[0].id -eq 'text' }
    $null = Find-Entry 'Canvas.text-2'
    Invoke-Control RedoButton
    Wait-Design { param($d) ($d.children | Where-Object id -eq frame).children[0].id -eq 'text-2' }
    Write-Output 'Layer duplicate, reorder and history checks passed.'
    (Find-Entry 'Canvas.text-2').SetFocus()
    Invoke-Control LayerButton
    foreach ($pair in @(@('Ungroup','Select a frame'), @('Sendbackward','Already at back'))) {
        $item = (Find-Entry "Action.$($pair[0])").Current
        if ($item.IsEnabled -or $item.HelpText -ne $pair[1] -or !$item.Name.Contains($pair[1])) {
            throw "Missing disabled reason for $($pair[0]): $($item.Name) $($item.HelpText)"
        }
    }
    Invoke-Control Action.Group
    Wait-Design { param($d) ($d.children | Where-Object id -eq frame).children[0].children.id -eq 'text-2' }
    Invoke-LayerAction Ungroup
    Wait-Design { param($d) ($d.children | Where-Object id -eq frame).children[0].id -eq 'text-2' }
    (Find-Entry 'Canvas.text-2').SetFocus()
    Invoke-LayerAction Moveout
    Wait-Design { param($d) $d.children.id -contains 'text-2' }
    (Find-Entry 'Canvas.text-2').SetFocus()
    Invoke-LayerAction Moveintoframe
    Invoke-Control PrimaryButton
    Wait-Design { param($d) ($d.children | Where-Object id -eq page).children.id -contains 'text-2' }
    Invoke-Control UndoButton
    Wait-Design { param($d) $d.children.id -contains 'text-2' }
    Invoke-Control UndoButton
    Wait-Design { param($d) ($d.children | Where-Object id -eq frame).children.Count -eq 2 }
    Write-Output 'Layer grouping, parenting and disabled reasons passed.'
    (Find-Entry 'Canvas.text-2').SetFocus()
    Send-AppKey F2
    $null = Find-Entry PrimaryButton
    Send-AppKey End
    Send-AppKey Backspace
    Test-Key Tab PrimaryButton
    Send-AppKey Enter
    Wait-Design { param($d) ($d.children | Where-Object id -eq frame).children[0].name -eq 'text-' }
    (Find-Entry 'Canvas.text-2').SetFocus()
    Send-AppKey Delete
    Wait-Design { param($d) ($d.children | Where-Object id -eq frame).children.Count -eq 1 }
    Invoke-Control UndoButton
    Wait-Design { param($d) ($d.children | Where-Object id -eq frame).children[0].name -eq 'text-' }
    Write-Output 'Rename, delete and undo passed.'
    if ($TestClipboard) {
        Add-Type -AssemblyName System.Windows.Forms
        if ([Windows.Forms.Clipboard]::GetDataObject().GetFormats().Length) {
            throw 'Clipboard test needs an empty clipboard.'
        }
        (Find-Entry 'Canvas.text-2').SetFocus()
        Invoke-LayerAction Copy
        Invoke-LayerAction Paste
        Wait-Design { param($d) ($d.children | Where-Object id -eq frame).children.Count -eq 3 }
        $copy = (Get-Content -LiteralPath $draft -Raw | ConvertFrom-Json).children | Where-Object id -eq frame
        $copy = $copy.children | Where-Object { $_.id -notin 'text','text-2' }
        if (!$copy -or $copy.text -ne 'Keyboard card') { throw 'Paste lost text' }
        (Find-Entry "Canvas.$($copy.id)").SetFocus()
        Invoke-LayerAction Cut
        Wait-Design { param($d) ($d.children | Where-Object id -eq frame).children.Count -eq 2 }
        Invoke-LayerAction Paste
        Wait-Design { param($d) ($d.children | Where-Object id -eq frame).children.Count -eq 3 }
        Write-Output 'Copy, paste, cut and paste passed.'
    }
    Invoke-Control AddWidthButton
    Invoke-Control Action.Addmd
    # The new breakpoint inherits its width from the design system.
    Wait-Design { param($d) $null -ne $d.breakpoints.md }
    if ((Find-Entry Width.md).Current.Name -notmatch 'md.*768') { throw 'Missing inherited width' }
    Invoke-Control UndoButton
    Wait-Design { param($d) !$d.breakpoints.md }
    $null = Find-Entry AddWidthButton
    Write-Output 'Added a breakpoint from the canvas and undid it.'
    (Find-Entry SelectTool).SetFocus()
    foreach ($key in 'P','Spacebar','RightArrow','RightArrow','RightArrow','Spacebar','DownArrow','DownArrow','Spacebar','Enter') {
        Send-AppKey $key
        Start-Sleep -Milliseconds 80
    }
    Wait-Design { param($d) $d.children.id -contains 'path' }
    Focus-Property Points
    Invoke-Control Points
    Start-Sleep -Milliseconds 400
    $before = (Get-Content $draft -Raw | ConvertFrom-Json).children | Where-Object id -eq path
    Send-AppKey PageDown
    Send-AppKey RightArrow
    Wait-Design { param($d) ($d.children | Where-Object id -eq path).d -ne $before.d }
    # Another nudge must edit the same anchor after the asynchronous reload.
    $firstEdit = ((Get-Content $draft -Raw | ConvertFrom-Json).children | Where-Object id -eq path).d
    for ($i=0; $i -lt 40; $i++) {
        Start-Sleep -Milliseconds 100
        if ((Find-Entry Status).Current.Name -match 'Point 2 ') { break }
    }
    if ($i -eq 40) { throw 'Active point lost on reload' }
    Send-AppKey RightArrow
    Wait-Design { param($d) ($d.children | Where-Object id -eq path).d -ne $firstEdit }
    Send-AppKey Escape
    Invoke-Control UndoButton
    Wait-Design { param($d) ($d.children | Where-Object id -eq path).d -eq $firstEdit }
    Invoke-Control UndoButton
    Wait-Design { param($d) ($d.children | Where-Object id -eq path).d -eq $before.d }
    Invoke-Control UndoButton
    Wait-Design { param($d) $d.children.id -notcontains 'path' }
    Write-Output 'Keyboard Pen, point selection, edit and undo passed.'
    Write-Output 'Windows screen, frame, inline heading, zoom and cancel checks passed.'
    Write-Output 'Windows keyboard and canvas UIA checks passed.'
} finally {
    if (!$app.HasExited) { Close-TestWindow $app $window }
    if ($app.WaitForExit(5000)) {
        $actual = (Resolve-Path -LiteralPath $folder).Path
        if ($actual -eq $folder -and [IO.Path]::GetDirectoryName($actual) -eq $base) {
            Remove-Item -LiteralPath $actual -Recurse -Force
            if (Test-Path -LiteralPath "$folder-state") {
                $testState = (Resolve-Path -LiteralPath "$folder-state").Path
                if ($testState -eq "$folder-state" -and [IO.Path]::GetDirectoryName($testState) -eq $base) {
                    Remove-Item -LiteralPath $testState -Recurse -Force
                }
            }
        }
    } else {
        Write-Warning "Test window still open. Kept $folder."
    }
}
