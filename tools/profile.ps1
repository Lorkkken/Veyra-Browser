# PowerShell 7.4+, dedicated profile. Do not interact with the test window.
param([string]$Exe = "$PSScriptRoot\..\target\release\Veyra.exe")
$ErrorActionPreference = 'Stop'
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class VeyraProbe {
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr hwnd,uint msg,UIntPtr key,IntPtr data);
    [DllImport("user32.dll")] public static extern uint GetGuiResources(IntPtr process,uint kind);
}
"@
$Exe = (Resolve-Path $Exe).Path
$folder = Join-Path (Split-Path $Exe) ("probe-" + [guid]::NewGuid().ToString("N") + ".WebView2")
$seen = @{}
$connections = @{}
function Get-VeyraTree {
    $members = @($app.Id)
    $children = @(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" -Property ProcessId,ParentProcessId)
    do {
        $n = $members.Count
        foreach ($child in $children) {
            if ($child.ParentProcessId -in $members -and $child.ProcessId -notin $members) {
                $members += [int]$child.ProcessId
            }
        }
    } while ($members.Count -gt $n)
    foreach ($process in Get-Process -Id $members -ErrorAction SilentlyContinue) {
        $seen[$process.Id] = $true
        $process
    }
}
function Read-VeyraNetwork {
    foreach ($line in netstat.exe -ano) {
        $v = $line.Trim() -split '\s+'
        if ($v[0] -in 'TCP','UDP' -and $seen.ContainsKey([int]$v[-1])) {
            $owner = if ([int]$v[-1] -eq $app.Id) {'host'} else {'engine'}
            $connections["$owner $($v[0]) $($v[2]) $($v[3])"] = $true
        }
    }
}
function Measure-VeyraStage($label) {
    $first = @(Get-VeyraTree)
    if ($first.Count -lt 2) { throw 'WebView2 process tree unavailable' }
    $cpu = @{}
    foreach ($p in $first) { $cpu[$p.Id] = $p.CPU }
    $clock = [Diagnostics.Stopwatch]::StartNew()
    do { Read-VeyraNetwork; Start-Sleep -Milliseconds 400 } while ($clock.Elapsed.TotalSeconds -lt 5)
    $last = @(Get-VeyraTree)
    $used = 0.0
    foreach ($p in $last) { if ($cpu.ContainsKey($p.Id)) { $used += $p.CPU - $cpu[$p.Id] } }
    $app.Refresh()
    [pscustomobject]@{
        Stage=$label; Processes=$last.Count
        WorkingMiB=[math]::Round(($last | Measure-Object WorkingSet64 -Sum).Sum / 1MB,1)
        PrivateMiB=[math]::Round(($last | Measure-Object PrivateMemorySize64 -Sum).Sum / 1MB,1)
        CorePct=[math]::Round(100*$used/$clock.Elapsed.TotalSeconds,2)
        HostHandles=$app.HandleCount
        GDI=[VeyraProbe]::GetGuiResources($app.Handle,0)
        USER=[VeyraProbe]::GetGuiResources($app.Handle,1)
    } | ConvertTo-Json -Compress
}
function Send-VeyraAction([int]$action) {
    if ($app.HasExited -or ![VeyraProbe]::PostMessageW($app.MainWindowHandle,0x8001,$action,0)) {throw 'Action failed'}
    Start-Sleep -Milliseconds 380
}
$timer = [Diagnostics.Stopwatch]::StartNew()
$app = Start-Process $Exe -Environment @{WEBVIEW2_USER_DATA_FOLDER=$folder} -PassThru
try {
    do {
        Start-Sleep -Milliseconds 10
        $app.Refresh()
        if ($app.HasExited -or $timer.Elapsed.TotalSeconds -gt 20) {throw 'Startup failed'}
    } until ($app.MainWindowHandle -ne 0)
    "WindowMs=$($timer.ElapsedMilliseconds) Bytes=$((Get-Item $Exe).Length) Windows=$([Environment]::OSVersion.Version) CPUs=$([Environment]::ProcessorCount)"
    1..6 | ForEach-Object { $null = Get-VeyraTree; Read-VeyraNetwork; Start-Sleep -Milliseconds 350 }
    if (!(Test-Path $folder)) {throw 'Profile override failed'}
    $runtime = Get-VeyraTree | Where-Object Id -ne $app.Id | Select-Object -First 1
    "Runtime=$($runtime.FileVersion)"
    Measure-VeyraStage 'one'
    foreach ($round in 1..2) {
        1..5 | ForEach-Object { Send-VeyraAction 1 }
        Start-Sleep -Seconds 2
        Measure-VeyraStage "six-$round"
        1..5 | ForEach-Object { Send-VeyraAction 3 }
        Start-Sleep -Seconds 2
        Measure-VeyraStage "back-$round"
    }
    $connections.Keys | Sort-Object
} finally {
    if (!$app.HasExited) { $null = $app.CloseMainWindow(); $null = $app.WaitForExit(8000) }
    Start-Sleep -Seconds 2
    "Remaining=$(@(Get-Process -Id @($seen.Keys) -ErrorAction SilentlyContinue).Count)"
}
