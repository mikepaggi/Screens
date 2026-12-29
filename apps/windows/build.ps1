# Builds the Rust core as a DLL, then the Windows app. Mirrors apps/mac/build.sh.
#   ./build.ps1            build
#   ./build.ps1 run [dir]  build and open a project (default: the starter example)
#   ./build.ps1 -Gpu:$false  build without the optional Direct3D backend
param(
    [ValidateSet('build','run','publish')]$Action = 'build',
    [string]$Project = (Join-Path $PSScriptRoot '..\..\examples\starter.screens'),
    [string]$PublishDir,
    [string]$Version,
    [switch]$Gpu = $true
)
$ErrorActionPreference = 'Stop'

# The core, without the metal feature: that is macOS only.
$features = @()
if ($Gpu) { $features = @('--features', 'screens-ffi/d3d') }
cargo build --locked --release -p screens-ffi @features --manifest-path (Join-Path $PSScriptRoot '..\..\Cargo.toml')

if ($LASTEXITCODE -ne 0) { throw 'Rust build failed' }

$app = Join-Path $PSScriptRoot 'Screens.csproj'
if ($Action -eq 'publish') {
    if (!$PublishDir -or !$Version) { throw 'Publish needs -PublishDir and -Version' }
    dotnet publish $app -c Release --self-contained true -r win-x64 -o $PublishDir "-p:Version=$Version" -p:DebugType=None
} else {
    dotnet build $app -c Release --nologo
}
if ($LASTEXITCODE -ne 0) { throw 'Windows build failed' }

$out = Join-Path $PSScriptRoot 'bin\Release\net8.0-windows10.0.19041.0\win-x64'
if ($Action -eq 'run') {
    $project = (Resolve-Path -LiteralPath $Project).Path
    Start-Process (Join-Path $out 'Screens.exe') -ArgumentList ('"{0}"' -f $project)
}
