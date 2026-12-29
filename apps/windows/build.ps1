# Builds the Rust core as a DLL, then the Windows app, and copies the DLL
# beside it. Mirrors apps/mac/build.sh.
#   ./build.ps1            build
#   ./build.ps1 run [dir]  build and open a project (default: the starter example)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

# The core, without the metal feature: that is macOS only.
cargo build --release -p screens-ffi --manifest-path (Join-Path $PSScriptRoot '..\..\Cargo.toml')

dotnet build -c Release --nologo

$out = Join-Path $PSScriptRoot 'bin\Release\net8.0-windows10.0.19041.0\win-x64'
Copy-Item (Join-Path $PSScriptRoot '..\..\target\release\screens_ffi.dll') $out -Force

if ($args[0] -eq 'run') {
    $project = if ($args.Length -gt 1) { $args[1] } else { (Join-Path $PSScriptRoot '..\..\examples\starter.screens') }
    Start-Process (Join-Path $out 'Screens.exe') -ArgumentList $project
}
