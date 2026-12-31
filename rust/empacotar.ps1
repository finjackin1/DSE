# Compila e empacota a versão em Rust: dist-rust\DSE\ e dist-rust\DSE-<versão>-windows.zip.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$versao = [regex]::Match((Get-Content Cargo.toml -Raw), '(?m)^version = "([\d.]+)"').Groups[1].Value
# Os caminhos deste PC ficam fora do programa.
$bandeiras = "build.rustflags=['-C','target-feature=+crt-static','--remap-path-prefix=$env:USERPROFILE=pc','--remap-path-prefix=$PSScriptRoot=DSE']"
cargo build --release --locked --config $bandeiras
if ($LASTEXITCODE) { throw 'não compilou' }

$sai = Join-Path (Split-Path $PSScriptRoot) 'dist-rust'
$dse = Join-Path $sai 'DSE'
New-Item -ItemType Directory -Force $dse | Out-Null
Copy-Item target\release\dse.exe "$dse\DSE.App.exe" -Force
Copy-Item ..\LICENSE, README.md, THIRD-PARTY-NOTICES.txt $dse -Force

# As telas têm de se desenhar antes de virar zip.
$p = Start-Process "$dse\DSE.App.exe" '--autoteste' -PassThru -Wait
if ($p.ExitCode) { throw "autoteste falhou: $dse\relatorios\autoteste.txt" }
Remove-Item "$dse\relatorios\autoteste.txt"; Remove-Item "$dse\relatorios"

$zip = Join-Path $sai "DSE-$versao-windows.zip"
& "$env:SystemRoot\System32\tar.exe" -a -c -f $zip -C $dse DSE.App.exe LICENSE README.md THIRD-PARTY-NOTICES.txt
if ($LASTEXITCODE) { throw 'não zipou' }
Get-Item "$dse\DSE.App.exe", $zip | Select-Object Name, Length
