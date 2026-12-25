param(
    [Parameter(Mandatory = $true)][string]$BrowserExe,
    [int]$Seconds = 30
)
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path -LiteralPath $BrowserExe).Path
$deadline = [DateTime]::UtcNow.AddSeconds($Seconds)
$seen = @{}
while ([DateTime]::UtcNow -lt $deadline) {
    $processes = @(Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, Name, ExecutablePath)
    $ids = [System.Collections.Generic.HashSet[uint32]]::new()
    foreach ($p in $processes) {
        if ($p.ExecutablePath -eq $exe) { [void]$ids.Add([uint32]$p.ProcessId) }
    }
    do {
        $changed = $false
        foreach ($p in $processes) {
            if ($ids.Contains([uint32]$p.ParentProcessId) -and $ids.Add([uint32]$p.ProcessId)) {
                $changed = $true
            }
        }
    } while ($changed)
    foreach ($id in $ids) {
        $p = $processes | Where-Object ProcessId -eq $id | Select-Object -First 1
        $connections = Get-NetTCPConnection -OwningProcess $id -State Established -ErrorAction SilentlyContinue
        foreach ($c in $connections) {
            $key = "$($p.Name) $($c.RemoteAddress):$($c.RemotePort)"
            if (!$seen.ContainsKey($key)) {
                $seen[$key] = $true
                [pscustomobject]@{ Process = $p.Name; Remote = $c.RemoteAddress; Port = $c.RemotePort }
            }
        }
    }
    Start-Sleep -Milliseconds 500
}
