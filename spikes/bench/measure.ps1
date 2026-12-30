#requires -Version 7.0
<#
.SYNOPSIS
  测量 gpui-demo 的空闲内存 / CPU，并打印日志里的启动耗时关键行。

.DESCRIPTION
  在 demo 已经启动（托盘已就绪）时运行本脚本，连续采样 DurationSec 秒：
    - WorkingSet：进程工作集（任务管理器“内存”列附近的口径）
    - Private：进程私有字节
    - CPU 占用(%)：总 CPU 时间增量 / 墙钟时间 / 逻辑核数
  并打印 %TEMP%\gpui-demo.log 中的 tray_ready、popup_opened、popup_closed 等关键行。
  冷启动耗时看日志第一行 process_start 到 tray_ready 的时间差（行首已是距进程启动的秒数）。

.EXAMPLE
  # 终端 1：启动 demo（--interval 15 每 15 秒弹一次，方便观察弹窗）
  cd D:\workspace\health-reminder\spikes\gpui-demo
  .\target\release\gpui-demo.exe --interval 15

  # 终端 2：等托盘图标出现后测 10 秒空闲状态
  D:\workspace\health-reminder\spikes\bench\measure.ps1 -ProcessName gpui-demo -DurationSec 10
#>
param(
    [string]$ProcessName = 'gpui-demo',
    [int]$DurationSec = 10,
    [int]$SampleMs = 500,
    [string]$LogPath = (Join-Path $env:TEMP 'gpui-demo.log')
)

$procs = @(Get-Process -Name $ProcessName -ErrorAction SilentlyContinue)
if ($procs.Count -eq 0) { Write-Error "未找到进程 $ProcessName，请先启动 gpui-demo.exe"; exit 1 }
if ($procs.Count -gt 1) { Write-Error "发现多个 $ProcessName 进程，请只保留一个实例"; exit 1 }
$p = $procs[0]

function Get-Snapshot([System.Diagnostics.Process]$proc) {
    $proc.Refresh()
    [pscustomobject]@{
        WorkingSetMB = [math]::Round($proc.WorkingSet64 / 1MB, 2)
        PrivateMB    = [math]::Round($proc.PrivateMemorySize64 / 1MB, 2)
        CpuSeconds   = $proc.TotalProcessorTime.TotalSeconds
        Threads      = $proc.Threads.Count
        Handles      = $proc.HandleCount
    }
}

$samples = [System.Collections.Generic.List[object]]::new()
$first = Get-Snapshot $p
$samples.Add($first)
$sw = [System.Diagnostics.Stopwatch]::StartNew()
while ($sw.Elapsed.TotalSeconds -lt $DurationSec) {
    Start-Sleep -Milliseconds $SampleMs
    if ($p.HasExited) { break }
    $samples.Add((Get-Snapshot $p))
}
$last = $samples[-1]
$wall = $sw.Elapsed.TotalSeconds
$cpuPct = if ($wall -gt 0) {
    [math]::Round((($last.CpuSeconds - $first.CpuSeconds) / $wall) * 100 / [Environment]::ProcessorCount, 3)
} else { 0 }

$ws = $samples | Measure-Object WorkingSetMB -Average -Maximum -Minimum
$pm = $samples | Measure-Object PrivateMB -Average -Maximum -Minimum

[pscustomobject]@{
    '进程'                 = "$($p.ProcessName) (PID $($p.Id))"
    '采样时长(s)'          = [math]::Round($wall, 1)
    '采样点数'             = $samples.Count
    'WorkingSet 均值(MB)'  = [math]::Round($ws.Average, 2)
    'WorkingSet 峰值(MB)'  = [math]::Round($ws.Maximum, 2)
    'Private 均值(MB)'     = [math]::Round($pm.Average, 2)
    'Private 峰值(MB)'     = [math]::Round($pm.Maximum, 2)
    'CPU 占用(%)'          = $cpuPct
    '线程数'               = $last.Threads
    '句柄数'               = $last.Handles
} | Format-List

if (Test-Path -LiteralPath $LogPath) {
    Write-Host "--- 日志关键行 ($LogPath) ---"
    Get-Content -LiteralPath $LogPath |
        Select-String -Pattern 'tray_ready|popup_opened|popup_closed|interval_elapsed|snooze_scheduled|process_start|quit_requested' |
        ForEach-Object { $_.Line }
} else {
    Write-Host "（未找到日志 $LogPath，可用 --log 指定）"
}
