param(
    [switch]$SkipBuild,
    [switch]$BuildEngineHost
)
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$repo = Split-Path $root -Parent
$dist = Join-Path $root 'dist\ffmpegpictureui'
$exeName = 'ffmpegpictureui-rs.exe'

if (-not $SkipBuild) {
    Push-Location $root
    try { cargo build --release } finally { Pop-Location }
}
if ($BuildEngineHost) {
    $hostDir = Join-Path $root 'engine-host'
    if (-not (Test-Path (Join-Path $hostDir 'global.json'))) { throw "engine-host/global.json missing" }
    Push-Location $hostDir
    try { dotnet publish -c Release -r win-x64 -o publish } finally { Pop-Location }
    if ($LASTEXITCODE -ne 0) { throw "engine host publish failed" }
    Get-ChildItem (Join-Path $hostDir 'publish') -Force | ForEach-Object {
        Copy-Item $_.FullName (Join-Path $root 'engine') -Recurse -Force
    }
}

$built = Join-Path $root "target\release\$exeName"
if (-not (Test-Path $built)) { throw "Release executable not built: $built" }
if (Test-Path $dist) { Remove-Item -Recurse -Force $dist }
New-Item -ItemType Directory -Force $dist | Out-Null
New-Item -ItemType Directory -Force (Join-Path $dist 'docs') | Out-Null
New-Item -ItemType Directory -Force (Join-Path $dist 'presets') | Out-Null

Copy-Item $built (Join-Path $dist $exeName)
Copy-Item (Join-Path $root 'README.md') (Join-Path $dist 'README.md')
Copy-Item (Join-Path $root 'docs\DESIGN.md') (Join-Path $dist 'docs\DESIGN.md')
Copy-Item (Join-Path $root 'docs\PARITY.md') (Join-Path $dist 'docs\PARITY.md')
foreach ($f in 'LICENSE', 'NOTICE', 'THIRD-PARTY-NOTICES.md') {
    $src = Join-Path $repo $f
    if (Test-Path $src) { Copy-Item $src (Join-Path $dist $f) }
}
if (Test-Path (Join-Path $root 'docs\screenshots')) {
    New-Item -ItemType Directory -Force (Join-Path $dist 'docs\screenshots') | Out-Null
    Get-ChildItem (Join-Path $root 'docs\screenshots') -Filter '*.png' | ForEach-Object {
        Copy-Item $_.FullName (Join-Path $dist "docs\screenshots\$($_.Name)")
    }
}
# Original managed engine + PLAN tool bundle. The host (PictureUiEngineHost.exe)
# calls the original QueueProcessor / GainMapComposeService and needs the
# bundled cjxl/djxl/cjpegli/Jxr*/dngtool/avifenc/oxipng/jpegtran/exiftool tools.
$engineSrc = Join-Path $root 'engine'
if (-not (Test-Path (Join-Path $engineSrc 'PictureUiEngineHost.exe')) -or -not (Test-Path (Join-Path $engineSrc 'PLAN'))) {
    throw "Engine bundle missing: $engineSrc (build engine-host and stage engine/PLAN first; see README)"
}
New-Item -ItemType Directory -Force (Join-Path $dist 'engine') | Out-Null
Copy-Item (Join-Path $engineSrc '*') (Join-Path $dist 'engine') -Recurse -Force

$version = (Select-String -Path (Join-Path $root 'Cargo.toml') -Pattern '^version\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value
$zip = Join-Path $root "dist\ffmpegpictureui-gpui-$version-win-x64.zip"
if (Test-Path $zip) { Remove-Item -Force $zip }
Compress-Archive -Path (Join-Path $dist '*') -DestinationPath $zip -CompressionLevel Optimal
Write-Host "Dist : $dist"
Write-Host "Zip  : $zip"
Get-ChildItem $dist -Recurse -File | Select-Object @{n='KB';e={[math]::Round($_.Length/1KB,1)}}, FullName | Format-Table -AutoSize
