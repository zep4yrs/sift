# Dot-source from PowerShell. Only this process and its children see these paths.
$ErrorActionPreference = 'Stop'
$vswhere = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Microsoft Visual Studio\Installer\vswhere.exe'
if (!(Test-Path $vswhere)) { throw 'Visual Studio Build Tools with MSVC x64 are required.' }
$vs = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (!$vs) { throw 'No MSVC toolset found.' }
$vc = (Get-ChildItem -Directory -Path "$vs\VC\Tools\MSVC\*" | Sort-Object Name -Descending | Select-Object -First 1).FullName
$packages = Join-Path $PSScriptRoot '..\.local\sdk'
if (Test-Path -LiteralPath "$packages\microsoft.windows.sdk.cpp.x64\c\um\x64\kernel32.lib") {
    $kit = (Resolve-Path -LiteralPath "$packages\microsoft.windows.sdk.cpp\c").Path
    $libroot = (Resolve-Path -LiteralPath "$packages\microsoft.windows.sdk.cpp.x64\c").Path
    $version = (Get-ChildItem -Path "$kit\Include\10.*" -Directory | Sort-Object Name -Descending | Select-Object -First 1).Name
} else {
    $kit = Get-ItemPropertyValue 'HKLM:\SOFTWARE\Microsoft\Windows Kits\Installed Roots' KitsRoot10
    $version = (Get-ChildItem -Path "$kit\Include\10.*" -Directory | Sort-Object Name -Descending | Select-Object -First 1).Name
    $libroot = "$kit\Lib\$version"
}
$inc = "$kit\Include\$version"
$env:PATH = "$vc\bin\Hostx64\x64;$kit\bin\$version\x64;" + $env:PATH
$env:LIB = "$vc\lib\x64;$libroot\um\x64;$libroot\ucrt\x64"
$env:INCLUDE = "$vc\include;$inc\ucrt;$inc\shared;$inc\um;$inc\winrt;$inc\cppwinrt"
$env:WindowsSdkDir = "$kit\"
$env:WindowsSDKVersion = "$version\"
$env:VCToolsInstallDir = "$vc\"
$env:VCINSTALLDIR = "$vs\VC\"
$env:VisualStudioVersion = '17.0'
$env:VSCMD_ARG_TGT_ARCH = 'x64'
$env:VSCMD_ARG_HOST_ARCH = 'x64'
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER = "$vc\bin\Hostx64\x64\link.exe"
$env:CARGO_BUILD_JOBS='8'
$env:RC = "$kit\bin\$version\x64\rc.exe"
