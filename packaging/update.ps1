param([version]$CurrentVersion, [switch]$Manual)
$ErrorActionPreference = 'Stop'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
function Show-Note([string]$Text, [string]$Buttons = 'OK') {
    Add-Type -AssemblyName System.Windows.Forms
    return [Windows.Forms.MessageBox]::Show($Text, '赛博小蜗 · 更新', $Buttons, 'Information')
}
function Invoke-CyberSnailUpdate([version]$CurrentVersion, [bool]$Manual) {
$requestedInstall = $false
$mutex = [Threading.Mutex]::new($false, 'Local\CyberSnail.ReleaseCheck')
$owns = $false
try {
    try { $owns = $mutex.WaitOne(0) } catch [Threading.AbandonedMutexException] { $owns = $true }
    if (!$owns) { if ($Manual) { [void](Show-Note '更新检查正在进行中。') }; return }
    $state = Join-Path $env:LOCALAPPDATA 'CyberSnail\Updates'
    [void][IO.Directory]::CreateDirectory($state)
    $stamp = Join-Path $state 'last-check'
    if (!$Manual -and (Test-Path -LiteralPath $stamp) -and (Get-Item -LiteralPath $stamp).LastWriteTimeUtc -gt [DateTime]::UtcNow.AddDays(-1)) { return }
    $repo = 'ykq-995/CyberSnail'
    $headers = @{'User-Agent'="CyberSnail/$CurrentVersion"; Accept='application/vnd.github+json'}
    $release = Invoke-RestMethod "https://api.github.com/repos/$repo/releases/latest" -Headers $headers -TimeoutSec 15
    $tag = [string]$release.tag_name
    if ($release.draft -or $release.prerelease -or $tag -cnotmatch '^v(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$') { throw '发布标签格式无效。' }
    $version = [version]$tag.Substring(1)
    [IO.File]::WriteAllText($stamp,$tag)
    if ($version -le $CurrentVersion) { if ($Manual) { [void](Show-Note "当前已是最新正式版 $CurrentVersion。") }; return }
    if ((Show-Note "发现新版 $version，当前为 $CurrentVersion。现在从 GitHub 下载并启动安装程序吗？" 'YesNo') -ne 'Yes') { return }
    $requestedInstall = $true
    $name = "CyberSnail-$version-windows-x64-setup.exe"
    $url = "https://github.com/$repo/releases/download/$tag/$name"
    $assets = @($release.assets | Where-Object { $_.name -ceq $name -and $_.browser_download_url -ceq $url })
    if ($assets.Count -ne 1 -or $assets[0].digest -cnotmatch '^sha256:[a-f0-9]{64}$') { throw '该版本缺少可校验的 Windows x64 安装包。' }
    $temp = Join-Path $state ([Guid]::NewGuid().ToString('N') + '.part')
    try {
        Invoke-WebRequest $url -UseBasicParsing -Headers @{'User-Agent'="CyberSnail/$CurrentVersion"} -OutFile $temp -TimeoutSec 240
        $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $temp).Hash.ToLowerInvariant()
        if ("sha256:$hash" -cne $assets[0].digest) { throw '安装包校验失败。' }
        $setup = Join-Path $state $name
        Move-Item -LiteralPath $temp -Destination $setup -Force
        Start-Process -FilePath $setup
    } finally { if (Test-Path -LiteralPath $temp) { Remove-Item -LiteralPath $temp } }
} catch {
    if ($Manual -or $requestedInstall) { [void](Show-Note ("更新未完成。" + [Environment]::NewLine + $_.Exception.Message)) }
} finally {
    if ($owns) { $mutex.ReleaseMutex() }
    $mutex.Dispose()
}

}
if ($MyInvocation.InvocationName -ne '.') { if (!$CurrentVersion) { throw 'CurrentVersion required' }; Invoke-CyberSnailUpdate $CurrentVersion $Manual.IsPresent }