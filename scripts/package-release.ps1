$ErrorActionPreference = 'Stop'
$RepoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $RepoRoot
try {
    Write-Host "[1/5] Running unit tests..." -ForegroundColor Cyan
    cargo test
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    Write-Host "[2/5] Running strict Clippy lints..." -ForegroundColor Cyan
    cargo clippy --all-targets -- -D warnings
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    Write-Host "[3/5] Scanning tracked source/docs for hardcoded drive paths..." -ForegroundColor Cyan
    $hits = Get-ChildItem -Path src, specs, README.md, Cargo.toml -Recurse -File |
        Select-String -Pattern '([A-Za-z]:\\(Users|Visual Studio|Program Files|Windows))'
    if ($hits) {
        Write-Host "Hardcoded local path detected:" -ForegroundColor Red
        $hits | ForEach-Object { Write-Host "  $($_.Path):$($_.LineNumber): $($_.Line.Trim())" }
        exit 1
    }

    Write-Host "[4/5] Building static-CRT Windows release binary..." -ForegroundColor Cyan
    cargo build --release
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    Write-Host "[5/5] Updating root HealthCheck-PC.exe..." -ForegroundColor Cyan
    Copy-Item -Force "target\release\healthcheck-pc.exe" "HealthCheck-PC.exe"
    $sizeKb = [math]::Round((Get-Item "HealthCheck-PC.exe").Length / 1KB, 1)
    Write-Host "Packaged HealthCheck-PC.exe successfully ($sizeKb KB)." -ForegroundColor Green
}
finally {
    Pop-Location
}
