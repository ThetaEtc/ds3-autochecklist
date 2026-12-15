# Builds data/icon.ico (the exe) and data/favicon.png (the page): the "The Dark Soul"
# achievement picture (ACH00) from Steam's image server with the report's green tick
# inside the ring, drawn crisp at every size.
# Run from the repository root: pwsh tools/make_icon.ps1
Add-Type -AssemblyName System.Drawing

$url = "https://cdn.akamai.steamstatic.com/steamcommunity/public/images/apps/374320/1fcdb90f670bc6b072b66a753102cf59ec7acaff.jpg"
$src = Join-Path ([IO.Path]::GetTempPath()) "ds3-ach00.jpg"
Invoke-WebRequest $url -OutFile $src
$img = [Drawing.Image]::FromFile($src)

$sizes = 16, 24, 32, 48, 64, 128, 256
$have = [Drawing.ColorTranslator]::FromHtml("#7dab5e")
$dark = [Drawing.ColorTranslator]::FromHtml("#0d0b09")

function New-Frame([int]$n) {
    $bmp = New-Object Drawing.Bitmap $n, $n, ([Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [Drawing.Graphics]::FromImage($bmp)
    $g.InterpolationMode = "HighQualityBicubic"
    $g.PixelOffsetMode = "HighQuality"
    $g.SmoothingMode = "AntiAlias"
    $g.DrawImage($img, 0, 0, $n, $n)

    # tick inside the dark centre of the ring, coordinates on the 256 px picture:
    # a dark outline first, then the report's "have" green on top
    $s = $n / 256.0
    $pts = [Drawing.PointF[]]@(
        (New-Object Drawing.PointF (92 * $s), (100 * $s)),
        (New-Object Drawing.PointF (121 * $s), (129 * $s)),
        (New-Object Drawing.PointF (170 * $s), (70 * $s))
    )
    foreach ($p in @(@($dark, 38), @($have, 22))) {
        $pen = New-Object Drawing.Pen $p[0], ([Math]::Max(1.0 + ($p[1] -gt 30), $p[1] * $s))
        $pen.StartCap = "Round"; $pen.EndCap = "Round"; $pen.LineJoin = "Round"
        $g.DrawLines($pen, $pts)
        $pen.Dispose()
    }
    $g.Dispose()
    $bmp
}

# ICO with PNG-compressed frames (Windows Vista and later)
$pngs = foreach ($n in $sizes) {
    $bmp = New-Frame $n
    $ms = New-Object IO.MemoryStream
    $bmp.Save($ms, [Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
    , $ms.ToArray()
}
$img.Dispose()

$out = New-Object IO.MemoryStream
$w = New-Object IO.BinaryWriter $out
$w.Write([UInt16]0); $w.Write([UInt16]1); $w.Write([UInt16]$sizes.Count)
$offset = 6 + 16 * $sizes.Count
for ($i = 0; $i -lt $sizes.Count; $i++) {
    $n = $sizes[$i]
    $w.Write([byte]($n % 256)); $w.Write([byte]($n % 256))
    $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([UInt16]1); $w.Write([UInt16]32)
    $w.Write([UInt32]$pngs[$i].Length); $w.Write([UInt32]$offset)
    $offset += $pngs[$i].Length
}
foreach ($p in $pngs) { $w.Write($p) }
$w.Flush()
[IO.File]::WriteAllBytes((Join-Path $PSScriptRoot "../data/icon.ico"), $out.ToArray())
Write-Output "data/icon.ico: $($out.Length) bytes, sizes $($sizes -join ', ')"
$fav = $pngs[[Array]::IndexOf($sizes, 64)]
[IO.File]::WriteAllBytes((Join-Path $PSScriptRoot "../data/favicon.png"), $fav)
Write-Output "data/favicon.png: $($fav.Length) bytes, 64 px"
