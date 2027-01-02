# No installation unless explicitly requested from a disposable account.
[CmdletBinding(DefaultParameterSetName='Check')]
param(
    [Parameter(Mandatory)][string]$Older,
    [Parameter(Mandatory)][string]$Newer,
    [string]$ExpectedPublisher,
    [Parameter(ParameterSetName='Rehearse',Mandatory)][switch]$Rehearse,
    [Parameter(ParameterSetName='Install',Mandatory)][switch]$InstallInDisposableAccount,
    [Parameter(ParameterSetName='Install',Mandatory)][string]$DisposableUser
)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/installer-checks.ps1"

$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
# WindowsIdentity.Groups omits deny-only groups in a filtered admin token.
$groups = & "$env:SystemRoot\System32\whoami.exe" /groups /fo csv /nh
if ($LASTEXITCODE -or !$groups) { throw 'Cannot determine account type' }
$account = if ($groups -match '"S-1-5-32-544"') { 'administrator' } else { 'standard' }
$mode = $PSCmdlet.ParameterSetName
$report = [ordered]@{
    mode = $mode
    utc = [DateTime]::UtcNow.ToString('o')
    windows = [Environment]::OSVersion.Version.ToString()
    account = $account
    packages = @()
    checks = @()
    leftovers = @()
    result = 'failed'
}

function Get-PackageStem($directory) {
    $item = Get-Item -LiteralPath $directory
    Join-Path $item.FullName $item.Name
}

function Test-ProjectLaunch($link, $exe, $package, $project, $note, [switch]$Edit) {
    # Keep shell and UI Automation handles scoped to a single app lifetime.
    $operation = if ($Edit) { "Save" } else { "Read" }
    & "$PSHOME\pwsh.exe" -NoProfile -File "$PSScriptRoot/installer-ui.ps1" $link $exe $package.ExecutableHash $project $note $operation
    if ($LASTEXITCODE) { throw 'Shortcut test failed' }
}

function Invoke-Rehearsal {
    foreach ($index in 0,1) {
        $package = $report.packages[$index]
        $root = "$work\app$index"
        $link = "$work\test$index.lnk"
        $exe = "$root\Screens.exe"
        Invoke-Check "ZIP $index temporary shortcut, $(if ($index) {'reopen note'} else {'save note'})" {
            [IO.Compression.ZipFile]::ExtractToDirectory("$($stems[$index]).zip",$root)
            $shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut($link)
            $shortcut.TargetPath = $exe
            $shortcut.WorkingDirectory = $root
            $shortcut.Save()
            Test-ProjectLaunch $link $exe $package $project $note -Edit:(!$index)
        }
        if (!$index) { $snapshot = Get-ProjectSnapshot $project }
    }
    Invoke-Check 'Project unchanged after ZIP reopen' { Assert-ProjectIntact $project $snapshot }
}

$id = [guid]::NewGuid()
$outputDir = New-Item -Type Directory -Force "$PSScriptRoot/bin"
$destination = Join-Path $outputDir.FullName "installer-$id.json"
$base = [IO.Path]::GetFullPath([IO.Path]::GetTempPath()).TrimEnd('\')
$work = $null
try {
    $stems = @((Get-PackageStem $Older),(Get-PackageStem $Newer))
    foreach ($directory in $Older,$Newer) {
        Invoke-Check 'Checksums, MSI metadata, signatures and matching ZIP payload' {
            $report.packages += & "$PSScriptRoot/package.ps1" -PackageDir $directory -PassThru -ExpectedPublisher $ExpectedPublisher
        }
    }
    Invoke-Check 'Increasing versions and distinct product codes' {
        Assert-PackagePair $report.packages[0] $report.packages[1]
        if ($ExpectedPublisher -and $report.packages[1].Signing -ne 'timestamped') {
            throw 'Expected a signed upgrade candidate'
        }
    }
    if ($Rehearse -or $InstallInDisposableAccount) {
        $work = (New-Item -Type Directory -Path "$base\Screens lifecycle $id").FullName
        $project = "$work\starter.screens"
        $note = "Installer test $id"
        Copy-Item -LiteralPath "$PSScriptRoot/../../../examples/starter.screens" -Destination $project -Recurse
        if ($Rehearse) {
            Invoke-Rehearsal
        } else {
            . "$PSScriptRoot/installer-live.ps1"
            Invoke-Lifecycle
        }
    }
    $report.result = 'passed'
} finally {
    if (!$InstallInDisposableAccount -or !($report.checks.expected -contains 'install succeeds')) {
        $report.checks += @{ expected = 'Installed Start launch, upgrade, downgrade and uninstall'; observed = 'skipped' }
    }
    if (!$ExpectedPublisher) {
        $report.checks += @{ expected = 'Signed candidate with expected publisher'; observed = 'skipped' }
    }
    if ($work) {
        try {
            if ((Resolve-Path -LiteralPath $work).Path -ne "$base\Screens lifecycle $id") { throw 'Unexpected path' }
            Remove-Item -LiteralPath $work -Recurse -Force
        } catch {
            $report.leftovers += 'temporary workspace'
            $report.result = 'failed'
        }
    }
    $report | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $destination
    Write-Host "Report saved to $destination"
}
if ($report.result -ne 'passed') { throw 'Check cleanup failed' }
