#Requires -Version 7.0
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

function Find-InnoCompiler {
    $paths = @(Get-Command ISCC.exe -CommandType Application -ErrorAction SilentlyContinue | ForEach-Object Source)
    foreach ($version in 7,6) {
        foreach ($base in @($env:ProgramFiles, $env:ProgramW6432, [Environment]::GetFolderPath('ProgramFilesX86'), "$env:LOCALAPPDATA\Programs")) {
            if ($base) { $paths += Join-Path $base "Inno Setup $version\ISCC.exe" }
        }
    }
    $compiler = $paths | Where-Object { $_ -and (Test-Path -LiteralPath $_ -PathType Leaf) } | Select-Object -First 1
    if (!$compiler) { throw 'ISCC.exe not found. Install Inno Setup 7 or a recent 6.x release.' }
    $compiler
}

function Find-Dumpbin {
    $tool = Get-Command dumpbin.exe -CommandType Application -ErrorAction SilentlyContinue
    if ($tool) { return $tool.Source }
    $vswhere = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (Test-Path -LiteralPath $vswhere) {
        $bin = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -find 'VC\Tools\MSVC\**\bin\Hostx64\x64\dumpbin.exe' | Select-Object -First 1
        if ($bin) { return $bin }
    }
    throw 'Install Visual Studio Desktop development with C++ (x64) or use its developer shell.'
}

function Assert-ReleaseFile([string]$Path) {
    if (!(Test-Path -LiteralPath $Path -PathType Leaf) -or (Get-Item -LiteralPath $Path).Length -eq 0) {
        throw "Missing or empty release input/output: $Path"
    }
}

Push-Location $PSScriptRoot
try {
    foreach ($tool in 'rustc','cargo') { $null = Get-Command $tool -CommandType Application -ErrorAction Stop }
    $hostInfo = & rustc -vV
    if ($LASTEXITCODE -ne 0 -or $hostInfo -notcontains 'host: x86_64-pc-windows-msvc') {
        throw 'Rust stable x86_64-pc-windows-msvc is required.'
    }
    $iscc = Find-InnoCompiler
    $dumpbin = Find-Dumpbin
    Write-Host "Compiler $iscc"
    $sysroot = & rustc --print sysroot
    if ($LASTEXITCODE -ne 0) { throw 'Could not locate Rust sysroot.' }
    $rustNotice = Join-Path $sysroot 'share/doc/rust/COPYRIGHT-library.html'
    Assert-ReleaseFile $rustNotice
    $docs = @('THIRD_PARTY_NOTICES.txt','README.md','BUILD.md','CHANGELOG.md','PRIVACY.md','SECURITY.md','PERFORMANCE.md')
    foreach ($file in $docs + @('packaging/veyra.iss','packaging/veyra.rc','assets/icons/veyra.webp','assets/icons/veyra.ico')) {
        Assert-ReleaseFile $file
    }
    foreach ($size in 16,24,32,48,64,128,256,512,1024) { Assert-ReleaseFile "assets/icons/veyra-$size.png" }
    $manifest = & cargo metadata --format-version 1 --no-deps --locked | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw 'Cannot read Cargo package metadata.' }
    $version = $manifest.packages[0].version
    & cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw 'Cargo Release build failed. Check MSVC and Windows SDK rc.exe.' }
    $binary = Join-Path $manifest.target_directory 'release/Veyra.exe'
    Assert-ReleaseFile $binary
    $info = (Get-Item -LiteralPath $binary).VersionInfo
    if ($info.ProductVersion -ne $version -or $info.CompanyName -ne 'Lorkken' -or $info.OriginalFilename -cne 'Veyra.exe') {
        throw 'Unexpected application version or publisher.'
    }
    $imports = & $dumpbin /nologo /dependents $binary
    if ($LASTEXITCODE -ne 0) { throw 'Cannot read PE imports.' }
    # The loader and MSVC runtime are static. Only Windows components may be external.
    $dlls = @($imports | ForEach-Object { if ($_ -match '^\s*([^\s]+\.dll)\s*$') { $Matches[1] } })
    if (!$dlls.Count) { throw 'No PE imports found.' }
    foreach ($dll in $dlls) {
        if ($dll -notmatch '^(api-ms-win-|ext-ms-win-)' -and
            ($dll -match '^(WebView2Loader|vcruntime|msvcp|concrt)' -or !(Test-Path -LiteralPath (Join-Path ([Environment]::SystemDirectory) $dll)))) {
            throw "Unexpected external dependency $dll. Check .cargo/config.toml and the selected toolchain."
        }
    }
    $dist = New-Item -ItemType Directory -Force -Path 'dist'
    $name = "Veyra-v.$version-stable"
    $portable = "$name.exe"
    $installer = "$name-Setup.exe"
    Copy-Item -LiteralPath $binary -Destination (Join-Path $dist.FullName $portable) -Force
    Copy-Item -LiteralPath $docs -Destination $dist.FullName -Force
    Copy-Item -LiteralPath $rustNotice -Destination 'dist/RUST-LIBRARY.html' -Force
    & $iscc /Qp 'packaging/veyra.iss'
    if ($LASTEXITCODE -ne 0) { throw "ISCC failed with exit code $LASTEXITCODE." }
    Assert-ReleaseFile (Join-Path $dist.FullName $installer)
    $setup = (Get-Item (Join-Path $dist.FullName $installer)).VersionInfo
    # ISCC pads fixed-width VERSIONINFO strings with spaces.
    if ($setup.ProductVersion.TrimEnd() -ne $version -or $setup.CompanyName.TrimEnd() -ne $info.CompanyName) {
        throw 'Installer and application versions or publishers differ.'
    }
    $sums = foreach ($name in $portable,$installer) {
        $item = Get-Item -LiteralPath (Join-Path $dist.FullName $name)
        $hash = (Get-FileHash -LiteralPath $item.FullName -Algorithm SHA256).Hash
        Write-Host "$name  $($item.Length) bytes  SHA-256 $hash"
        "$hash  $name"
    }
    Set-Content -LiteralPath 'dist/SHA256SUMS.txt' -Value $sums -Encoding ascii
    Write-Host "Built Veyra Browser $version for Windows x64."
} finally {
    Pop-Location
}
