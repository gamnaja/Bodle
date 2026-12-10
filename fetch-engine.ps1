# Downloads the playback engine (libmpv-2.dll) from the official mpv Windows build mirror,
# checks its SHA-256 and puts it in vendor\. The DLL is not stored in the repository (it is over 100 MB).
$ErrorActionPreference = 'Stop'
$EngineUrl = 'https://sourceforge.net/projects/mpv-player-windows/files/libmpv/mpv-dev-x86_64-20261108-git-55d3feb45c.7z/download'
$EngineSha256 = '7C147CB7CEABA717414E782EF4398DE728F679DB6E86DAAA8AEB175670CB7994'
$DllSha256 = 'CD99C0F06ABD0090A4D216F24755AEFA2D7CC594B623959DCE961DC52333CD46'

$root = $PSScriptRoot
$work = Join-Path $root 'out\engine'
New-Item -ItemType Directory -Force $work | Out-Null
$archive = Join-Path $work 'mpv-dev.7z'
if (-not (Test-Path $archive) -or (Get-FileHash $archive -Algorithm SHA256).Hash -ne $EngineSha256) {
    Write-Host "Downloading $EngineUrl"
    & curl.exe -sSL -o $archive $EngineUrl
    if ($LASTEXITCODE -ne 0) { throw "Download failed ($LASTEXITCODE)" }
}
$hash = (Get-FileHash $archive -Algorithm SHA256).Hash
if ($hash -ne $EngineSha256) { throw "Unexpected engine archive ($hash)" }

# Windows' own tar (bsdtar) reads .7z.
& (Join-Path $env:WINDIR 'System32\tar.exe') -xf $archive -C $work libmpv-2.dll
if ($LASTEXITCODE -ne 0) { throw 'Could not extract libmpv-2.dll (tar.exe needs Windows 10 1803 or later)' }
$dll = Join-Path $work 'libmpv-2.dll'
$dllHash = (Get-FileHash $dll -Algorithm SHA256).Hash
if ($dllHash -ne $DllSha256) { throw "Unexpected libmpv-2.dll ($dllHash)" }

$vendor = Join-Path $root 'vendor'
New-Item -ItemType Directory -Force $vendor | Out-Null
Copy-Item $dll (Join-Path $vendor 'libmpv-2.dll') -Force
Write-Host "vendor\libmpv-2.dll ready (SHA-256 $dllHash)"
