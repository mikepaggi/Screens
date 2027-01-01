# Administrative extraction does not register the product or create shortcuts.
param([Parameter(Mandatory)][string]$PackageDir, [switch]$Interactive)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$dir = Get-Item -LiteralPath $PackageDir
$stem = Join-Path $dir.FullName $dir.Name
$hashes = Get-Content -LiteralPath "$stem.sha256"
foreach ($ext in 'msi','zip') {
    $hash = Get-FileHash -LiteralPath "$stem.$ext"
    if ($hashes -notcontains "$($hash.Hash)  $($dir.Name).$ext") { throw "Bad $ext checksum" }
}

$installer = New-Object -ComObject WindowsInstaller.Installer
$database = $installer.OpenDatabase("$stem.msi", 0)
function Read-InstallerValue($query) {
    $view = $database.OpenView($query)
    $null = $view.Execute()
    $record = $view.Fetch()
    if ($record) { $record.StringData(1) }
    $null = $view.Close()
}
$version = Read-InstallerValue "SELECT Value FROM Property WHERE Property='ProductVersion'"
if (!$dir.Name.StartsWith("Screens-$version-win-x64")) { throw 'Wrong installer version' }
if ((Read-InstallerValue "SELECT Value FROM Property WHERE Property='ALLUSERS'")) {
    throw 'Expected a per-user installer'
}
if ((Read-InstallerValue 'SELECT Target FROM Shortcut') -ne '[INSTALLFOLDER]Screens.exe') {
    throw 'Missing Start menu shortcut'
}

function Get-PayloadHashes($root) {
    Get-ChildItem -LiteralPath $root -Recurse -File -Force | ForEach-Object {
        $relative = $_.FullName.Substring($root.Length + 1)
        "$relative $((Get-FileHash -LiteralPath $_.FullName).Hash)"
    }
}

$base = [IO.Path]::GetTempPath().TrimEnd('\')
$work = Join-Path $base ("Screens test " + [guid]::NewGuid())
$null = New-Item -ItemType Directory -Path $work
try {
    $zip = Join-Path $work 'portable'
    [IO.Compression.ZipFile]::ExtractToDirectory("$stem.zip", $zip)
    $target = Join-Path $work 'admin'
    $argsMsi = '/a "{0}.msi" /qn TARGETDIR="{1}"' -f $stem,$target
    $process = Start-Process msiexec.exe -WindowStyle Hidden -ArgumentList $argsMsi -Wait -PassThru
    if ($process.ExitCode) { throw "MSI extraction failed with $($process.ExitCode)" }
    $installed = @(Get-ChildItem -LiteralPath $target -Recurse -Filter Screens.exe)
    if ($installed.Count -ne 1) { throw 'Expected one installed executable' }
    $msi = $installed[0].DirectoryName
    $files = Get-PayloadHashes $zip
    $diff = Compare-Object $files (Get-PayloadHashes $msi)
    if ($diff) { throw "Different payloads: $($diff.InputObject)" }
    if ($files -match '\.pdb |\.WebView2\\|\.pfx ') { throw 'Unexpected development files' }
    foreach ($name in 'Screens.exe','Screens.dll','screens_ffi.dll','Screens.ico','Screens.pri',
            'MainWindow.xbf','App.xbf','coreclr.dll','Microsoft.UI.Xaml.dll','WebView2Loader.dll',
            'vcruntime140.dll','msvcp140.dll','LICENSE-APACHE','LICENSE-MIT') {
        if (!(Test-Path -LiteralPath (Join-Path $zip $name) -PathType Leaf)) { throw "Missing $name" }
    }
    if (!$dir.Name.EndsWith('-unsigned')) {
        foreach ($file in "$stem.msi","$zip\Screens.exe","$zip\Screens.dll","$zip\screens_ffi.dll") {
            $signature = Get-AuthenticodeSignature -LiteralPath $file
            if ($signature.Status -ne 'Valid' -or !$signature.TimeStamperCertificate) {
                throw "Missing or invalid timestamped signature on $file"
            }
        }
    }
    Write-Output "Both packages contain the same $($files.Count) files."
    if ($Interactive) {
        & "$PSScriptRoot\keyboard-ui.ps1" -Exe (Join-Path $zip 'Screens.exe')
        & "$PSScriptRoot\keyboard-ui.ps1" -Platforms -Exe (Join-Path $zip 'Screens.exe')
        & "$PSScriptRoot\keyboard-ui.ps1" -Organization -Exe (Join-Path $zip 'Screens.exe')
        & "$PSScriptRoot\keyboard-ui.ps1" -PhaseTen -Exe (Join-Path $zip 'Screens.exe')
        & "$PSScriptRoot\capture-ui.ps1" -Exe (Join-Path $msi 'Screens.exe')
        & "$PSScriptRoot\capture-ui.ps1" -Batch -Exe (Join-Path $msi 'Screens.exe')
    }
} finally {
    $actual = (Resolve-Path -LiteralPath $work).Path
    if ($actual -eq $work -and (Split-Path $actual -Parent) -eq $base) {
        Remove-Item -LiteralPath $actual -Recurse -Force
    }
}
