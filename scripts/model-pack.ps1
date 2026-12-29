# Optional build-time downloads only. Sift itself never downloads weights.
param([string]$Depot=(Join-Path $PSScriptRoot '..\.local\glm'))
$ErrorActionPreference='Stop'
$ProgressPreference='SilentlyContinue'
. (Join-Path $PSScriptRoot 'windows.ps1')
& (Join-Path $PSScriptRoot 'build-vision.ps1') -Depot $Depot
$dir=Join-Path $Depot 'assets'
$checksums=@{
    'GLM-OCR-Q8_0.gguf'='45bc244a6446aff850521dc41f18bc8d7105ad5f0c2c8c28af04e7cc4f4d50b1'
    'mmproj-GLM-OCR-Q8_0.gguf'='9c4b58e33e316ed142eb5dcb41abec3844d3e6e5dc361ffb782c3fa9d175141f'
}
$rev='65a42de1148dbed2297e922b5dbc7d9b70c36578'
foreach($name in $checksums.Keys){
    $file=Join-Path $dir $name
    if (!(Test-Path $file)){
        Invoke-WebRequest "https://huggingface.co/ggml-org/GLM-OCR-GGUF/resolve/$rev/$name" -OutFile $file -TimeoutSec 1200
    }
    if ((Get-FileHash $file).Hash -ne $checksums[$name]){throw "Unexpected model digest $name"}
}
Invoke-WebRequest 'https://raw.githubusercontent.com/ggml-org/llama.cpp/b13793/LICENSE' -OutFile (Join-Path $dir 'LICENSE-llama.cpp.txt') -TimeoutSec 45
Copy-Item -LiteralPath (Join-Path $PSScriptRoot '..\src-tauri\models\LICENSE-GLM-OCR.txt') -Destination $dir -Force
& cargo run --manifest-path (Join-Path $PSScriptRoot '..\src-tauri\Cargo.toml') --locked --example seal_vision -- $dir
if ($LASTEXITCODE){throw 'Could not create pack manifest'}
Write-Output 'Rebuild Sift to include the new worker digest.'
