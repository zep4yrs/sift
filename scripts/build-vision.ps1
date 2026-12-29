# Build-time only. The helper uses in-memory RGB and never opens a network listener.
param([string]$Depot = (Join-Path $PSScriptRoot '..\.local\glm'))
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'windows.ps1')
$ProgressPreference='SilentlyContinue'
$tag='b13793'
$archive=Join-Path $Depot 'llama.zip'
foreach ($d in 'include','assets','lib','bin') { [void](New-Item -Path (Join-Path $Depot $d) -ItemType Directory -Force) }
if (!(Test-Path $archive)) {
  Invoke-WebRequest "https://github.com/ggml-org/llama.cpp/releases/download/$tag/llama-$tag-bin-win-cpu-x64.zip" -OutFile $archive -TimeoutSec 180
}
if ((Get-FileHash $archive).Hash -ne 'e99a7a8c4a5e202fc4e6f50c5aee971fbec8d798e76e8627b721b955b195ed08') {throw 'Unexpected runtime digest'}
$src=Join-Path $Depot 'bin'
$dest=Join-Path $Depot 'assets'
$libs=Join-Path $Depot 'lib'
$inc=Join-Path $Depot 'include'
Expand-Archive -LiteralPath $archive -DestinationPath $src -Force
foreach ($f in 'tools/mtmd/mtmd-helper.h','tools/mtmd/mtmd.h','include/llama.h','ggml/include/ggml.h','ggml/include/ggml-cpu.h','ggml/include/ggml-backend.h','ggml/include/ggml-alloc.h','ggml/include/ggml-opt.h','ggml/include/gguf.h'){
  $out=Join-Path $inc ($f.Split('/')[-1])
  if (!(Test-Path $out)){ Invoke-WebRequest "https://raw.githubusercontent.com/ggml-org/llama.cpp/$tag/$f" -OutFile $out -TimeoutSec 45 }
}
foreach ($name in 'llama','mtmd','ggml','ggml-base') {
    $filename="$name.dll"
    $exports= & dumpbin.exe /nologo /exports (Join-Path $src $filename) | ForEach-Object {
        if ($_ -match '^\s+\d+\s+[\dA-F]+\s+[\dA-F]+\s+((?:llama|mtmd|ggml)_[A-Za-z0-9_]+)(?:\s|$)') { $Matches[1] }
    }
    if (!$exports){throw "No C exports for $name"}
    $def=Join-Path $libs "$name.def"
    @("LIBRARY $filename","EXPORTS")+$exports | Set-Content -Encoding ascii -LiteralPath $def
    & lib.exe /nologo /machine:x64 "/def:$def" "/out:$libs\$name.lib"
    if ($LASTEXITCODE -ne 0){ throw 'Import library failed' }
}
Get-ChildItem $src -File | Where-Object Name -Match '^(?:llama|mtmd|ggml|ggml-base|ggml-cpu-[a-z0-9]+|libomp)\.dll$' | Copy-Item -Destination $dest -Force
Copy-Item -LiteralPath (Join-Path $src 'LICENSE-LLVM-OpenMP') -Destination $dest -Force
& cl.exe /nologo /std:c++17 /O2 /utf-8 /MT /EHsc "/I$inc" "/Fo$libs\vision.obj" "/Fe$dest\sift-vision.exe" (Join-Path $PSScriptRoot 'vision.cpp') /link /Brepro /DYNAMICBASE /NXCOMPAT "/LIBPATH:$libs" llama.lib mtmd.lib ggml.lib ggml-base.lib
if ($LASTEXITCODE -ne 0){throw 'Compiling sift-vision failed'}
Write-Output "Built $dest\sift-vision.exe"
