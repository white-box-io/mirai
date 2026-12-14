$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$image = [System.Drawing.Image]::FromFile($env:MIRAI_PASTE_PATH)
$png = New-Object System.IO.MemoryStream
$image.Save($png, [System.Drawing.Imaging.ImageFormat]::Png)
$data = New-Object System.Windows.Forms.DataObject
$data.SetImage($image)
$data.SetData('PNG', $png)
[System.Windows.Forms.Clipboard]::SetDataObject($data, $true)
