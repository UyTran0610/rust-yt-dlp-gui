# Build trình cài đặt Windows (NSIS) cho Rust yt-dlp GUI.
#
#   pwsh -File build-installer.ps1
#
# Yêu cầu: Rust toolchain + NSIS (makensis).
# Cài NSIS bằng: winget install --id NSIS.NSIS -e

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $root

function Find-Makensis {
    $cmd = Get-Command makensis -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    $candidates = @(
        'C:\Program Files (x86)\NSIS\makensis.exe',
        'C:\Program Files\NSIS\makensis.exe',
        "$env:LOCALAPPDATA\Programs\NSIS\makensis.exe"
    )
    foreach ($c in $candidates) {
        if (Test-Path $c) { return $c }
    }
    return $null
}

Write-Host '==> Đang build release...' -ForegroundColor Cyan
cargo build --release --locked
if ($LASTEXITCODE -ne 0) { throw 'cargo build thất bại' }

$exe = Join-Path $root 'target\release\rust-yt-dlp-gui.exe'
if (-not (Test-Path $exe)) { throw "Không tìm thấy $exe" }

$makensis = Find-Makensis
if (-not $makensis) {
    Write-Host 'Chưa tìm thấy NSIS (makensis). Cài bằng:' -ForegroundColor Yellow
    Write-Host '  winget install --id NSIS.NSIS -e' -ForegroundColor Yellow
    exit 1
}

Write-Host "==> Đóng gói installer bằng $makensis" -ForegroundColor Cyan
New-Item -ItemType Directory -Force -Path (Join-Path $root 'dist') | Out-Null
& $makensis (Join-Path $root 'installer\installer.nsi')
if ($LASTEXITCODE -ne 0) { throw 'NSIS build thất bại' }

$setup = Join-Path $root 'dist\RustYtDlpGui-1.0.1-setup.exe'
Write-Host ''
Write-Host "==> Xong: $setup ($([Math]::Round((Get-Item $setup).Length / 1MB, 1)) MB)" -ForegroundColor Green
