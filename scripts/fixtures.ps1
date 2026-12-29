# Synthetic text-only OCR fixtures. No user files are read.
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing
$directory = New-Item -Path "$PSScriptRoot\..\src-tauri\fixtures" -ItemType Directory -Force
foreach ($sample in @(@('linear','线性代数期末模拟试卷 D 卷'),@('advanced','高等代数期末模拟试卷 E 卷'))) {
    $bmp=[Drawing.Bitmap]::new(1200,700)
    $g=[Drawing.Graphics]::FromImage($bmp)
    $g.Clear([Drawing.Color]::White)
    $g.TextRenderingHint=[Drawing.Text.TextRenderingHint]::AntiAliasGridFit
    $title=[Drawing.Font]::new('Microsoft YaHei',48,[Drawing.FontStyle]::Bold,[Drawing.GraphicsUnit]::Pixel)
    $body=[Drawing.Font]::new('Microsoft YaHei',28,[Drawing.FontStyle]::Regular,[Drawing.GraphicsUnit]::Pixel)
    $g.DrawString($sample[1],$title,[Drawing.Brushes]::Black,100,96)
    $g.DrawString('考试时间 120 分钟     满分 100 分',$body,[Drawing.Brushes]::Black,103,190)
    $g.DrawLine([Drawing.Pens]::Gray,105,265,1095,265)
    $g.DrawString('一、填空题（每小题 5 分）',$body,[Drawing.Brushes]::Black,103,306)
    $g.DrawString('请将各题的计算过程写在答题纸上。',$body,[Drawing.Brushes]::Black,103,398)
    $g.DrawString('拾序 · Sift    /    仅供离线识别测试使用',$body,[Drawing.Brushes]::Gray,103,587)
    $bmp.Save((Join-Path $directory.FullName ($sample[0]+'.png')),[Drawing.Imaging.ImageFormat]::Png)
    $body.Dispose(); $title.Dispose(); $g.Dispose(); $bmp.Dispose()
}
