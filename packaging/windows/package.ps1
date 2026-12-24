# Crea el instalador y el .zip portátil en dist\. El instalador necesita Inno Setup 6.
$ErrorActionPreference = 'Stop'
Set-Location "$PSScriptRoot\..\.."
$version = $env:VERSION
if (-not $version) {
    $version = [regex]::Match((Get-Content -Raw Cargo.toml), '(?m)^version = "(.+?)"').Groups[1].Value
}
$target = 'x86_64-pc-windows-msvc'
# Incluye las bibliotecas de Visual C++ para que funcione en un Windows recién instalado.
$env:RUSTFLAGS = '-C target-feature=+crt-static'
cargo build --locked --release --target $target
if ($LASTEXITCODE) { exit $LASTEXITCODE }

$name = "yggdrasil-$version-windows-x64"
New-Item -ItemType Directory -Force dist | Out-Null
Compress-Archive -Force -DestinationPath "dist\$name.zip" `
    -Path "target\$target\release\yggdrasil.exe", LICENSE, NOTICE, licenses

$iscc = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe", "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe" |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Falta Inno Setup 6: https://jrsoftware.org/isdl.php' }
& $iscc "/DVersion=$version" "/DNumbers=$($version -replace '-.*')" "/F$name-setup" packaging\windows\yggdrasil.iss
exit $LASTEXITCODE
