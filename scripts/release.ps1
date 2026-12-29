# Produce portable plus current-user installer. Never launches either build.
param([switch]$Lite,[switch]$IncludeVision,[switch]$Offline)
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'windows.ps1')
$root=(Resolve-Path "$PSScriptRoot\..").Path
Push-Location $root
try{
    if ($Offline){$env:CARGO_NET_OFFLINE='true'}
    $version=(Get-Content 'src-tauri/tauri.conf.json' -Raw|ConvertFrom-Json).version
    $out=Join-Path $root "release\$version"
    if ($Lite){$out=Join-Path $out 'Lite'}
    [void](New-Item -ItemType Directory -Path $out -Force)
    $flags=@('build','--ci','--bundles','nsis','--','--locked')
    if ($Lite){$flags+='--no-default-features'}
    & (Join-Path $root 'node_modules\.bin\tauri.cmd') @flags
    if ($LASTEXITCODE -ne 0){throw 'Tauri build failed'}
    $release=Join-Path $root 'src-tauri\target\release'
    $installer=Join-Path $release "bundle\nsis\拾序 · Sift_${version}_x64-setup.exe"
    $binary=Join-Path $release 'sift.exe'
    if (!(Test-Path -LiteralPath $installer)){throw "Installer missing at $installer"}
    $mb=(Get-Item -LiteralPath $binary).Length/1MB
    if (($Lite -and $mb -gt 20) -or (!$Lite -and $mb -lt 30)){throw "Build flavor mismatch. EXE has $mb MiB"}
    Copy-Item -LiteralPath $binary -Destination (Join-Path $out 'Sift.exe') -Force
    Copy-Item -LiteralPath $installer -Destination (Join-Path $out "拾序-Sift-$version-x64-setup.exe") -Force
    Copy-Item -LiteralPath 'LICENSE' -Destination (Join-Path $out 'LICENSE.txt') -Force
    Copy-Item -LiteralPath 'NOTICE.txt' -Destination $out -Force
    foreach($name in 'THIRD-PARTY.txt','MODELS.md'){
        Copy-Item -LiteralPath (Join-Path 'src-tauri' $name) -Destination $out -Force
    }
    if (Test-Path -LiteralPath 'docs/使用说明.md'){Copy-Item -LiteralPath 'docs/使用说明.md' -Destination $out -Force}
    if($IncludeVision -and !$Lite){
        $pack=Join-Path $out 'Sift-GLM-OCR'
        [void](New-Item -ItemType Directory -Path $pack -Force)
        $files=Get-Content -LiteralPath 'src-tauri/models/vision-b3.tsv' | ForEach-Object {($_ -split '\t')[-1]}
        foreach($name in @($files)+@('LICENSE-llama.cpp.txt','LICENSE-GLM-OCR.txt','LICENSE-LLVM-OpenMP')){
            $source=Join-Path '.local/glm/assets' $name
            Copy-Item -LiteralPath $source -Destination $pack -Force
        }
        Copy-Item -LiteralPath 'src-tauri/MODELS.md' -Destination (Join-Path $pack 'README.md') -Force
        Copy-Item -LiteralPath 'LICENSE' -Destination (Join-Path $pack 'LICENSE-Sift.txt') -Force
        Copy-Item -LiteralPath 'NOTICE.txt' -Destination (Join-Path $pack 'LICENSE-Sift-NOTICE.txt') -Force
    }
    Get-ChildItem $out -File | Where-Object Extension -eq '.exe' | Get-FileHash | ForEach-Object {
        $_.Hash.ToLower()+'  '+[IO.Path]::GetFileName($_.Path)
    } | Set-Content (Join-Path $out 'SHA256SUMS.txt') -Encoding utf8NoBOM
    Get-ChildItem $out -File -Filter '*.exe' | Select-Object FullName,Length
}finally{Pop-Location}
