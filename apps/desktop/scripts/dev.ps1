param([ValidateSet('dev','build','test')][string]$Mode='dev')
$appRoot=Split-Path $PSScriptRoot -Parent
$workspace=Split-Path (Split-Path $appRoot -Parent) -Parent
$localCargo=Join-Path $workspace '.tools/cargo'
if(Test-Path $localCargo){$env:CARGO_HOME=$localCargo;$env:RUSTUP_HOME=Join-Path $workspace '.tools/rustup';$env:PATH=(Join-Path $localCargo 'bin')+';'+$env:PATH}
Set-Location $appRoot
if($Mode -eq 'test'){npm run test:unit}else{npm run "tauri:$Mode"}
exit $LASTEXITCODE
