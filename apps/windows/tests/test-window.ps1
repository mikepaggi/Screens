using namespace System.Windows.Automation
# Process.MainWindowHandle can identify an empty helper window on another desktop.
function Wait-TestWindow($process) {
    $owner = [PropertyCondition]::new([AutomationElement]::ProcessIdProperty,$process.Id)
    $class = [PropertyCondition]::new([AutomationElement]::ClassNameProperty,'WinUIDesktopWin32WindowClass')
    $condition = [AndCondition]::new($owner,$class)
    for ($i=0; $i -lt 60 -and !$process.HasExited; $i++) {
        $element = [AutomationElement]::RootElement.FindFirst([TreeScope]::Children,$condition)
        if ($element -and !$element.Current.BoundingRectangle.IsEmpty) { return $element }
        Start-Sleep -Milliseconds 200
    }
    throw 'Screens did not open a WinUI test window'
}

function Close-TestWindow($process, $element) {
    if ($process.HasExited) { return }
    if ($element -and $element.Current.ProcessId -eq $process.Id) {
        $element.GetCurrentPattern([WindowPattern]::Pattern).Close()
    } else {
        $null = $process.CloseMainWindow()
    }
}
