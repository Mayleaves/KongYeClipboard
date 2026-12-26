#Requires -Version 5.1
param([switch]$Installer)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$config = Get-Content -LiteralPath (Join-Path $root 'src-tauri\tauri.conf.json') -Raw -Encoding UTF8 | ConvertFrom-Json
$release = Join-Path $root 'src-tauri\target\release'
$out = Join-Path $root 'artifacts\release'
$null = New-Item -ItemType Directory -Force -Path $out
$exe = Join-Path $release ($config.mainBinaryName + '.exe')
$loader = Join-Path $release 'WebView2Loader.dll'
$zip = Join-Path $out ('{0}_{1}_x64.zip' -f $config.productName, $config.version)

# GNU links WebView2Loader dynamically. Get the exact DLL used by Cargo.
$gnu = (& rustc -vV) -match 'host: .*windows-gnu'
if ($LASTEXITCODE -ne 0) { throw 'Cannot determine the Rust host.' }
if ($gnu) {
    $dll = Get-ChildItem -Path (Join-Path $release 'build\webview2-com-sys*\*\out\x64\WebView2Loader.dll'),
        (Join-Path $release 'build\webview2-com-sys-*\out\x64\WebView2Loader.dll') -File -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (!$dll) { throw 'Cannot find the x64 WebView2Loader.dll in Cargo build outputs.' }
    Copy-Item -LiteralPath $dll.FullName -Destination $loader -Force
}
if (!(Test-Path -LiteralPath $exe -PathType Leaf)) { throw "Missing release binary: $exe" }
if ($Installer) {
    $options = @('bundle', '--bundles', 'nsis', '--ci')
    if ($gnu) { $options += @('--config', (Join-Path $root 'src-tauri\tauri.gnu.conf.json')) }
    & node (Join-Path $root 'node_modules\@tauri-apps\cli\tauri.js') @options
    if ($LASTEXITCODE -ne 0) { throw 'NSIS packaging failed.' }
    return
}

# Only package explicit build outputs. Never copy a user's adjacent data directory.
$files = @($exe, (Join-Path $root 'LICENSE'))
if ($gnu) { $files += $loader }
Compress-Archive -LiteralPath $files -DestinationPath $zip -CompressionLevel Optimal -Force
Write-Host "Created $zip"
