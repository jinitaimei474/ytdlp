param([string]$Version='0.3.4', [string]$ReleaseDirectory='')
$appRoot=Split-Path $PSScriptRoot -Parent
$root=Split-Path (Split-Path $appRoot -Parent) -Parent
$out=if($ReleaseDirectory){Join-Path $root $ReleaseDirectory}else{Join-Path $root "releases/windows-v$Version"}
New-Item -ItemType Directory -Force $out | Out-Null
Add-Type -AssemblyName System.IO.Compression.FileSystem
function Add-SourceTree($archive,[string]$folder,[string]$prefix){
 foreach($item in Get-ChildItem -LiteralPath $folder -Force){
  if($item.PSIsContainer){
   if($item.Name -in @('node_modules','target','dist','test-results','playwright-report','.git','bin','qa','edge-extension')){continue}
   Add-SourceTree $archive $item.FullName ($prefix+$item.Name+'/')
  }elseif($item.Extension -notin @('.log','.sqlite3','.exe','.zip')){
   [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive,$item.FullName,$prefix+$item.Name,[IO.Compression.CompressionLevel]::Optimal)|Out-Null
  }
 }
}
$source=Join-Path $out "Flow-Video-$Version-source.zip"
if(Test-Path -LiteralPath $source){throw 'Source archive already exists; use a fresh release output'}
$zip=[IO.Compression.ZipFile]::Open($source,[IO.Compression.ZipArchiveMode]::Create)
try{
 Add-SourceTree $zip $appRoot 'apps/desktop/'
 Add-SourceTree $zip (Join-Path $root 'docs') 'docs/'
 [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip,(Join-Path $root 'docs/qa/download-diagnostics-acceptance.md'),'docs/qa/download-diagnostics-acceptance.md')|Out-Null
 [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip,(Join-Path $root 'docs/qa/v034-verify-install.mjs'),'docs/qa/v034-verify-install.mjs')|Out-Null
 [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip,(Join-Path $root 'docs/qa/edge-login-acceptance.md'),'docs/qa/edge-login-acceptance.md')|Out-Null
 [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip,(Join-Path $root 'docs/qa/site-failures-2026-10-22.md'),'docs/qa/site-failures-2026-10-22.md')|Out-Null
 [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip,(Join-Path $root 'docs/qa/download-options-acceptance.md'),'docs/qa/download-options-acceptance.md')|Out-Null
 [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip,(Join-Path $root 'docs/qa/folder-open-fix.md'),'docs/qa/folder-open-fix.md')|Out-Null
 [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip,(Join-Path $root 'docs/qa/fragment-concurrency-acceptance.md'),'docs/qa/fragment-concurrency-acceptance.md')|Out-Null
 [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip,(Join-Path $root 'docs/qa/ui-refinement-acceptance.md'),'docs/qa/ui-refinement-acceptance.md')|Out-Null
 [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip,(Join-Path $root 'docs/qa/ui-v033-audit.mjs'),'docs/qa/ui-v033-audit.mjs')|Out-Null
}finally{$zip.Dispose()}
Compress-Archive -LiteralPath (Join-Path $appRoot 'extensions/edge') -DestinationPath (Join-Path $out "Flow-Video-$Version-edge-extension.zip")
Get-ChildItem -LiteralPath $out -File | Where-Object {$_.Extension -in @('.exe','.zip')} | ForEach-Object { $hash=Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256; '{0}  {1}' -f $hash.Hash.ToLowerInvariant(),$_.Name } | Set-Content (Join-Path $out 'SHA256SUMS.txt')
