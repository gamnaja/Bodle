$ErrorActionPreference = 'Stop'
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
$root = $PSScriptRoot
Set-Location $root
cargo build --release
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$exe = Join-Path $root 'target\release\Bodle.exe'
& (Join-Path $root 'build-resources.ps1') -Executable $exe

$dll = Join-Path $root 'vendor\libmpv-2.dll'
if (-not (Test-Path $dll)) { throw 'vendor\libmpv-2.dll is missing: run fetch-engine.ps1 first' }
$dllHash = (Get-FileHash $dll -Algorithm SHA256).Hash
if ($dllHash -ne 'CD99C0F06ABD0090A4D216F24755AEFA2D7CC594B623959DCE961DC52333CD46') { throw "Unexpected libmpv-2.dll ($dllHash)" }

$dist = Join-Path $root 'dist'
if (Test-Path $dist) { Remove-Item -Recurse -Force $dist }
New-Item -ItemType Directory $dist | Out-Null
# must match install::FILES
$files = 'Bodle.exe', 'libmpv-2.dll', 'LICENSE', 'NOTICE.txt'
Copy-Item $exe, $dll $dist
foreach ($f in $files | Select-Object -Skip 2) { Copy-Item (Join-Path $root $f) $dist }
$missing = @($files | Where-Object { -not (Test-Path (Join-Path $dist $_)) })
if ($missing.Count) { throw "dist is missing: $($missing -join ', ')" }
$hash = (Get-FileHash (Join-Path $dist 'Bodle.exe') -Algorithm SHA256).Hash
Write-Host "dist\Bodle.exe SHA-256: $hash"
