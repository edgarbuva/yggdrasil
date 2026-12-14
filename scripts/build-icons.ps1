# Genera los logos e iconos del proyecto a partir de los originales de 2048 px.
# Solo hace falta repetirlo si cambia la marca. Necesita Windows.
#
#   .\scripts\build-icons.ps1 -Detailed logo.png -Simple simple.png -Icon icono.png
param(
    [Parameter(Mandatory)] [string] $Detailed,
    [Parameter(Mandatory)] [string] $Simple,
    [Parameter(Mandatory)] [string] $Icon
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$out = Join-Path $PSScriptRoot '..\assets\brand'
New-Item -ItemType Directory -Force $out | Out-Null
$out = (Resolve-Path $out).Path

# Los originales traen restos casi invisibles en el fondo: se quitan para que no manchen al reducir.
function Read-Clean([string] $path) {
    $source = [Drawing.Bitmap]::new((Resolve-Path $path).Path)
    $area = [Drawing.Rectangle]::new(0, 0, $source.Width, $source.Height)
    $image = $source.Clone($area, [Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $source.Dispose()
    $data = $image.LockBits($area, 'ReadWrite', $image.PixelFormat)
    $bytes = [byte[]]::new($data.Stride * $data.Height)
    [Runtime.InteropServices.Marshal]::Copy($data.Scan0, $bytes, 0, $bytes.Length)
    for ($i = 0; $i -lt $bytes.Length; $i += 4) {
        if ($bytes[$i + 3] -lt 16) {
            $bytes[$i] = 0; $bytes[$i + 1] = 0; $bytes[$i + 2] = 0; $bytes[$i + 3] = 0
        }
    }
    [Runtime.InteropServices.Marshal]::Copy($bytes, 0, $data.Scan0, $bytes.Length)
    $image.UnlockBits($data)
    $image
}

# Reduce a la mitad tantas veces como haga falta: de un solo salto se pierden los bordes.
function Resize-Image([Drawing.Bitmap] $image, [int] $side) {
    $current = $image
    do {
        $next = [Math]::Max($side, [int][Math]::Ceiling($current.Width / 2))
        $small = [Drawing.Bitmap]::new($next, $next, [Drawing.Imaging.PixelFormat]::Format32bppPArgb)
        $canvas = [Drawing.Graphics]::FromImage($small)
        $canvas.InterpolationMode = 'HighQualityBicubic'
        $canvas.PixelOffsetMode = 'HighQuality'
        $canvas.CompositingMode = 'SourceCopy'
        $edges = [Drawing.Imaging.ImageAttributes]::new()
        $edges.SetWrapMode('TileFlipXY')
        $canvas.DrawImage($current, [Drawing.Rectangle]::new(0, 0, $next, $next),
            0, 0, $current.Width, $current.Height, 'Pixel', $edges)
        $canvas.Dispose()
        if ($current -ne $image) { $current.Dispose() }
        $current = $small
    } while ($current.Width -gt $side)
    $current
}

function Get-Png([Drawing.Bitmap] $image, [int] $side) {
    $small = Resize-Image $image $side
    $stream = [IO.MemoryStream]::new()
    $small.Save($stream, [Drawing.Imaging.ImageFormat]::Png)
    $small.Dispose()
    , $stream.ToArray()
}

$logo = Read-Clean $Detailed
$mark = Read-Clean $Simple
$app = Read-Clean $Icon

[IO.File]::WriteAllBytes("$out\logo.png", (Get-Png $logo 640))
[IO.File]::WriteAllBytes("$out\logo-simple.png", (Get-Png $mark 512))
# La portada lo muestra a 56 px: con el doble basta para pantallas de alta densidad.
[IO.File]::WriteAllBytes("$out\logo-home.png", (Get-Png $mark 112))
[IO.File]::WriteAllBytes("$out\icon.png", (Get-Png $app 1024))
[IO.File]::WriteAllBytes("$out\icon-256.png", (Get-Png $app 256))

# Un .ico es un índice seguido de las imágenes. Solo la de 256 va en PNG: hay programas
# que no lo entienden en las pequeñas y esperan píxeles sueltos, de abajo arriba.
function Get-Dib([Drawing.Bitmap] $image, [int] $side) {
    $small = Resize-Image $image $side
    $stream = [IO.MemoryStream]::new()
    $writer = [IO.BinaryWriter]::new($stream)
    $mask = [byte[]]::new([int][Math]::Ceiling($side / 32) * 4 * $side)
    $writer.Write([uint32]40); $writer.Write([int]$side); $writer.Write([int]($side * 2))
    $writer.Write([uint16]1); $writer.Write([uint16]32); $writer.Write([uint32]0)
    $writer.Write([uint32]($side * $side * 4 + $mask.Length))
    $writer.Write([byte[]]::new(16))
    for ($y = $side - 1; $y -ge 0; $y--) {
        for ($x = 0; $x -lt $side; $x++) { $writer.Write($small.GetPixel($x, $y).ToArgb()) }
    }
    $writer.Write($mask)
    $small.Dispose()
    , $stream.ToArray()
}

$sides = 16, 20, 24, 32, 40, 48, 64, 128, 256
$images = foreach ($side in $sides) {
    if ($side -eq 256) { , (Get-Png $app $side) } else { , (Get-Dib $app $side) }
}
$stream = [IO.MemoryStream]::new()
$writer = [IO.BinaryWriter]::new($stream)
$writer.Write([uint16]0); $writer.Write([uint16]1); $writer.Write([uint16]$sides.Count)
$offset = 6 + 16 * $sides.Count
for ($i = 0; $i -lt $sides.Count; $i++) {
    $side = [byte]($sides[$i] % 256)
    $writer.Write($side); $writer.Write($side); $writer.Write([uint16]0)
    $writer.Write([uint16]1); $writer.Write([uint16]32)
    $writer.Write([uint32]$images[$i].Length); $writer.Write([uint32]$offset)
    $offset += $images[$i].Length
}
foreach ($image in $images) { $writer.Write([byte[]]$image) }
[IO.File]::WriteAllBytes("$out\icon.ico", $stream.ToArray())

$logo.Dispose(); $mark.Dispose(); $app.Dispose()
Get-ChildItem $out | Select-Object Name, Length
