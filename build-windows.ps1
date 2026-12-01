param([string]$InnoCompiler = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe")
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    $metadata = cargo metadata --no-deps --format-version 1 | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw 'cargo metadata failed' }
    $version = $metadata.packages[0].version
    if ((rustc -vV | Select-String 'host: x86_64-pc-windows-') -eq $null) { throw 'Use a native x64 Windows Rust toolchain.' }
    & .\tests\update.Tests.ps1
    cargo test --locked
    if ($LASTEXITCODE -ne 0) { throw 'Rust tests failed' }
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw 'Rust compilation failed' }
    & $InnoCompiler "/DAppVersion=$version" 'packaging\windows.iss'
    if ($LASTEXITCODE -ne 0) { throw 'Installer build failed' }
    $file = Get-Item "dist\CyberSnail-$version-windows-x64-setup.exe"
    $digest = (Get-FileHash $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    [IO.File]::WriteAllText(($file.FullName + '.sha256'), "$digest  $($file.Name)" + [Environment]::NewLine)
    Write-Output $file.FullName
} finally { Pop-Location }
