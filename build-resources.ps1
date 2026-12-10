param([Parameter(Mandatory)][string]$Executable)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class ImageResources{
 [DllImport("kernel32",CharSet=CharSet.Unicode,SetLastError=true)] public static extern IntPtr BeginUpdateResource(string file,bool delete);
 [DllImport("kernel32",CharSet=CharSet.Unicode,SetLastError=true)] public static extern bool UpdateResource(IntPtr update,IntPtr type,IntPtr name,ushort lang,byte[] bytes,uint length);
 [DllImport("kernel32",CharSet=CharSet.Unicode,SetLastError=true)] public static extern bool EndUpdateResource(IntPtr update,bool discard);
}
'@
$exe=(Resolve-Path -LiteralPath $Executable).Path
$handle=[ImageResources]::BeginUpdateResource($exe,$false)
if($handle -eq [IntPtr]::Zero){throw 'Cannot open executable resources'}
$group=[IO.MemoryStream]::new()
$writer=[IO.BinaryWriter]::new($group)
$sizes=@(16,24,32,48,64,128,256)
$writer.Write([uint16]0)
$writer.Write([uint16]1)
$writer.Write([uint16]$sizes.Count)
$id=0
foreach($n in $sizes){
 $id++
 $bmp=[Drawing.Bitmap]::new($n,$n)
 $g=[Drawing.Graphics]::FromImage($bmp)
 $g.SmoothingMode=[Drawing.Drawing2D.SmoothingMode]::AntiAlias
 $g.ScaleTransform($n/64.0,$n/64.0)
 # Same flat tile as the 줍줍 icon (56 square at 4,4, corner radius 12, #5B6CFF)
 $tile=[Drawing.Drawing2D.GraphicsPath]::new()
 $tile.AddArc(4,4,24,24,180,90)
 $tile.AddArc(36,4,24,24,270,90)
 $tile.AddArc(36,36,24,24,0,90)
 $tile.AddArc(4,36,24,24,90,90)
 $tile.CloseFigure()
 $accent=[Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(0x5B,0x6C,0xFF))
 $white=[Drawing.SolidBrush]::new([Drawing.Color]::White)
 $g.FillPath($accent,$tile)
 # Glyph: 줍줍's chevron exactly (arms 9x9, 6.5 wide, round caps/join), turned to point right, then a soft play triangle.
 $pen=[Drawing.Pen]::new([Drawing.Color]::White,6.5)
 $pen.StartCap=[Drawing.Drawing2D.LineCap]::Round
 $pen.EndCap=[Drawing.Drawing2D.LineCap]::Round
 $pen.LineJoin=[Drawing.Drawing2D.LineJoin]::Round
 $chev=[Drawing.Drawing2D.GraphicsPath]::new()
 $chev.AddLines([Drawing.PointF[]]@([Drawing.PointF]::new(0,23),[Drawing.PointF]::new(9,32),[Drawing.PointF]::new(0,41)))
 # Triangle 30 high, 3.75 after the chevron's stroke (줍줍's chevron-to-basket gap);
 # each corner cut 3.21 units along both edges and joined with a curve through the corner.
 $v=@(@(16,17),@(41.981,32),@(16,47)); $cut=3*30/28
 $tri=[Drawing.Drawing2D.GraphicsPath]::new()
 for($i=0;$i -lt 3;$i++){
  $c=$v[$i]; $a=$v[($i+2)%3]; $b=$v[($i+1)%3]
  $la=[Math]::Sqrt([Math]::Pow($a[0]-$c[0],2)+[Math]::Pow($a[1]-$c[1],2))
  $lb=[Math]::Sqrt([Math]::Pow($b[0]-$c[0],2)+[Math]::Pow($b[1]-$c[1],2))
  $p1=[Drawing.PointF]::new($c[0]+($a[0]-$c[0])*$cut/$la,$c[1]+($a[1]-$c[1])*$cut/$la)
  $p2=[Drawing.PointF]::new($c[0]+($b[0]-$c[0])*$cut/$lb,$c[1]+($b[1]-$c[1])*$cut/$lb)
  $c1=[Drawing.PointF]::new($p1.X+($c[0]-$p1.X)*0.55,$p1.Y+($c[1]-$p1.Y)*0.55)
  $c2=[Drawing.PointF]::new($p2.X+($c[0]-$p2.X)*0.55,$p2.Y+($c[1]-$p2.Y)*0.55)
  $tri.AddBezier($p1,$c1,$c2,$p2)
 }
 $tri.CloseFigure()
 # Centre the chevron + triangle together on the tile, using their drawn bounds (the chevron's stroke included).
 $cb=$chev.GetBounds([Drawing.Drawing2D.Matrix]::new(),$pen)
 $tb=$tri.GetBounds()
 $l=[Math]::Min($cb.Left,$tb.Left); $r=[Math]::Max($cb.Right,$tb.Right)
 $t=[Math]::Min($cb.Top,$tb.Top); $bo=[Math]::Max($cb.Bottom,$tb.Bottom)
 $m=[Drawing.Drawing2D.Matrix]::new()
 $m.Translate([single](32-($l+$r)/2),[single](32-($t+$bo)/2))
 $chev.Transform($m); $tri.Transform($m)
 $g.DrawPath($pen,$chev)
 $g.FillPath($white,$tri)
 $pen.Dispose(); $chev.Dispose(); $tri.Dispose()
 $data=[IO.MemoryStream]::new()
 $bmp.Save($data,[Drawing.Imaging.ImageFormat]::Png)
 $bytes=$data.ToArray()
 if(-not [ImageResources]::UpdateResource($handle,[IntPtr]3,[IntPtr]$id,0,$bytes,$bytes.Length)){throw 'Cannot embed icon'}
 $dim=[byte]($n % 256)
 $writer.Write($dim)
 $writer.Write($dim)
 $writer.Write([uint16]0)
 $writer.Write([uint16]1)
 $writer.Write([uint16]32)
 $writer.Write([uint32]$bytes.Length)
 $writer.Write([uint16]$id)
 $g.Dispose()
 $bmp.Dispose()
 $tile.Dispose()
 $accent.Dispose()
 $white.Dispose()
 $data.Dispose()
}
$blob=$group.ToArray()
if(-not [ImageResources]::UpdateResource($handle,[IntPtr]14,[IntPtr]1,0,$blob,$blob.Length)){throw 'Cannot embed icon group'}
# Encode Win32 VS_VERSION_INFO blocks with DWORD-aligned values and children.
function VersionBlock([string]$key,[uint16]$type,[byte[]]$bytes,[byte[]]$children){
 $buffer=[IO.MemoryStream]::new()
 $bw=[IO.BinaryWriter]::new($buffer)
 $bw.Write([uint16]0)
 $count=$bytes.Length
 if($type -eq 1){$count=$count/2}
 $bw.Write([uint16]$count)
 $bw.Write($type)
 $bw.Write([Text.Encoding]::Unicode.GetBytes($key+[char]0))
 while($buffer.Position%4){$bw.Write([byte]0)}
 if($bytes.Length){$bw.Write($bytes)}
 if($children.Length){
  while($buffer.Position%4){$bw.Write([byte]0)}
  $bw.Write($children)
 }
 $buffer.Position=0
 $bw.Write([uint16]$buffer.Length)
 $result=$buffer.ToArray()
 $bw.Dispose()
 return ,$result
}
$strings=[IO.MemoryStream]::new()
foreach($entry in ([ordered]@{FileDescription='Bodle';ProductName='Bodle';InternalName='Bodle';OriginalFilename='Bodle.exe';FileVersion='1.0.1.0';ProductVersion='1.0.1'}).GetEnumerator()){
 while($strings.Position%4){$strings.WriteByte(0)}
 $block=VersionBlock $entry.Key 1 ([Text.Encoding]::Unicode.GetBytes($entry.Value+[char]0)) @()
 $strings.Write($block,0,$block.Length)
}
$table=VersionBlock '040904B0' 1 @() $strings.ToArray()
$stringInfo=VersionBlock 'StringFileInfo' 1 @() $table
$translation=VersionBlock 'Translation' 0 ([byte[]](9,4,176,4)) @()
$varInfo=VersionBlock 'VarFileInfo' 1 @() $translation
$children=[IO.MemoryStream]::new()
$children.Write($stringInfo,0,$stringInfo.Length)
while($children.Position%4){$children.WriteByte(0)}
$children.Write($varInfo,0,$varInfo.Length)
$fixed=[IO.MemoryStream]::new()
$fw=[IO.BinaryWriter]::new($fixed)
foreach($num in @(4277077181,65536,65536,65536,65536,65536,63,0,262148,1,0,0,0)){$fw.Write([uint32]$num)}
$version=VersionBlock 'VS_VERSION_INFO' 0 $fixed.ToArray() $children.ToArray()
if(-not [ImageResources]::UpdateResource($handle,[IntPtr]16,[IntPtr]1,1033,$version,$version.Length)){throw 'Cannot embed file version'}
$manifest = [IO.File]::ReadAllBytes((Join-Path $PSScriptRoot 'Bodle.manifest'))
if(-not [ImageResources]::UpdateResource($handle,[IntPtr]24,[IntPtr]1,0,$manifest,$manifest.Length)){throw 'Cannot embed application manifest'}
if(-not [ImageResources]::EndUpdateResource($handle,$false)){throw 'Cannot commit icon'}
$writer.Dispose()




