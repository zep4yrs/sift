# Optional private SDK for a machine that already has MSVC but no usable Windows Kit.
# Everything is kept under this checkout. No installer or system configuration changes.
$ErrorActionPreference='Stop'
$ProgressPreference='SilentlyContinue'
$packages=Join-Path $PSScriptRoot '..\.local\sdk'
[void](New-Item -Force -ItemType Directory -Path $packages)
$version='10.0.26100.7705'
$hashes=@{
  'microsoft.windows.sdk.cpp'='FF455660BEE071A744715A9665666FA29C07681579D3D815959A9EEC5A556424'
  'microsoft.windows.sdk.cpp.x64'='AD6CE90FF94010699D29548B3C2B1E52C89EB81143E2199155D9A5C38001B52B'
}
foreach($name in $hashes.Keys){
    $archive=Join-Path $packages "$name.nupkg"
    if (!(Test-Path $archive)){
        Invoke-WebRequest "https://api.nuget.org/v3-flatcontainer/$name/$version/$name.$version.nupkg" -OutFile $archive -TimeoutSec 600
    }
    if ((Get-FileHash $archive).Hash -ne $hashes[$name]){throw "Unexpected SDK digest for $name"}
    if (!(Test-Path "$packages\$name\c")){
        [IO.Compression.ZipFile]::ExtractToDirectory($archive,(Join-Path $packages $name))
    }
}
