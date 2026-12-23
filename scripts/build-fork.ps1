param([Parameter(Mandatory=$true)][string]$Repository)
$ErrorActionPreference = 'Stop'
if ($Repository -notmatch '^[A-Za-z0-9_-][A-Za-z0-9_.-]*/[A-Za-z0-9_-][A-Za-z0-9_.-]*$' -or
    $Repository -eq 'henrypp/memreduct' -or $Repository.Length -gt 160) {
    throw 'Expected the Rust fork owner/repository, not the upstream C project.'
}
Push-Location (Split-Path -Parent $PSScriptRoot)
$previous=$env:MEMREDUCT_REPOSITORY
try {
    $env:MEMREDUCT_REPOSITORY=$Repository
    cargo fmt --all -- --check
    if ($LASTEXITCODE) {throw 'fmt failed'}
    cargo clippy --locked --all-targets -- -D warnings
    if ($LASTEXITCODE) {throw 'clippy failed'}
    cargo test --locked --all-targets
    if ($LASTEXITCODE) {throw 'tests failed'}
    cargo build --locked --release --target-dir target/fork
    if ($LASTEXITCODE) {throw 'release failed'}
    $version=(Get-Content Cargo.toml | Select-String '^version = "([^"]+)"').Matches[0].Groups[1].Value
    Write-Output "Release tag v.$version"
    Get-FileHash target/fork/release/memreduct.exe -Algorithm SHA256
} finally {
    $env:MEMREDUCT_REPOSITORY=$previous
    Pop-Location
}
