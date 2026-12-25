# Установка из локальной сборки Veyra Browser.
$ErrorActionPreference = 'Stop'
$exe = Join-Path $PSScriptRoot 'dist/windows/Veyra.exe'
if (!(Test-Path -LiteralPath $exe -PathType Leaf)) { throw 'Сначала выполните packaging/windows/build.ps1' }
& $exe --install
if ($LASTEXITCODE -ne 0) { throw 'Установка Veyra Browser не удалась' }
