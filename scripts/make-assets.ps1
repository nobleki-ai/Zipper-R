# Redraws the icon and logo files in assets\ from the drawing in src\logo.rs.
#
#   cargo build --release
#   powershell -File scripts\make-assets.ps1
#
# Then rebuild: build.rs puts assets\zipper-r.ico into the .exe.
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
$exe = Join-Path $root "target\release\zipper-r.exe"
if (-not (Test-Path $exe)) { $exe = Join-Path $root "target\debug\zipper-r.exe" }
if (-not (Test-Path $exe)) { throw "Build first:  cargo build" }
New-Item -ItemType Directory -Force assets | Out-Null
function Run($a) {
    $p = Start-Process -FilePath $exe -ArgumentList $a -Wait -PassThru
    if ($p.ExitCode -ne 0) { throw "zipper-r $($a -join ' ') failed ($($p.ExitCode))" }
}
Run @("--write-ico", "assets\zipper-r.ico")
Run @("--write-icon", "assets\icon-256.png", "256")
Run @("--write-icon", "assets\icon-512.png", "512")
Run @("--write-svg", "assets\logo.svg")
Run @("--write-svg", "assets\icon.svg", "square")
Get-ChildItem assets | Select-Object Name, Length
