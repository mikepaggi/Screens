# Builds the Rust core as a DLL, then the Windows app, and copies the DLL
# beside it. Mirrors apps/mac/build.sh.
#   ./build.ps1            build
#   ./build.ps1 run [dir]  build and open a project (default: the starter example)
$ErrorActionPreference = 'Stop'
$project = if ($args.Length -gt 1) { (Resolve-Path -LiteralPath $args[1]).Path } else { Join-Path $PSScriptRoot '..\..\examples\starter.screens' }

# The core, without the metal feature: that is macOS only.
cargo build --release -p screens-ffi --manifest-path (Join-Path $PSScriptRoot '..\..\Cargo.toml')

if ($LASTEXITCODE -ne 0) { throw 'Rust build failed' }

dotnet build (Join-Path $PSScriptRoot 'Screens.csproj') -c Release --nologo
if ($LASTEXITCODE -ne 0) { throw 'Windows build failed' }

$out = Join-Path $PSScriptRoot 'bin\Release\net8.0-windows10.0.19041.0\win-x64'
Copy-Item (Join-Path $PSScriptRoot '..\..\target\release\screens_ffi.dll') $out -Force

if ($args[0] -eq 'run') {
    Start-Process (Join-Path $out 'Screens.exe') -ArgumentList ('"{0}"' -f $project)
}
