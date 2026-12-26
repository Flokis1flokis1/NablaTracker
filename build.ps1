# Builds Nabla Tracker and updates the NablaTracker.exe in this folder.
# Needs Rust (rustup, x86_64-pc-windows-gnu toolchain) and MinGW-w64 on the PATH or in %USERPROFILE%\.winlibs.
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:USERPROFILE\.winlibs\mingw64\bin;$env:Path"
if (-not $env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = "$PSScriptRoot\target" }
cargo build --release --manifest-path "$PSScriptRoot\Cargo.toml"
if ($LASTEXITCODE -eq 0) {
    Copy-Item "$env:CARGO_TARGET_DIR\release\nabla-tracker.exe" "$PSScriptRoot\NablaTracker.exe" -Force
    Write-Host "Done: $PSScriptRoot\NablaTracker.exe"
}
