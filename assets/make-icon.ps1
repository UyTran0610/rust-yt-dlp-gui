# Sinh assets/icon.ico (icon của app) — chạy: pwsh -File assets/make-icon.ps1
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

$root = Split-Path -Parent $PSScriptRoot
$out = Join-Path $PSScriptRoot 'icon.ico'

function New-IconPng([int]$size) {
    $bmp = New-Object System.Drawing.Bitmap($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.Clear([System.Drawing.Color]::Transparent)

    $pad = [Math]::Max(1, [int]($size * 0.04))
    $w = $size - 2 * $pad
    $r = [int]($w * 0.22)

    # Nền bo góc màu cam nhấn.
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $d = $r * 2
    $path.AddArc($pad, $pad, $d, $d, 180, 90)
    $path.AddArc($pad + $w - $d, $pad, $d, $d, 270, 90)
    $path.AddArc($pad + $w - $d, $pad + $w - $d, $d, $d, 0, 90)
    $path.AddArc($pad, $pad + $w - $d, $d, $d, 90, 90)
    $path.CloseFigure()

    $brush = New-Object System.Drawing.Drawing2D.LinearGradientBrush(
        (New-Object System.Drawing.Point(0, 0)), (New-Object System.Drawing.Point($size, $size)),
        [System.Drawing.Color]::FromArgb(255, 236, 103, 58),
        [System.Drawing.Color]::FromArgb(255, 206, 70, 22))
    $g.FillPath($brush, $path)

    # Mũi tên tải xuống (mũi tên + khay).
    $white = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::White)
    $cx = $size / 2.0
    $stemW = [Math]::Max(2, [int]($w * 0.13))
    $stemTop = $pad + [int]($w * 0.20)
    $stemBot = $pad + [int]($w * 0.55)
    $g.FillRectangle($white, [float]($cx - $stemW / 2), [float]$stemTop, [float]$stemW, [float]($stemBot - $stemTop))

    $headH = [int]($w * 0.26)
    $headW = [int]($w * 0.34)
    $pts = @(
        (New-Object System.Drawing.PointF([float]($cx - $headW / 2), [float]$stemBot)),
        (New-Object System.Drawing.PointF([float]($cx + $headW / 2), [float]$stemBot)),
        (New-Object System.Drawing.PointF([float]$cx, [float]($stemBot + $headH)))
    )
    $g.FillPolygon($white, $pts)

    $trayY = $pad + [int]($w * 0.82)
    $trayH = [Math]::Max(2, [int]($w * 0.09))
    $trayW = [int]($w * 0.52)
    $g.FillRectangle($white, [float]($cx - $trayW / 2), [float]$trayY, [float]$trayW, [float]$trayH)

    $g.Dispose()

    $ms = New-Object System.IO.MemoryStream
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    $data = $ms.ToArray()
    $ms.Dispose()
    $bmp.Dispose()
    return $data
}

$sizes = @(16, 24, 32, 48, 64, 128, 256)
$images = @()
foreach ($s in $sizes) { $images += ,@($s, (New-IconPng $s)) }

$outStream = New-Object System.IO.FileStream($out, [System.IO.FileMode]::Create)
$writer = New-Object System.IO.BinaryWriter($outStream)

$writer.Write([UInt16]0)   # reserved
$writer.Write([UInt16]1)   # type = icon
$writer.Write([UInt16]$images.Count)

$offset = 6 + 16 * $images.Count
foreach ($img in $images) {
    $size = $img[0]
    $data = $img[1]
    $dim = if ($size -ge 256) { 0 } else { $size }
    $writer.Write([Byte]$dim)
    $writer.Write([Byte]$dim)
    $writer.Write([Byte]0)      # bảng màu
    $writer.Write([Byte]0)      # reserved
    $writer.Write([UInt16]1)    # planes
    $writer.Write([UInt16]32)   # bit depth
    $writer.Write([UInt32]$data.Length)
    $writer.Write([UInt32]$offset)
    $offset += $data.Length
}
foreach ($img in $images) {
    $writer.Write($img[1], 0, $img[1].Length)
}
$writer.Dispose()
$outStream.Dispose()

Write-Host "Đã tạo $out ($((Get-Item $out).Length) bytes)"
