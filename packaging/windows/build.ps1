$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
Push-Location $root
try {
    cargo build --release --locked --offline
    if ($LASTEXITCODE -ne 0) { throw 'Cargo build failed' }
    $payload = (Resolve-Path 'target/release/Veyra.exe').Path
    $output = Join-Path $root 'dist/windows'
    New-Item -ItemType Directory -Force -Path $output | Out-Null
    Copy-Item -LiteralPath $payload -Destination (Join-Path $output 'Veyra.exe') -Force
    $previous = $env:VEYRA_SETUP_PAYLOAD
    try {
        $env:VEYRA_SETUP_PAYLOAD = $payload
        cargo build --release --locked --offline --manifest-path (Join-Path $PSScriptRoot 'installer/Cargo.toml') --target-dir (Join-Path $root 'target')
        if ($LASTEXITCODE -ne 0) { throw 'Installer build failed' }
        Copy-Item -LiteralPath (Join-Path $root 'target/release/Veyra_Setup.exe') -Destination (Join-Path $output 'Veyra_Setup.exe') -Force
    } finally {
        $env:VEYRA_SETUP_PAYLOAD = $previous
    }
} finally {
    Pop-Location
}
