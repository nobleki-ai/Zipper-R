# Takes the four pictures used in README.md. They show made-up names only (see src/demo.rs).
#
#   cargo build --release
#   powershell -File scripts\make-screenshots.ps1
#
# The program is started once per picture with --screenshot, saves the window and exits.
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
$exe = Join-Path $root "target\release\zipper-r.exe"
if (-not (Test-Path $exe)) { throw "Build first:  cargo build --release" }
New-Item -ItemType Directory -Force docs\screenshots | Out-Null

$shots = @(
    @{ file = "empty";   args = @("--demo=empty") },
    @{ file = "open";    args = @("--demo") },
    @{ file = "extract"; args = @("--demo=extract") },
    @{ file = "dark";    args = @("--demo", "--dark") }
)
foreach ($s in $shots) {
    $out = "docs\screenshots\$($s.file).png"
    Remove-Item $out -ErrorAction SilentlyContinue
    $p = Start-Process -FilePath $exe -ArgumentList (@("--screenshot", $out) + $s.args) -Wait -PassThru
    if ($p.ExitCode -ne 0 -or -not (Test-Path $out)) { throw "No picture for $($s.file) (exit $($p.ExitCode))" }
    "{0}: {1:N0} bytes" -f $out, (Get-Item $out).Length
}
