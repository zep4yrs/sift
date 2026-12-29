param([switch]$Ui,[switch]$Vision,[switch]$Offline,[switch]$ReleaseArtifacts)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'windows.ps1')
Push-Location (Join-Path $PSScriptRoot '..')
function Invoke-SiftCheck([string]$Program,[string[]]$Flags){
    & $Program @Flags
    if ($LASTEXITCODE -ne 0){throw "$Program exited with $LASTEXITCODE"}
}
try{
    if ($Offline){$env:CARGO_NET_OFFLINE='true'}
    $manifest=@('--manifest-path','src-tauri/Cargo.toml')
    Invoke-SiftCheck 'npm.cmd' @('run','build')
    Invoke-SiftCheck 'cargo.exe' (@('fmt')+$manifest+@('--','--check'))
    Invoke-SiftCheck 'cargo.exe' (@('clippy','--locked','--all-targets')+$manifest+@('--','-D','warnings'))
    $flags=@('test','--locked')+$manifest
    if ($Vision){$flags+=@('--','--include-ignored')}
    Invoke-SiftCheck 'cargo.exe' $flags
    Invoke-SiftCheck 'cargo.exe' (@('test','--locked','--lib','--no-default-features')+$manifest)
    if($Ui){
        Invoke-SiftCheck 'cargo.exe' (@('build','--locked','--features','custom-protocol')+$manifest)
        $cases=@('compact','misgroup','onboarding','full','stress')
        if($Vision){$cases+='ai'}
        foreach ($case in $cases){
            Invoke-SiftCheck 'python.exe' @('tests/desktop.py','--case',$case)
        }
    }
    if($ReleaseArtifacts){Invoke-SiftCheck 'python.exe' @('tests/release_smoke.py')}
}finally{Pop-Location}
