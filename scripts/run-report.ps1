# Starts Notora with a throwaway data folder and the given switches, waits for a report file the app writes
# into <data dir>\reports\, prints it and closes the app. Nothing outside the temporary folders is touched.
# After the report it waits -SettleSec seconds and prints the memory of the app and its WebView2 processes:
# "private" is the private working set (what Task Manager shows as Memory), "total" counts shared pages too.
# Usage: powershell -File scripts\run-report.ps1 -Report selftest.json -AppArgs '--demo','--selftest'
param(
  [string]$Exe = "$PSScriptRoot\..\src-tauri\target\release\Notora.exe",
  [Parameter(Mandatory = $true)][string]$Report,
  [string[]]$AppArgs = @('--demo'),
  [int]$TimeoutSec = 60,
  [int]$SettleSec = 4,
  [string]$DataDir = ''
)

if (-not $DataDir) { $DataDir = Join-Path ([IO.Path]::GetTempPath()) ("notora-run-" + [Guid]::NewGuid().ToString('N').Substring(0, 8)) }
New-Item -ItemType Directory -Force $DataDir | Out-Null
$env:NOTORA_DATA_DIR = $DataDir
$file = Join-Path $DataDir "reports\$Report"
$sw = [Diagnostics.Stopwatch]::StartNew()
$p = Start-Process -FilePath $Exe -ArgumentList ($AppArgs | ForEach-Object { if ($_ -match '\s') { '"' + $_ + '"' } else { $_ } }) -PassThru

function Get-Tree([int]$rootId) {
  $all = Get-CimInstance Win32_Process
  $ids = New-Object System.Collections.Generic.List[int]
  $ids.Add($rootId)
  for ($i = 0; $i -lt $ids.Count; $i++) {
    foreach ($c in $all | Where-Object { $_.ParentProcessId -eq $ids[$i] }) { $ids.Add([int]$c.ProcessId) }
  }
  return $ids
}

try {
  while ($sw.Elapsed.TotalSeconds -lt $TimeoutSec -and -not (Test-Path $file)) { Start-Sleep -Milliseconds 200 }
  if (Test-Path $file) {
    Start-Sleep -Milliseconds 300
    Get-Content $file -Raw -Encoding UTF8
    Start-Sleep -Seconds $SettleSec
    $ids = Get-Tree $p.Id
    $private = 0; $total = 0
    foreach ($i in $ids) {
      $q = Get-Process -Id $i -ErrorAction SilentlyContinue
      if ($q) { $total += $q.WorkingSet64 }
      $perf = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Filter "IDProcess=$i" -ErrorAction SilentlyContinue
      if ($perf) { $private += $perf.WorkingSetPrivate }
    }
    Write-Output ("processes in the tree: {0}; private working set: {1:N0} MB; total working set: {2:N0} MB" -f $ids.Count, ($private / 1MB), ($total / 1MB))
  }
  else { Write-Output "no report after $TimeoutSec s" }
}
finally {
  if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force }
  Start-Sleep -Milliseconds 500
  Get-CimInstance Win32_Process | Where-Object { $_.Name -eq 'msedgewebview2.exe' -and $_.CommandLine -like "*$([IO.Path]::GetFileName($DataDir))*" } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
}
