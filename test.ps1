$ErrorActionPreference = 'Stop'
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
Set-Location $PSScriptRoot
$built = cargo test --no-run --message-format=json | Where-Object { $_ -like '*"executable":"*' } | ForEach-Object { ($_ | ConvertFrom-Json).executable }
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
# newer cargo puts the test exe under target\debug\build\...; the DLL must sit next to it
$dirs = @('target\debug\deps', 'target\debug') + @($built | ForEach-Object { Split-Path $_ })
foreach ($d in $dirs) {
    New-Item -ItemType Directory -Force $d | Out-Null
    Copy-Item 'vendor\libmpv-2.dll' $d -Force
}
# layered child windows need the app manifest (supportedOS); the test exe has none embedded, so ship it as an external manifest
foreach ($e in $built) { Copy-Item 'Bodle.manifest' ($e + '.manifest') -Force }
$env:BODLE_TEST_MEDIA = (Resolve-Path 'test-media').Path
cargo test -- --test-threads=1 @args
exit $LASTEXITCODE




