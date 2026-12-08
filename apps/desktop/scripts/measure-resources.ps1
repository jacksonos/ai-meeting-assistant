<#
.SYNOPSIS
  Mide CPU y RAM de AI Meeting Copilot: proceso principal + procesos WebView2 hijos.

.DESCRIPTION
  Muestrea el árbol de procesos cada -IntervalSeconds durante -DurationSeconds,
  escribe un CSV y muestra media y máximo. La CPU se expresa como % del total
  de la máquina (todos los núcleos lógicos), igual que el Administrador de tareas.
  Objetivos de idle: CPU < 3 %, RAM < 150 MB (docs/06-quality/performance-metrics.md).

.EXAMPLE
  pnpm dev:desktop          # en otra terminal, y esperar a que aparezca el overlay
  .\apps\desktop\scripts\measure-resources.ps1 -DurationSeconds 120
#>
param(
  [string]$ProcessName = "copilot-desktop",
  [int]$DurationSeconds = 60,
  [int]$IntervalSeconds = 2,
  [string]$OutCsv = "resources-$(Get-Date -Format yyyyMMdd-HHmmss).csv"
)

$ErrorActionPreference = "Stop"

$root = Get-Process -Name $ProcessName -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $root) { throw "No se encontró el proceso '$ProcessName'. Arranca la app primero." }

function Get-ProcessTreeIds([int]$RootId) {
  $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId
  $ids = New-Object System.Collections.Generic.List[int]
  $ids.Add($RootId)
  $i = 0
  while ($i -lt $ids.Count) {
    $parent = $ids[$i]
    foreach ($p in $all) {
      $id = [int]$p.ProcessId
      if ($p.ParentProcessId -eq $parent -and -not $ids.Contains($id)) { $ids.Add($id) }
    }
    $i++
  }
  return $ids
}

function Get-Sample([int]$RootId) {
  $procs = @(Get-Process -Id (Get-ProcessTreeIds $RootId) -ErrorAction SilentlyContinue)
  $times = @{}
  $private = 0L
  $workingSet = 0L
  foreach ($p in $procs) {
    try { $times[$p.Id] = $p.TotalProcessorTime.TotalSeconds } catch { continue }
    $private += $p.PrivateMemorySize64
    $workingSet += $p.WorkingSet64
  }
  return @{ Count = $procs.Count; Times = $times; Private = $private; WorkingSet = $workingSet }
}

$cores = [Environment]::ProcessorCount
$rows = New-Object System.Collections.Generic.List[object]
$clock = [Diagnostics.Stopwatch]::StartNew()
$prev = Get-Sample $root.Id
$prevT = $clock.Elapsed.TotalSeconds

Write-Host "Midiendo '$ProcessName' (PID $($root.Id)) durante $DurationSeconds s..."
while ($clock.Elapsed.TotalSeconds -lt $DurationSeconds) {
  Start-Sleep -Seconds $IntervalSeconds
  if (-not (Get-Process -Id $root.Id -ErrorAction SilentlyContinue)) {
    Write-Warning "El proceso terminó; se detiene la medición."
    break
  }
  $now = $clock.Elapsed.TotalSeconds
  $sample = Get-Sample $root.Id
  # CPU time consumed since the previous sample, only for processes seen in both.
  $cpuSeconds = 0.0
  foreach ($id in $sample.Times.Keys) {
    if ($prev.Times.ContainsKey($id)) { $cpuSeconds += $sample.Times[$id] - $prev.Times[$id] }
  }
  $row = [pscustomobject]@{
    Seconds      = [math]::Round($now, 1)
    Processes    = $sample.Count
    CpuPercent   = [math]::Round($cpuSeconds / (($now - $prevT) * $cores) * 100, 2)
    PrivateMB    = [math]::Round($sample.Private / 1MB, 1)
    WorkingSetMB = [math]::Round($sample.WorkingSet / 1MB, 1)
  }
  $rows.Add($row)
  Write-Host ("{0,6}s  procs={1,2}  cpu={2,6}%  private={3,7} MB  ws={4,7} MB" -f `
      $row.Seconds, $row.Processes, $row.CpuPercent, $row.PrivateMB, $row.WorkingSetMB)
  $prev = $sample
  $prevT = $now
}

if ($rows.Count -eq 0) { throw "Sin muestras." }
$rows | Export-Csv -Path $OutCsv -NoTypeInformation -Encoding UTF8

$summary = foreach ($metric in "CpuPercent", "PrivateMB", "WorkingSetMB") {
  $m = $rows | Measure-Object -Property $metric -Average -Maximum
  [pscustomobject]@{ Metrica = $metric; Media = [math]::Round($m.Average, 2); Maximo = $m.Maximum }
}
$summary | Format-Table -AutoSize
Write-Host "CSV: $OutCsv"
