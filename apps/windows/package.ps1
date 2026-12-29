# Build a portable zip and an installer from the same fresh publish.
param(
    [Parameter(Mandatory)][string]$Version,
    [string]$CertificateThumbprint,
    [string]$TimestampUrl
)
$ErrorActionPreference = 'Stop'
if ($Version -cnotmatch '\A(0|[1-9][0-9]{0,2})\.(0|[1-9][0-9]{0,2})\.(0|[1-9][0-9]{0,4})\z' -or
    [int]$Matches[1] -gt 255 -or [int]$Matches[2] -gt 255 -or [int]$Matches[3] -gt 65534) {
    throw 'Expected major.minor.patch, up to 255.255.65534'
}
if ($PSBoundParameters.ContainsKey('CertificateThumbprint') -or $PSBoundParameters.ContainsKey('TimestampUrl')) {
    if ($CertificateThumbprint -notmatch '\A[a-f0-9]{40}\z' -or $TimestampUrl -notmatch '^https?://') {
        throw 'Signing needs a certificate thumbprint and an RFC 3161 timestamp URL'
    }
    $signTool = Get-Item "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" |
        Sort-Object { [version]$_.Directory.Parent.Name } -Descending | Select-Object -First 1
    if (!$signTool) { throw 'Install Windows SDK signing tools' }
}

function Set-ScreensSignature($file) {
    if (!$CertificateThumbprint) { return }
    & $signTool.FullName sign /sha1 $CertificateThumbprint /fd SHA256 /tr $TimestampUrl /td SHA256 $file
    if ($LASTEXITCODE) { throw "Could not sign $file" }
    & $signTool.FullName verify /pa /tw $file
    if ($LASTEXITCODE) { throw "Could not verify $file" }
}

$work = $null
Push-Location $PSScriptRoot
try {
    dotnet tool restore
    if ($LASTEXITCODE) { throw 'WiX restore failed' }
    $work = Join-Path ([IO.Path]::GetTempPath()) ("Screens-" + [guid]::NewGuid())
    $null = New-Item -ItemType Directory -Path $work
    $app = Join-Path $work 'app'
    & .\build.ps1 publish -PublishDir $app -Version $Version
    Copy-Item ..\..\LICENSE-APACHE,..\..\LICENSE-MIT -Destination $app
    $vswhere = Join-Path "${env:ProgramFiles(x86)}" 'Microsoft Visual Studio\Installer\vswhere.exe'
    $crt = & $vswhere -latest -products * -find 'VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT\msvcp140.dll' |
        Sort-Object -Descending | Select-Object -First 1
    if (!$crt) { throw 'Install the Visual C++ x64 redistributable files with Visual Studio' }
    Copy-Item (Join-Path (Split-Path $crt) '*.dll') -Destination $app
    foreach ($name in 'Screens.exe','Screens.dll','screens_ffi.dll') {
        Set-ScreensSignature (Join-Path $app $name)
    }
    $stem = "Screens-$Version-win-x64"
    if (!$CertificateThumbprint) { $stem += '-unsigned' }
    $msi = Join-Path $work "$stem.msi"
    dotnet tool run wix build Installer.wxs -arch x64 -d "Version=$Version" -d "Payload=$app" -pdbtype none -o $msi
    if ($LASTEXITCODE) { throw 'Installer build failed' }
    Set-ScreensSignature $msi
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = Join-Path $work "$stem.zip"
    [IO.Compression.ZipFile]::CreateFromDirectory($app, $zip)
    Get-FileHash -LiteralPath $msi,$zip | ForEach-Object {
        "$($_.Hash)  $([IO.Path]::GetFileName($_.Path))"
    } | Set-Content -Encoding ascii (Join-Path $work "$stem.sha256")
    $dest = New-Item -ItemType Directory -Force -Path "bin\packages\$stem"
    Copy-Item "$work\$stem.*" -Destination $dest.FullName
    Write-Output "Packages in $($dest.FullName)"
} finally {
    Pop-Location
    if ($work -and (Test-Path -LiteralPath $work) -and
        (Resolve-Path -LiteralPath $work).Path -eq $work -and
        (Split-Path $work -Parent) -eq [IO.Path]::GetTempPath().TrimEnd('\')) {
        Remove-Item -LiteralPath $work -Recurse -Force
    }
}
