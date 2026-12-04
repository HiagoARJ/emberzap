<#
.SYNOPSIS
    Gera o icone do ferrozap (balao de conversa verde #00a884).

.DESCRIPTION
    Desenha o icone com System.Drawing e grava:
      crates/app/assets/ferrozap.ico      16, 24, 32, 48 e 256 px
      crates/app/assets/ferrozap-256.png  a versao grande, para conferir o desenho
                                          e usar como icone de janela/README

    Os tamanhos menores que 256 vao como DIB de 32 bits (BGRA + mascara AND),
    que qualquer versao do Windows e do rc.exe entende; o de 256 vai como PNG,
    como o Explorer espera.

    Roda no Windows PowerShell 5.1 ou no PowerShell 7 no Windows:
        powershell -ExecutionPolicy Bypass -File packaging\make-icon.ps1
#>
[CmdletBinding()]
param(
    [string]$OutDir
)

$ErrorActionPreference = 'Stop'
# $PSScriptRoot nao e confiavel no valor padrao de param() do PowerShell 5.1.
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
if (-not $OutDir) { $OutDir = Join-Path $here '..\crates\app\assets' }
Add-Type -AssemblyName System.Drawing

$green = [System.Drawing.Color]::FromArgb(255, 0x00, 0xa8, 0x84)
$white = [System.Drawing.Color]::White

function New-IconBitmap([int]$size) {
    $bmp = New-Object System.Drawing.Bitmap($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $g.Clear([System.Drawing.Color]::Transparent)

    # Tudo em uma grade de 256 e escalado: o desenho e o mesmo em todo tamanho.
    $s = $size / 256.0
    $g.ScaleTransform([single]$s, [single]$s)

    # Balao: circulo grande com a "cauda" saindo para baixo e para a esquerda.
    $bubble = New-Object System.Drawing.Drawing2D.GraphicsPath
    $bubble.AddEllipse([single]20, [single]14, [single]220, [single]212)
    $tail = New-Object System.Drawing.Drawing2D.GraphicsPath
    $tail.AddPolygon([System.Drawing.PointF[]]@(
        (New-Object System.Drawing.PointF(52, 170)),
        (New-Object System.Drawing.PointF(14, 246)),
        (New-Object System.Drawing.PointF(112, 214))
    ))
    $region = New-Object System.Drawing.Region($bubble)
    $region.Union($tail)
    $brush = New-Object System.Drawing.SolidBrush($green)
    $g.FillRegion($brush, $region)

    # Tres pontos de "digitando" em branco. Abaixo de 24 px eles viram borrao,
    # entao o 16 fica so com o balao.
    if ($size -ge 24) {
        $dot = New-Object System.Drawing.SolidBrush($white)
        $r = 19
        foreach ($cx in 78, 130, 182) {
            $g.FillEllipse($dot, [single]($cx - $r), [single](120 - $r), [single](2 * $r), [single](2 * $r))
        }
        $dot.Dispose()
    }

    $brush.Dispose(); $region.Dispose(); $tail.Dispose(); $bubble.Dispose(); $g.Dispose()
    return $bmp
}

# BITMAPINFOHEADER + pixels BGRA de baixo para cima + mascara AND de 1 bit.
function Get-DibBytes([System.Drawing.Bitmap]$bmp) {
    $size = $bmp.Width
    $ms = New-Object System.IO.MemoryStream
    $w = New-Object System.IO.BinaryWriter($ms)
    $w.Write([uint32]40)            # biSize
    $w.Write([int32]$size)          # biWidth
    $w.Write([int32]($size * 2))    # biHeight: cor + mascara
    $w.Write([uint16]1)             # biPlanes
    $w.Write([uint16]32)            # biBitCount
    $w.Write([uint32]0)             # biCompression = BI_RGB
    $w.Write([uint32]0)             # biSizeImage
    $w.Write([int32]0); $w.Write([int32]0)
    $w.Write([uint32]0); $w.Write([uint32]0)

    $rect = New-Object System.Drawing.Rectangle(0, 0, $size, $size)
    $data = $bmp.LockBits($rect, [System.Drawing.Imaging.ImageLockMode]::ReadOnly, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $pixels = New-Object byte[] ($data.Stride * $size)
    [System.Runtime.InteropServices.Marshal]::Copy($data.Scan0, $pixels, 0, $pixels.Length)
    $bmp.UnlockBits($data)

    for ($y = $size - 1; $y -ge 0; $y--) {
        $w.Write($pixels, $y * $data.Stride, $size * 4)
    }
    # Mascara AND: 1 = transparente. Cada linha alinhada a 32 bits.
    $maskStride = [int]([math]::Ceiling($size / 32.0) * 4)
    for ($y = $size - 1; $y -ge 0; $y--) {
        $row = New-Object byte[] $maskStride
        for ($x = 0; $x -lt $size; $x++) {
            $alpha = $pixels[$y * $data.Stride + $x * 4 + 3]
            if ($alpha -eq 0) { $row[[int][math]::Floor($x / 8)] = $row[[int][math]::Floor($x / 8)] -bor (0x80 -shr ($x % 8)) }
        }
        $w.Write($row)
    }
    $w.Flush()
    return , $ms.ToArray()
}

function Get-PngBytes([System.Drawing.Bitmap]$bmp) {
    $ms = New-Object System.IO.MemoryStream
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    return , $ms.ToArray()
}

New-Item -ItemType Directory -Force $OutDir | Out-Null
$OutDir = (Resolve-Path $OutDir).Path

$sizes = 16, 24, 32, 48, 256
$images = @()
foreach ($size in $sizes) {
    $bmp = New-IconBitmap $size
    if ($size -eq 256) {
        $bytes = Get-PngBytes $bmp
        [System.IO.File]::WriteAllBytes((Join-Path $OutDir 'ferrozap-256.png'), $bytes)
    } else {
        $bytes = Get-DibBytes $bmp
    }
    $bmp.Dispose()
    $images += , @{ Size = $size; Bytes = $bytes }
}

# ICONDIR + ICONDIRENTRY[] + imagens.
$ms = New-Object System.IO.MemoryStream
$w = New-Object System.IO.BinaryWriter($ms)
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$images.Count)
$offset = 6 + 16 * $images.Count
foreach ($img in $images) {
    $dim = if ($img.Size -ge 256) { 0 } else { $img.Size }   # 0 significa 256
    $w.Write([byte]$dim); $w.Write([byte]$dim)
    $w.Write([byte]0); $w.Write([byte]0)                      # paleta, reservado
    $w.Write([uint16]1); $w.Write([uint16]32)                 # planos, bits por pixel
    $w.Write([uint32]$img.Bytes.Length); $w.Write([uint32]$offset)
    $offset += $img.Bytes.Length
}
foreach ($img in $images) { $w.Write([byte[]]$img.Bytes) }
$w.Flush()
$icoPath = Join-Path $OutDir 'ferrozap.ico'
[System.IO.File]::WriteAllBytes($icoPath, $ms.ToArray())

Write-Host "gerado $icoPath ($($ms.Length) bytes; tamanhos $($sizes -join ', '))"
