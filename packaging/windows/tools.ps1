# Downloads yt-dlp and Deno into a folder, checking each against its checksum.
param([Parameter(Mandatory)][string]$Folder)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$pins = @{}
foreach ($line in Get-Content packaging/tools.env) {
  if ($line -match '^([A-Z0-9_]+)=(.*)$') { $pins[$Matches[1]] = $Matches[2] }
}
New-Item -ItemType Directory -Force $Folder | Out-Null

$release = "https://github.com/yt-dlp/yt-dlp/releases/download/$($pins.YTDLP_VERSION)"
Invoke-WebRequest "$release/yt-dlp.exe" -OutFile "$Folder/yt-dlp.exe"
$hash = (Get-FileHash "$Folder/yt-dlp.exe" -Algorithm SHA256).Hash
if ($hash -ne $pins.YTDLP_WINDOWS_SHA256) { throw "yt-dlp checksum is $hash" }

$archive = Join-Path $env:RUNNER_TEMP 'deno.tgz'
$url = "https://registry.npmjs.org/@deno/win32-x64/-/win32-x64-$($pins.DENO_VERSION).tgz"
Invoke-WebRequest $url -OutFile $archive
$bytes = [System.Security.Cryptography.SHA512]::HashData([System.IO.File]::ReadAllBytes($archive))
$integrity = 'sha512-' + [Convert]::ToBase64String($bytes)
if ($integrity -cne $pins.DENO_WIN32_X64) { throw "Deno checksum is $integrity" }
tar -xzf $archive -C $env:RUNNER_TEMP
Copy-Item (Join-Path $env:RUNNER_TEMP 'package/deno.exe') "$Folder/deno.exe"

$licences = "https://raw.githubusercontent.com/yt-dlp/yt-dlp/$($pins.YTDLP_VERSION)"
Invoke-WebRequest "$licences/THIRD_PARTY_LICENSES.txt" -OutFile "$Folder/yt-dlp-licenses.txt"
Copy-Item packaging/THIRD_PARTY.md $Folder

# Fails here, not on a user's machine, when a helper cannot start.
& "$Folder/yt-dlp.exe" --version
if ($LASTEXITCODE -ne 0) { throw 'yt-dlp does not run' }
& "$Folder/deno.exe" --version
if ($LASTEXITCODE -ne 0) { throw 'Deno does not run' }
