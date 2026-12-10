# Builds dist\ and writes out\release\Bodle-win-x64.zip and SHA256SUMS.txt.
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
& (Join-Path $root 'build.ps1')
if ($LASTEXITCODE) { exit $LASTEXITCODE }

$out = Join-Path $root 'out\release'
if (Test-Path $out) { Remove-Item -Recurse -Force $out }
New-Item -ItemType Directory $out | Out-Null
$zip = Join-Path $out 'Bodle-win-x64.zip'

Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
$entries = @(Get-ChildItem (Join-Path $root 'dist') -File | ForEach-Object { $_.FullName }) +
    @('README.md', 'README.ko.md' | ForEach-Object { Join-Path $root $_ })
$archive = [System.IO.Compression.ZipFile]::Open($zip, 'Create')
try {
    foreach ($f in $entries) {
        # entry names without folders, so the zip unpacks into one folder of files
        [void][System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, $f, (Split-Path $f -Leaf), 'Optimal')
    }
} finally { $archive.Dispose() }

$hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
# LF only, no BOM: the format sha256sum -c reads
[System.IO.File]::WriteAllText((Join-Path $out 'SHA256SUMS.txt'), "$hash  Bodle-win-x64.zip`n")
Write-Host "$zip"
Write-Host "SHA-256 $hash"
