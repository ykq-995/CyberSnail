param(
    [string]$Installer = (Join-Path $PSScriptRoot 'build\CyberSnail-1.2.0.msi')
)

$ErrorActionPreference = 'Stop'
$installerPath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Installer)
$compiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
if (!(Test-Path -LiteralPath $compiler)) {
    $compiler = Join-Path $env:WINDIR 'Microsoft.NET\Framework\v4.0.30319\csc.exe'
}

Push-Location -LiteralPath $PSScriptRoot
try {
    New-Item -ItemType Directory -Force -Path 'build' | Out-Null
    $options = @('/nologo', '/codepage:65001', '/target:winexe', '/optimize+', '/warnaserror+',
        '/out:build\CyberSnail.exe', '/win32manifest:app.manifest', '/win32icon:assets\Pet.ico',
        '/resource:assets\Pet.png,Pet.png', '/resource:assets\Pet.ico,Pet.ico',
        '/r:System.Windows.Forms.dll', '/r:System.Drawing.dll')
    $sources = @('.\Program.cs', '.\PetWindow.cs', '.\EyeMotion.cs', '.\CometTrail.cs', '.\LayerSurface.cs', '.\Recycle.cs')
    & $compiler @options @sources
    if ($LASTEXITCODE -ne 0) { throw 'The application build failed.' }
    python .\package.py $installerPath
    if ($LASTEXITCODE -ne 0) { throw 'The installer build failed.' }
}
finally { Pop-Location }
