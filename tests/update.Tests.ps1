# Offline exercise of the production updater. Downloads and installer launches are intercepted.
$ErrorActionPreference = 'Stop'
$root = Join-Path ([IO.Path]::GetTempPath()) ("CyberSnail-update-test-" + [guid]::NewGuid())
$original = $env:LOCALAPPDATA
try {
    $env:LOCALAPPDATA = $root
    . (Join-Path $PSScriptRoot '..\packaging\update.ps1')
    $script:starts = 0
    $script:downloads = 0
    $script:answer = 'Yes'
    function Show-Note($Text,$Buttons) { $script:message = $Text; return $script:answer }
    function Invoke-RestMethod { return $script:release }
    function Invoke-WebRequest($OutFile) { $script:downloads++; [IO.File]::WriteAllBytes($OutFile,[byte[]](1,2,3)) }
    function Start-Process($FilePath) { if (!(Test-Path -LiteralPath $FilePath)) { throw 'Missing verified payload' }; $script:starts++ }
    $name='CyberSnail-2.1.0-windows-x64-setup.exe'
    $url="https://github.com/ykq-995/CyberSnail/releases/download/v2.1.0/$name"
    $asset=@{name=$name;browser_download_url=$url;digest='sha256:039058c6f2c0cb492c533b0a4d14ef77cc0f78abccced5287d84a1a2011cfb81'}
    $script:release=@{tag_name='v2.1.0';draft=$false;prerelease=$false;assets=@($asset)}
    Invoke-CyberSnailUpdate ([version]'2.0.0') $true
    if ($starts -ne 1 -or $downloads -ne 1) { throw "Valid update failed: $message" }
    Invoke-CyberSnailUpdate ([version]'2.0.0') $false
    Invoke-CyberSnailUpdate ([version]'2.1.0') $true
    Invoke-CyberSnailUpdate ([version]'3.0.0') $true
    $script:answer='No'
    Invoke-CyberSnailUpdate ([version]'2.0.0') $true
    $script:answer='Yes'
    $asset.browser_download_url='https://example.invalid/installer.exe'
    Invoke-CyberSnailUpdate ([version]'2.0.0') $true
    $asset.browser_download_url=$url
    if ($downloads -ne 1) {throw 'Unexpected download'}
    $asset.digest=('sha256:' + '0'*64)
    Invoke-CyberSnailUpdate ([version]'2.0.0') $true
    if ($starts -ne 1 -or $downloads -ne 2) {throw 'Corrupt download accepted'}
    $script:release.prerelease=$true
    Invoke-CyberSnailUpdate ([version]'2.0.0') $true
    if ($downloads -ne 2) {throw 'Unexpected prerelease download'}
    Write-Output 'Updater: version ordering, daily check, decline, source, hash, prerelease and verified installer handoff passed.'
} finally {
    $env:LOCALAPPDATA=$original
    $testDir=[IO.Path]::GetFullPath($root)
    if ([IO.Path]::GetDirectoryName($testDir) -eq [IO.Path]::GetTempPath().TrimEnd('\') -and [IO.Path]::GetFileName($testDir) -match '^CyberSnail-update-test-[a-f0-9-]{36}$' -and (Test-Path -LiteralPath $testDir)) {Remove-Item -LiteralPath $testDir -Recurse}
}
