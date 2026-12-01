param([Parameter(Mandatory)][string]$Installer)
$ErrorActionPreference='Stop'
$testDir=Join-Path ([IO.Path]::GetTempPath()) ('CyberSnail-install-'+[guid]::NewGuid())
$keyPath='Software\Microsoft\Windows\CurrentVersion\Uninstall\{6A57D90B-518F-4669-B40A-5C4EB32288B3}_is1'
foreach ($view in 'Registry32','Registry64') {
    $key=[Microsoft.Win32.RegistryKey]::OpenBaseKey('CurrentUser',$view)
    try {if ($key.OpenSubKey($keyPath)) {throw 'Use a test account without an installed Rust edition.'}} finally {$key.Dispose()}
}
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class SnailSmoke {
    [DllImport("user32",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string cls,IntPtr title);
    [DllImport("user32")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd,out int pid);
    [DllImport("user32")] public static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32")] public static extern bool PostMessage(IntPtr hwnd,uint id,IntPtr w,IntPtr l);
}
"@
if ([SnailSmoke]::FindWindow('CyberSnail.Rust.Desktop',[IntPtr]::Zero) -ne [IntPtr]::Zero) {throw 'Exit the Rust pet before the smoke test.'}
$app=$null
try {
    $argsLine='/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /NOICONS /DIR="'+$testDir+'"'
    $setup=Start-Process -FilePath (Resolve-Path $Installer) -ArgumentList $argsLine -WindowStyle Hidden -Wait -PassThru
    if ($setup.ExitCode -ne 0) {throw "Install failed: $($setup.ExitCode)"}
    foreach ($file in 'cybersnail.exe','Pet.ico','update.ps1','unins000.exe') {
        if (!(Test-Path -LiteralPath (Join-Path $testDir $file))) {throw "Installed file missing: $file"}
    }
    $app=Start-Process (Join-Path $testDir 'cybersnail.exe') -WindowStyle Hidden -PassThru
    $deadline=[DateTime]::UtcNow.AddSeconds(10)
    do {
        Start-Sleep -Milliseconds 100
        $hwnd=[SnailSmoke]::FindWindow('CyberSnail.Rust.Desktop',[IntPtr]::Zero)
    } while ($hwnd -eq [IntPtr]::Zero -and !$app.HasExited -and [DateTime]::UtcNow -lt $deadline)
    $owner=0
    [void][SnailSmoke]::GetWindowThreadProcessId($hwnd,[ref]$owner)
    if ($owner -ne $app.Id) {throw "Missing desktop window. Exited=$($app.HasExited), title=$($app.MainWindowTitle), win=$($app.MainWindowHandle)"}
    Start-Sleep -Seconds 2
    if (![SnailSmoke]::IsWindowVisible($hwnd)){throw 'Pet did not appear'}
    [void][SnailSmoke]::PostMessage($hwnd,0x312,[IntPtr]1,[IntPtr]0)
    Start-Sleep -Milliseconds 2200
    if ([SnailSmoke]::IsWindowVisible($hwnd)){throw 'Pet did not park'}
    $second=Start-Process (Join-Path $testDir 'cybersnail.exe') -WindowStyle Hidden -PassThru
    if (!$second.WaitForExit(5000) -or $second.ExitCode -ne 0){throw 'Single-instance activation failed'}
    Start-Sleep -Milliseconds 400
    if (![SnailSmoke]::IsWindowVisible($hwnd)){throw 'Second launch did not recall pet'}
    [void][SnailSmoke]::PostMessage($hwnd,0x10,[IntPtr]0,[IntPtr]0)
    if (!$app.WaitForExit(5000) -or $app.ExitCode -ne 0){throw 'Desktop process failed to exit cleanly'}
    Write-Output 'Installer, desktop launch, hide, recall and shutdown passed.'
} finally {
    if ($app -and !$app.HasExited){$app.Kill();$app.WaitForExit()}
    $uninstall=Join-Path $testDir 'unins000.exe'
    if (Test-Path -LiteralPath $uninstall) {
        $u=Start-Process $uninstall -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' -WindowStyle Hidden -PassThru -Wait
        if ($u.ExitCode -ne 0 -or (Test-Path -LiteralPath (Join-Path $testDir 'cybersnail.exe'))){throw 'Test uninstall failed'}
        Write-Output 'Test uninstall passed.'
    }
}
