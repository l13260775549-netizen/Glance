# Native x64 Windows build. Run in a Rust/MSVC development environment.
[CmdletBinding()]
param([string]$Output = "outputs")
$ErrorActionPreference = "Stop"
$previousFlags = $env:CARGO_ENCODED_RUSTFLAGS
Push-Location (Join-Path $PSScriptRoot "..")
try {
    if (!$previousFlags -and !$env:RUSTFLAGS) {
        # Keep the portable ZIP usable without a separate Visual C++ runtime.
        $env:CARGO_ENCODED_RUSTFLAGS = @(
            "--remap-path-prefix=$env:USERPROFILE=/local"
            "--remap-path-prefix=$($PWD.Path)=/glance"
            "-Ctarget-feature=+crt-static"
        ) -join [char]31
    }
    $target = "x86_64-pc-windows-msvc"
    cargo test --release --locked --target $target
    if ($LASTEXITCODE -ne 0) { throw "Unit tests failed." }
    cargo build --release --locked --target $target
    if ($LASTEXITCODE -ne 0) { throw "Build failed." }

    $meta = cargo metadata --no-deps --format-version 1 | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw "Unable to find the build output." }
    $exe = Join-Path $meta.target_directory "$target\release\glance.exe"
    $dist = Join-Path $Output "Glance"
    New-Item -ItemType Directory -Force -Path $dist | Out-Null
    Copy-Item -LiteralPath $exe -Destination (Join-Path $dist "Glance.exe")
    Copy-Item -LiteralPath $exe -Destination (Join-Path $Output "Glance.exe")
    Copy-Item -Path "LICENSE","assets\OFL.txt","assets\THIRD-PARTY-NOTICES.txt","docs\Guide-*.md","docs\使用说明.md","docs\START-HERE.html" -Destination $dist
    Compress-Archive -Path $dist -DestinationPath (Join-Path $Output "Glance-Windows-x64.zip") -Force
    Write-Output "Windows x64 build and unit tests completed."
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $previousFlags
    Pop-Location
}
