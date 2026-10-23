$ErrorActionPreference='Stop'
$appRoot=Split-Path $PSScriptRoot -Parent
$bin=Join-Path $appRoot 'src-tauri/resources/bin'
$cache=Join-Path $appRoot '.cache'
New-Item -ItemType Directory -Force $bin,$cache | Out-Null
$manifest=Get-Content (Join-Path $appRoot 'src-tauri/resources/engine-manifest.json') -Raw | ConvertFrom-Json
function Get-LockedFile($url,$path,$hash){
 if(Test-Path $path){if((Get-FileHash $path).Hash.ToLower() -eq $hash){return}}
 Invoke-WebRequest $url -UseBasicParsing -OutFile ($path+'.download')
 if((Get-FileHash ($path+'.download')).Hash.ToLower() -ne $hash){throw "SHA256 mismatch: $url; original file retained"}
 Move-Item -LiteralPath ($path+'.download') -Destination $path -Force
}
Get-LockedFile 'https://github.com/yt-dlp/yt-dlp/releases/download/2026.08.19/yt-dlp.exe' (Join-Path $bin 'yt-dlp.exe') $manifest.files.'yt-dlp.exe'.sha256
Get-LockedFile 'https://github.com/denoland/deno/releases/download/v2.9.7/deno-x86_64-pc-windows-msvc.zip' (Join-Path $cache 'deno.zip') 'a0c3101b4158d1dfb7d6a78a7bf0f3de80c96bb423c152beec8beb22786f2238'
Expand-Archive (Join-Path $cache 'deno.zip') $bin -Force
if(!(Test-Path (Join-Path $bin 'ffmpeg.exe')) -or !(Test-Path (Join-Path $bin 'ffprobe.exe'))){
 Get-LockedFile $manifest.source (Join-Path $cache 'ffmpeg.zip') $manifest.ffmpegArchiveSha256
 Expand-Archive (Join-Path $cache 'ffmpeg.zip') (Join-Path $cache 'ffmpeg') -Force
 $package=Get-ChildItem (Join-Path $cache 'ffmpeg') -Directory | Select-Object -First 1
 Copy-Item (Join-Path $package.FullName 'bin/ffmpeg.exe'),(Join-Path $package.FullName 'bin/ffprobe.exe') $bin -Force
}
foreach($name in @('yt-dlp.exe','ffmpeg.exe','ffprobe.exe','deno.exe')){if((Get-FileHash (Join-Path $bin $name)).Hash.ToLower() -ne $manifest.files.$name.sha256){throw "Final binary mismatch: $name"}}
Write-Output 'All bundled engines match the locked manifest.'
