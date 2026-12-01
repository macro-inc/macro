$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# Lays out the NSIS toolset in tauri-bundler's tools directory the way the
# bundler would after downloading it, so `cargo tauri build` finds it and
# downloads nothing. The bundler's own download has no retry, and GitHub's
# release downloads sometimes answer with an error page or a cut-off body.
# NSIS_URL (a zip unpacking to NSIS_FOLDER), NSIS_TAURI_UTILS_URL and their
# SHA-1s are the bundler's pins; the downloads are kept in
# ~/.cache/tauri-nsis, which the pull request build caches between runs.

$cache = Join-Path $env:USERPROFILE '.cache/tauri-nsis'
New-Item -ItemType Directory -Force -Path $cache | Out-Null

function Test-Sha1([string] $Path, [string] $Sha1) {
  (Test-Path -LiteralPath $Path -PathType Leaf) -and
    (Get-FileHash -LiteralPath $Path -Algorithm SHA1).Hash -eq $Sha1
}

# Puts $Url at $Path unless the cache already holds a file with its SHA-1,
# downloading again until the checksum matches.
function Get-Verified([string] $Url, [string] $Sha1, [string] $Path) {
  if (Test-Sha1 $Path $Sha1) {
    Write-Output "$(Split-Path -Leaf $Path) from the cache"
    return
  }
  $partial = "$Path.partial"
  $attempts = 6
  for ($attempt = 1; $attempt -le $attempts; $attempt++) {
    try {
      Invoke-WebRequest -Uri $Url -OutFile $partial -MaximumRetryCount 3 -RetryIntervalSec 5
      if (Test-Sha1 $partial $Sha1) {
        Move-Item -Force -LiteralPath $partial -Destination $Path
        Write-Output "Downloaded $Url"
        return
      }
      $actual = (Get-FileHash -LiteralPath $partial -Algorithm SHA1).Hash
      $size = (Get-Item -LiteralPath $partial).Length
      Write-Warning "Attempt ${attempt}: $Url gave $size bytes with SHA-1 $actual, expected $Sha1"
    } catch {
      Write-Warning "Attempt ${attempt}: $Url failed: $_"
    }
    if ($attempt -lt $attempts) { Start-Sleep -Seconds ([Math]::Min(60, 5 * [Math]::Pow(2, $attempt - 1))) }
  }
  throw "Could not download $Url with SHA-1 $Sha1"
}

$zip = Join-Path $cache "$env:NSIS_FOLDER.zip"
$dll = Join-Path $cache 'nsis_tauri_utils.dll'
Get-Verified $env:NSIS_URL $env:NSIS_SHA1 $zip
Get-Verified $env:NSIS_TAURI_UTILS_URL $env:NSIS_TAURI_UTILS_SHA1 $dll

# The bundler's tools directory is dirs::cache_dir()\tauri, the LocalAppData
# known folder.
$tools = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'tauri'
$nsis = Join-Path $tools 'NSIS'
$unpacked = Join-Path $tools $env:NSIS_FOLDER
foreach ($stale in @($nsis, $unpacked)) {
  if (Test-Path -LiteralPath $stale) { Remove-Item -Recurse -Force -LiteralPath $stale }
}
New-Item -ItemType Directory -Force -Path $tools | Out-Null
Expand-Archive -LiteralPath $zip -DestinationPath $tools
Move-Item -LiteralPath $unpacked -Destination $nsis
$additional = Join-Path $nsis 'Plugins/x86-unicode/additional'
New-Item -ItemType Directory -Force -Path $additional | Out-Null
Copy-Item -LiteralPath $dll -Destination (Join-Path $additional 'nsis_tauri_utils.dll')

# The bundler's NSIS_REQUIRED_FILES: with one missing it deletes the directory
# and downloads NSIS again.
$required = @(
  'makensis.exe',
  'Bin/makensis.exe',
  'Stubs/lzma-x86-unicode',
  'Stubs/lzma_solid-x86-unicode',
  'Plugins/x86-unicode/additional/nsis_tauri_utils.dll',
  'Include/MUI2.nsh',
  'Include/FileFunc.nsh',
  'Include/x64.nsh',
  'Include/nsDialogs.nsh',
  'Include/WinMessages.nsh',
  'Include/Win/COM.nsh',
  'Include/Win/Propkey.nsh',
  'Include/Win/RestartManager.nsh'
)
$missing = @($required | Where-Object { -not (Test-Path -LiteralPath (Join-Path $nsis $_) -PathType Leaf) })
if ($missing.Count -gt 0) { throw "$env:NSIS_URL lacks files the bundler requires: $($missing -join ', ')" }
Write-Output "NSIS ready at $nsis"
