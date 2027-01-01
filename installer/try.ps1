# Cài, mở thử, báo tải file, rồi gỡ, trên một máy Windows thật.
param([string]$Setup, [string]$Shot, [string]$Tests)
$ErrorActionPreference = 'Stop'
$dir = "$env:LOCALAPPDATA\Programs\Vom"
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$gone = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Vom'
function Check($what, $ok) { if ($ok) { "ok    $what" } else { throw "HỎNG  $what" } }

# Các test riêng cho Windows.
if ($Tests) {
    & $Tests --test-threads 4
    Check 'test' ($LASTEXITCODE -eq 0)
}

Start-Process $Setup -ArgumentList '/S' -Wait
Check 'có Vom.exe' (Test-Path "$dir\Vom.exe")
Check 'có trong danh sách app' ((Get-ItemProperty $gone).DisplayName -eq 'Vòm')
Check 'chạy cùng Windows' ((Get-ItemProperty $run).Vom -eq "`"$dir\Vom.exe`"")

Start-Process "$dir\Vom.exe"
Start-Sleep 12
$p = @(Get-Process Vom -ErrorAction SilentlyContinue)
Check 'đang chạy' ($p.Count -eq 1)
"RAM: {0:N1} MB, of its own {1:N1} MB" -f ($p[0].WorkingSet64 / 1MB), ($p[0].PrivateMemorySize64 / 1MB)
"OpenGL dự phòng: $(Test-Path "$env:APPDATA\Vom\opengl.txt"), đã thấy hình: $(Get-Content "$env:APPDATA\Vom\direct3d.txt" -ErrorAction SilentlyContinue)"

# Trình duyệt tải file: ghi vào tên tạm, xong mới đổi sang tên thật.
$down = (New-Object -ComObject Shell.Application).NameSpace('shell:Downloads').Self.Path
Set-Content "$down\Unconfirmed 1.crdownload" ('x' * 300000)
Rename-Item "$down\Unconfirmed 1.crdownload" 'thử tải.txt'
Start-Sleep 2
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$i = New-Object System.Drawing.Bitmap $b.Width, $b.Height
[System.Drawing.Graphics]::FromImage($i).CopyFromScreen(0, 0, 0, 0, $i.Size)
$i.Save((Join-Path (Get-Location) $Shot))

# Chữ vàng của thông báo nằm giữa mép trên màn hình.
$gold = 0
for ($x = [int]($b.Width / 2) - 200; $x -lt $b.Width / 2 + 200; $x++) {
    for ($y = 0; $y -lt 60; $y++) {
        $c = $i.GetPixel($x, $y)
        if ($c.R -gt 200 -and $c.G -gt 150 -and $c.B -lt 120) { $gold++ }
    }
}
"Điểm ảnh vàng: $gold"
Check 'notch báo tải xong' ($gold -gt 60)

# Cài đè lúc app đang chạy, rồi gỡ.
Start-Process $Setup -ArgumentList '/S' -Wait
Check 'cài đè đóng bản cũ' (-not (Get-Process Vom -ErrorAction SilentlyContinue))
Start-Process "$dir\Vom.exe"
Start-Sleep 5
Check 'mở lại được' (@(Get-Process Vom -ErrorAction SilentlyContinue).Count -eq 1)
Start-Process "$dir\Uninstall.exe" -ArgumentList '/S' -Wait
Start-Sleep 8
Check 'gỡ sạch chương trình' (-not (Test-Path "$dir\Vom.exe"))
Check 'gỡ khỏi danh sách app' (-not (Test-Path $gone))
Check 'giữ lại dữ liệu' (Test-Path "$env:APPDATA\Vom")
