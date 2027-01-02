# Synthetic inventory only. Never load the live installer adapter in CI.
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/installer-checks.ps1"

function Assert-Refused($reason, $action) {
    try { & $action } catch {
        if ($_.Exception.Message -ne $reason) { throw }
        return
    }
    throw "Expected refusal: $reason"
}

$old = @{Version='1.0.9'; ProductCode='old'}
$new = @{Version='1.0.10'; ProductCode='new'}
Assert-PackagePair $old $new
Assert-Refused 'Need distinct products in increasing order' { Assert-PackagePair $new $old }
Assert-Refused 'Need distinct products in increasing order' { Assert-PackagePair $old $old }
Assert-Refused 'Need distinct products in increasing order' {
    Assert-PackagePair $old @{Version='2.0.0'; ProductCode='old'}
}
$empty = @{Products=@(); PerUser=@(); Entries=@(); Links=@(); Directory=$false; Marker=$false; Running=$false}
Assert-EmptyProfile standard $empty
Assert-Refused 'Requires a standard user' { Assert-EmptyProfile administrator $empty }
foreach ($field in $empty.Keys) {
    $dirty = $empty.Clone()
    $dirty[$field] = $true
    Assert-Refused 'Screens present' { Assert-EmptyProfile standard $dirty }
}
$installed = @{
    Products=@('new'); PerUser=@('new'); Entries=@('new:1.0.10'); Links=@('Screens.lnk')
    Directory=$true; Marker=$true; Running=$false
}
Assert-Installed $installed $new Screens.lnk
foreach ($field in 'Products','PerUser','Entries','Links') {
    $duplicate = $installed.Clone()
    $duplicate[$field] += 'stale'
    Assert-Refused 'Unexpected installed state' { Assert-Installed $duplicate $new Screens.lnk }
}
$installed.PerUser = @()
Assert-Refused 'Unexpected installed state' { Assert-Installed $installed $new Screens.lnk }
$installed.PerUser = @('new')
$installed.Entries = @('new:1.0.9')
Assert-Refused 'Unexpected installed state' { Assert-Installed $installed $new Screens.lnk }
$downgradeText = 'A newer version of Screens is already installed.'
Assert-DowngradeBlocked 1603 $downgradeText
Assert-Refused 'Expected explicit downgrade refusal' { Assert-DowngradeBlocked 1603 'Disk full' }
Assert-Refused 'Expected explicit downgrade refusal' { Assert-DowngradeBlocked 0 $downgradeText }
$starter = (Get-Item "$PSScriptRoot/../../../examples/starter.screens").FullName
$snapshot = Get-ProjectSnapshot $starter
Assert-ProjectIntact $starter $snapshot
Assert-Refused 'Project changed' { Assert-ProjectIntact $starter "$snapshot-extra" }

# Exercise the real sequence, including its finally blocks, without COM or msiexec.
function Test-Sequence($fault, $expectedCalls, $failure) {
    $report = @{packages=@([pscustomobject]$old,[pscustomobject]$new); checks=@(); leftovers=@()}
    $codes = $report.packages.ProductCode
    $project = $starter
    $link = 'Screens.lnk'
    $calls = [Collections.Generic.List[string]]::new()
    $installer = [pscustomobject]@{ Current=$null }
    $installer | Add-Member ScriptMethod ProductState {
        param($code)
        if ($this.Current.ProductCode -eq $code) { 5 } else { -1 }
    }
    $installer | Add-Member ScriptMethod ProductInfo { $this.Current.Version }
    function Invoke-TestMsi($index, $action) {
        $calls.Add("$action$index")
        if ($action -eq $fault) { throw 'Synthetic MSI failure' }
        switch ($action) {
            'remove' { $installer.Current = $null }
            'downgrade' { Assert-DowngradeBlocked 1603 $downgradeText }
            default { $installer.Current = $report.packages[$index] }
        }
    }
    function Get-ScreensInventory {
        $active = $installer.Current
        if (!$active) {
            $result = $empty.Clone()
            $result.Directory = $fault -eq 'leftover'
            return $result
        }
        @{
            Products=@($active.ProductCode)
            PerUser=@($active.ProductCode)
            Entries=@("$($active.ProductCode):$($active.Version)")
            Links=@($link); Directory=$true; Marker=$true; Running=$false
        }
    }
    function Test-ProjectLaunch($link, $exe, $package, $project, $note, [switch]$Edit) {
        $calls.Add("launch$($package.ProductCode)$Edit")
        if ($fault -eq 'launch') { throw 'Synthetic launch failure' }
    }
    if ($failure) { Assert-Refused $failure { Invoke-InstallerSequence } }
    else { Invoke-InstallerSequence }
    if (($calls -join ' ') -ne $expectedCalls) { throw "Unexpected sequence $calls" }
    if ($failure -and 'failed' -notin $report.checks.observed) { throw 'Failure not recorded' }
    if ($fault -eq 'leftover' -and 'Directory' -notin $report.leftovers) { throw 'Lost leftover' }
}

$success = 'install0 launcholdTrue upgrade1 launchnewFalse downgrade0 launchnewFalse remove1'
Test-Sequence none $success
Test-Sequence install 'install0' 'Synthetic MSI failure'
Test-Sequence launch 'install0 launcholdTrue remove0' 'Synthetic launch failure'
Test-Sequence upgrade 'install0 launcholdTrue upgrade1 remove0' 'Synthetic MSI failure'
Test-Sequence leftover $success 'Installation leftovers'
$report = @{checks=@()}
Assert-Refused 'private-data' { Invoke-Check 'Synthetic failure' { throw 'private-data' } }
if (($report | ConvertTo-Json -Depth 8) -match 'private-data|[A-Z]:\\') { throw 'Leaked exception or path' }
Write-Output 'Synthetic installer checks passed. No MSI operations.'
