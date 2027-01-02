# Checks and lifecycle sequence shared with the no-install regression tests.
function Assert-PackagePair($older, $newer) {
    if ([version]$older.Version -ge [version]$newer.Version -or
        $older.ProductCode -eq $newer.ProductCode) { throw 'Need distinct products in increasing order' }
}

function Assert-EmptyProfile($account, $inventory) {
    if ($account -ne 'standard') { throw 'Requires a standard user' }
    if ($inventory.Products.Count -or $inventory.PerUser.Count -or $inventory.Entries.Count -or $inventory.Links.Count -or
        $inventory.Directory -or $inventory.Marker -or $inventory.Running) {
        throw 'Screens present'
    }
}

function Assert-Installed($inventory, $package, $link) {
    if ($inventory.Products.Count -ne 1 -or $inventory.Products[0] -ne $package.ProductCode -or
        $inventory.PerUser.Count -ne 1 -or $inventory.PerUser[0] -ne $package.ProductCode -or
        $inventory.Entries.Count -ne 1 -or $inventory.Entries[0] -ne "$($package.ProductCode):$($package.Version)" -or
        $inventory.Links.Count -ne 1 -or $inventory.Links[0] -ne $link -or
        !$inventory.Directory -or !$inventory.Marker -or $inventory.Running) {
        throw 'Unexpected installed state'
    }
}

function Assert-DowngradeBlocked($exitCode, $log) {
    if ($exitCode -ne 1603 -or $log -notmatch 'A newer version of Screens is already installed\.') {
        throw 'Expected explicit downgrade refusal'
    }
}

function Get-ProjectSnapshot($project) {
    if (!(Test-Path -LiteralPath "$project\screens\home.json" -PathType Leaf)) { throw 'Project missing' }
    (Get-ChildItem -LiteralPath $project -File -Recurse -Force | Sort-Object FullName | ForEach-Object {
        $_.FullName.Substring($project.Length) + ':' + (Get-FileHash -LiteralPath $_.FullName).Hash
    }) -join "|"
}

function Assert-ProjectIntact($project, $snapshot) {
    if ((Get-ProjectSnapshot $project) -cne $snapshot) { throw 'Project changed' }
}

# The self-test supplies in-memory versions of these operations.
function Invoke-InstallerSequence {
    $owned = @{}
    $snapshot = $null
    try {
        foreach ($step in 'install','upgrade','downgrade') {
            $index = [int]($step -eq 'upgrade')
            $first = $step -eq 'install'
            $package = $report.packages[[int](!$first)]
            $expected = if ($step -eq 'downgrade') { 'downgrade explicitly refused' } else { "$step succeeds" }
            Invoke-Check $expected {
                Invoke-TestMsi $index $step
                if ($step -ne 'downgrade') { $owned[$index] = $true }
            }
            Invoke-Check "After $step one per-user registration and Start link for $($package.Version)" {
                Assert-Installed (Get-ScreensInventory) $package $link
                if ($installer.ProductState($package.ProductCode) -ne 5 -or
                    $installer.ProductInfo($package.ProductCode,'VersionString') -ne $package.Version) {
                    throw 'Incorrect registered version'
                }
            }
            Invoke-Check "After $step launch installed executable from Start and verify note" {
                Test-ProjectLaunch $link $exe $package $project $note -Edit:$first
            }
            if ($first) { $snapshot = Get-ProjectSnapshot $project }
            Invoke-Check "Project intact after $step" { Assert-ProjectIntact $project $snapshot }
        }
    } finally {
        try {
            foreach ($index in 1,0) {
                if ($owned[$index] -and $installer.ProductState($codes[$index]) -eq 5) {
                    Invoke-Check "Remove test product $index" {
                        $inventory = Get-ScreensInventory
                        if ($inventory.Running -or $codes[$index] -notin $inventory.Products -or
                            $codes[$index] -notin $inventory.PerUser -or
                            $installer.ProductInfo($codes[$index],'VersionString') -ne $report.packages[$index].Version) {
                            throw 'Cannot safely remove product'
                        }
                        Invoke-TestMsi $index remove
                    }
                }
            }
        } finally {
            Invoke-Check 'No installation leftovers' {
                $remaining = Get-ScreensInventory
                foreach ($field in 'Products','PerUser','Entries','Links','Directory','Marker','Running') {
                    if ($remaining.$field) { $report.leftovers += $field }
                }
                foreach ($code in $codes) {
                    if ($installer.ProductState($code) -ne -1) { $report.leftovers += 'MSI state' }
                }
                if ($report.leftovers.Count) { throw 'Installation leftovers' }
            }
            if ($snapshot) {
                Invoke-Check 'Project intact after uninstall' { Assert-ProjectIntact $project $snapshot }
            }
        }
    }
}

function Invoke-Check($expected, [scriptblock]$test) {
    $record = [ordered]@{ expected = $expected; observed = 'failed' }
    $report.checks += $record
    try {
        & $test
        $record.observed = 'passed'
    } catch {
        # Never serialize exception text, command lines or installer logs.
        $record.line = $_.InvocationInfo.ScriptLineNumber
        throw
    }
}
