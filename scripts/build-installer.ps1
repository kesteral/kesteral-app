# Builds the release app and wraps it in the Kesteral Setup program.
# Output: dist\Kesteral-Setup-<version>.exe
# Needs: Rust (with the wasm32-unknown-unknown target), trunk and tauri-cli.

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$version = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
Write-Host "Building Kesteral $version" -ForegroundColor Magenta

# 1. The app. `cargo tauri build` builds the UI with trunk and embeds it in the exe.
Push-Location crates\kesteral-tauri
cargo tauri build --no-bundle
if ($LASTEXITCODE -ne 0) { throw 'App build failed' }
Pop-Location

# 2. The setup program and the packer.
cargo build -p kesteral-installer --release --bins
if ($LASTEXITCODE -ne 0) { throw 'Setup build failed' }

# 3. Setup + compressed app = installer.
New-Item -ItemType Directory -Force dist | Out-Null
$out = "dist\Kesteral-Setup-$version.exe"
& target\release\pack.exe target\release\kesteral-setup.exe target\release\kesteral.exe $out
if ($LASTEXITCODE -ne 0) { throw 'Packing failed' }

Write-Host "Done: $out" -ForegroundColor Green
