$ErrorActionPreference = 'Stop'
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (!$vs) { throw 'Install Visual Studio C++ tools and Windows SDK' }
& "$vs\Common7\Tools\Launch-VsDevShell.ps1" -Arch amd64 -HostArch amd64 -SkipAutomaticLocation
$null = New-Item -Force -Type Directory "$PSScriptRoot/bin"
Push-Location "$PSScriptRoot/bin"
try {
    cl.exe /nologo /EHsc /std:c++20 /permissive- /W4 ../access-probe.cpp windowsapp.lib user32.lib gdi32.lib oleaut32.lib ole32.lib
    if ($LASTEXITCODE) { throw 'Could not build UI Automation probe' }
} finally { Pop-Location }
