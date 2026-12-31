param([switch]$Ui,[switch]$Vision,[switch]$Offline,[switch]$ReleaseArtifacts,[switch]$Scale,[switch]$Upgrade,[switch]$Install)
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
    Invoke-SiftCheck 'node.exe' @('--test','tests/library.test.mjs')
    Invoke-SiftCheck 'npm.cmd' @('run','build')
    Invoke-SiftCheck 'cargo.exe' (@('fmt')+$manifest+@('--','--check'))
    Invoke-SiftCheck 'cargo.exe' (@('clippy','--locked','--all-targets')+$manifest+@('--','-D','warnings'))
    $flags=@('test','--locked')+$manifest
    Invoke-SiftCheck 'cargo.exe' $flags
    if ($Vision){Invoke-SiftCheck 'cargo.exe' ($flags+@('--lib','glm_offline_full_suggestion_and_no_write','--','--ignored'))}
    if ($Scale){Invoke-SiftCheck 'cargo.exe' ($flags+@('--release','--lib','physical_scale_preview_move_restore','--','--ignored','--nocapture'))}
    Invoke-SiftCheck 'cargo.exe' (@('test','--locked','--lib','--no-default-features')+$manifest)
    if($Ui -or $Upgrade -or $Install){Invoke-SiftCheck 'cargo.exe' (@('build','--locked','--features','custom-protocol')+$manifest)}
    if($Upgrade){
        Invoke-SiftCheck 'python.exe' @('tests/upgrade.py')
        Invoke-SiftCheck 'python.exe' @('tests/upgrade_guide.py')
    }
    if($Ui){
        Invoke-SiftCheck 'python.exe' @('tests/home_layout.py')
        $cases=@('compact','misgroup','onboarding','full','stress','background','recall','twins','many','habits','media','installer_error','guide','autosort','preview','selection','undo_failed')
        if($Vision){$cases+='ai'}
        foreach ($case in $cases){
            Invoke-SiftCheck 'python.exe' @('tests/desktop.py','--case',$case)
        }
    }
    if($Install){Invoke-SiftCheck 'python.exe' @('tests/desktop.py','--case','installer')}
    if($ReleaseArtifacts){Invoke-SiftCheck 'python.exe' @('tests/release_smoke.py')}
}finally{Pop-Location}
