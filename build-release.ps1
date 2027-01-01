# Build bản portable (zip) cho Windows — Rust yt-dlp GUI.
#
#   pwsh -File build-release.ps1
#
# Kết quả: dist\RustYtDlpGui-1.1.0-win64.zip

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $root

$version = '1.1.0'
$name = "RustYtDlpGui-$version-win64"

Write-Host '==> Đang build release...' -ForegroundColor Cyan
cargo build --release --locked
if ($LASTEXITCODE -ne 0) { throw 'cargo build thất bại' }

$stage = Join-Path $root "dist\$name"
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force -Path $stage | Out-Null

Copy-Item 'target\release\rust-yt-dlp-gui.exe' $stage
Copy-Item 'target\release\ytdlp-check.exe' $stage
Copy-Item 'README.md' $stage
Copy-Item 'README.VI.md' $stage
Copy-Item 'LICENSE' $stage

# Thư mục tools/ nằm cạnh file .exe — app tải yt-dlp.exe và ffmpeg.exe vào đây.
New-Item -ItemType Directory -Force -Path (Join-Path $stage 'tools') | Out-Null

$zip = Join-Path $root "dist\$name.zip"
if (Test-Path $zip) { Remove-Item -Force $zip }
Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip -CompressionLevel Optimal

Write-Host ''
Write-Host "==> Xong: $zip ($([Math]::Round((Get-Item $zip).Length / 1MB, 2)) MB)" -ForegroundColor Green
Write-Host '    Giải nén ra bất kỳ đâu rồi chạy rust-yt-dlp-gui.exe' -ForegroundColor DarkGray
Write-Host '    Bản portable: yt-dlp.exe / ffmpeg.exe nằm trong thư mục tools\ cạnh file .exe' -ForegroundColor DarkGray
