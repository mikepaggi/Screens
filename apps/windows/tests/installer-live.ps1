# Loaded only by installer.ps1 in Install mode. Never remove files from the
# install directory directly or uninstall by display name or upgrade family.
function Get-ScreensInventory {
    $entries = @(
        foreach ($hive in 'HKCU','HKLM') {
            foreach ($prefix in 'Software','Software\WOW6432Node') {
                $key = "$($hive):\$prefix\Microsoft\Windows\CurrentVersion\Uninstall"
                if (!(Test-Path -LiteralPath $key)) { continue }
                foreach ($item in Get-ChildItem -LiteralPath $key) {
                    if ($item.GetValue('DisplayName') -eq 'Screens' -or $item.PSChildName -in $codes) {
                        "$($item.PSChildName):$($item.GetValue('DisplayVersion'))"
                    }
                }
            }
        }
    )
    $links = @(
        foreach ($location in 'Programs','CommonPrograms') {
            $folder = [Environment]::GetFolderPath($location)
            if (!$folder) { throw 'Start menu unavailable' }
            Get-ChildItem -LiteralPath $folder -Filter 'Screens*.lnk' -File -Recurse -Force |
                ForEach-Object FullName
        }
    )
    # The uninstall display entry can be in HKLM even for a per-user MSI.
    # Ask MSI for current-user and machine registrations (7), then require
    # exactly one unmanaged per-user registration (2) with our token's SID.
    $perUser = @(
        foreach ($code in $codes) {
            $registrations = @($installer.ProductsEx($code,'',7))
            if ($registrations.Count -eq 1 -and $registrations[0].Context() -eq 2 -and
                $registrations[0].UserSid() -eq $identity.User.Value) { $code }
        }
    )
    [pscustomobject]@{
        PerUser = $perUser
        Products = @($installer.RelatedProducts('{66BE634F-616D-4169-8255-F6DB746E5243}'))
        Entries = $entries
        Links = $links
        Directory = Test-Path -LiteralPath $installDir
        Marker = Test-Path -LiteralPath 'HKCU:\Software\Screens'
        Running = [bool](Get-Process -Name Screens -ErrorAction SilentlyContinue)
    }
}

function Invoke-TestMsi($index, $action) {
    $package = $report.packages[$index]
    $path = "$($stems[$index]).msi"
    $log = "$work\$action.log"
    if ($action -eq 'remove') {
        $arguments = "/x $($package.ProductCode)"
    } else {
        if ((Get-FileHash -LiteralPath $path).Hash -ne $package.SHA256.msi) { throw 'MSI changed' }
        $arguments = '/i "{0}"' -f $path
    }
    $result = Start-Process "$env:SystemRoot\System32\msiexec.exe" -WindowStyle Hidden -Wait -PassThru -ArgumentList (
        $arguments + ' /qn /norestart /L*v "{0}"' -f $log)
    $report.checks[-1].exitCode = $result.ExitCode
    if ($action -eq 'downgrade') {
        Assert-DowngradeBlocked $result.ExitCode (Get-Content -Raw -LiteralPath $log)
    } elseif ($result.ExitCode) {
        throw "MSI $action failed ($($result.ExitCode))"
    }
}

function Invoke-Lifecycle {
    $installer = New-Object -ComObject WindowsInstaller.Installer
    $codes = $report.packages.ProductCode
    $installDir = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'Programs\Screens'
    $link = Join-Path ([Environment]::GetFolderPath('Programs')) 'Screens.lnk'
    $exe = Join-Path $installDir 'Screens.exe'
    Invoke-Check 'Confirmed disposable standard user, no existing Screens' {
        if (!$InstallInDisposableAccount -or $DisposableUser -ne $identity.Name -or
            ![Environment]::Is64BitProcess -or ![Environment]::UserInteractive) {
            throw 'Check disposable account name and interactive 64-bit shell'
        }
        Assert-EmptyProfile $account (Get-ScreensInventory)
        foreach ($code in $codes) {
            if ($installer.ProductState($code) -ne -1) { throw 'Product already known' }
        }
    }

    Invoke-InstallerSequence
}
