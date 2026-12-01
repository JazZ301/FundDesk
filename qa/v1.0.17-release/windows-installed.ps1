
$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class CountdownUi {
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hwnd);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hwnd, int cmd);
}
"@
$share='\\Mac\AllFiles\Volumes\Ju SSD\project\fund_win'
$stage='C:\dev\funddesk-v1017-public'
$setup=Join-Path $stage 'refresh-setup.exe'
$data=Join-Path $stage ([guid]::NewGuid().ToString())
New-Item -ItemType Directory $data | Out-Null
$board=Join-Path $data 'board.json'
Copy-Item -LiteralPath "$share\target\funddesk-countdown-fixture.json" $board
Copy-Item -LiteralPath "$share\release\v1.0.17\FundDesk-1.0.17-Windows-x64-setup.exe" $setup -Force
$exe=Join-Path $env:LOCALAPPDATA '基金看板\funddesk.exe'
Get-Process funddesk -ErrorAction SilentlyContinue | Stop-Process
$p=Start-Process $setup -ArgumentList '/S' -Wait -PassThru
if ($p.ExitCode) { throw "Installer exit $($p.ExitCode)" }
Get-FileHash -LiteralPath $exe
if ((Get-Item -LiteralPath $exe).VersionInfo.ProductVersion -ne '1.0.17') { throw 'Unexpected installed version' }
"Installer Authenticode: $((Get-AuthenticodeSignature -LiteralPath $setup).Status)"
$bytes=[IO.File]::ReadAllBytes($exe)
$pe=[BitConverter]::ToInt32($bytes,60)
if ([BitConverter]::ToUInt16($bytes,$pe+4) -ne 0x8664) { throw 'Expected x64 executable' }
$env:FUND_DESK_DATA_DIR=$data
$env:WEBVIEW2_USER_DATA_FOLDER=Join-Path $data 'webview'
$old=$null
try {
  $timer=[Diagnostics.Stopwatch]::StartNew()
  $old=Start-Process $exe -PassThru
  $ae=[Windows.Automation.AutomationElement]
  $root=$ae::RootElement
  $condition=New-Object Windows.Automation.PropertyCondition($ae::ProcessIdProperty,$old.Id)
  for ($i=0;$i -lt 45;$i++) {
    $win=$root.FindFirst([Windows.Automation.TreeScope]::Children,$condition)
    if ($win -and $win.Current.BoundingRectangle.Width -gt 0) { break }
    Start-Sleep -Milliseconds 300
  }
  if (!$win) { throw 'Missing App window' }
  [CountdownUi]::ShowWindow([IntPtr]$win.Current.NativeWindowHandle, 9) | Out-Null
  [CountdownUi]::SetForegroundWindow([IntPtr]$win.Current.NativeWindowHandle) | Out-Null
  "Fixture $data pid=$($old.Id), UIA session=$((Get-Process -Id $PID).SessionId)" 
  function Find-Button($label,[bool]$prefix=$false) {
    foreach ($e in $win.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition)) {
      $c=$e.Current
      if ($c.ControlType.ProgrammaticName -ne 'ControlType.Button' -or !$c.Name) { continue }
      if (($prefix -and $c.Name.StartsWith($label)) -or (!$prefix -and $c.Name -eq $label)) { return $e }
    }
  }
  function Get-Point {
    $e=Find-Button '上证指数' $true
    if ($e -and $e.Current.Name -match '上证指数\s+([\d,.]+)') { return $Matches[1] }
  }
  function Get-Checked {
    try { (Get-Content -LiteralPath $board -Raw | ConvertFrom-Json).snapshots.'110020'.estimateCheckedAt } catch {}
  }
  function Get-Snapshot {
    $point=$null; $stamp=$null; $remaining=$null
    foreach ($e in $win.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition)) {
      $n=$e.Current.Name
      if ($n -match '^上证指数\s+([\d,.]+)') { $point=$Matches[1] }
      if ($n -match '^(?:获取于\s+)?(\d{2}:\d{2}:\d{2})$') { $stamp=$Matches[1] }
      if ($n -match '^距下次刷新 (\d+) 秒$') { $remaining=[int]$Matches[1] }
    }
    [pscustomobject]@{Index=$point; Stamp=$stamp; Remaining=$remaining; Fund=(Get-Checked)}
  }
  for ($i=0;$i -lt 65;$i++) {
    $last=Get-Snapshot
    if ($last.Index -and $last.Stamp -and $last.Fund -and $last.Remaining) { break }
    Start-Sleep -Milliseconds 250
  }
  if (!$last.Index -or !$last.Stamp -or !$last.Fund -or !$last.Remaining) {
    "LAST $($last | ConvertTo-Json -Compress)"
    $elements=$win.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition)
    "UIA children $($elements.Count)"
    foreach ($e in $elements) {
      $n=$e.Current.Name
      if ($n -match '上证|获取于|下次|刷新|市场指数|加载|\d{2}:\d{2}:\d{2}') { "UIA <$n> $($e.Current.ControlType.ProgrammaticName)" }
    }
    throw 'Index, estimate or countdown unavailable'
  }
  "INITIAL $($last | ConvertTo-Json -Compress)"
  $moves=0
  for ($cycle=1;$cycle -le 3;$cycle++) {
    $before=$last
    $dueSeen=$false
    $completed=$false
    for ($i=0;$i -lt 65;$i++) {
      Start-Sleep -Milliseconds 200
      $last=Get-Snapshot
      if (!$last.Remaining -or $last.Remaining -le 2) { $dueSeen=$true }
      if ($dueSeen -and $last.Remaining -ge 3 -and $last.Stamp -and $last.Stamp -ne $before.Stamp -and $last.Fund -and $last.Fund -ne $before.Fund) { $completed=$true; break }
    }
    if (!$completed) { throw "Timed refresh $cycle failed: $($last | ConvertTo-Json -Compress)" }
    if ($last.Index -ne $before.Index) { $moves++ }
    "AUTO $cycle $($last | ConvertTo-Json -Compress)"
  }
  foreach ($button in @('刷新','马上刷新')) {
    for ($i=0;$i -lt 48;$i++) {
      Start-Sleep -Milliseconds 125
      $before=Get-Snapshot
      if ($before.Remaining -ge 2 -and $before.Remaining -le 4) { break }
    }
    if (!$before.Remaining -or $before.Remaining -lt 2 -or $before.Remaining -gt 4) { throw 'Manual test missed the trigger window' }
    $el=Find-Button $button
    if (!$el -or !$el.Current.IsEnabled) { throw "Unavailable button $button" }
    $el.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    $manual=[Diagnostics.Stopwatch]::StartNew()
    $completed=$false
    while ($manual.Elapsed.TotalSeconds -lt 2.3) {
      Start-Sleep -Milliseconds 100
      $last=Get-Snapshot
      if ($last.Stamp -and $last.Stamp -ne $before.Stamp -and $last.Fund -and $last.Fund -ne $before.Fund) { $completed=$true; break }
    }
    if (!$completed) { throw "Manual index/estimate refresh failed: $button $($last | ConvertTo-Json -Compress)" }
    "MANUAL $button $($last | ConvertTo-Json -Compress)"
  }
  $settings=Find-Button '设置'
  if (!$settings) { throw 'Missing settings button' }
  $settings.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
  Start-Sleep -Milliseconds 500
  $about=Find-Button '关于 版本与更新'
  if (!$about) { throw 'Missing about button' }
  $about.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
  Start-Sleep -Milliseconds 500
  $versionFound=$false
  foreach ($e in $win.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition)) {
    if ($e.Current.Name -eq '1.0.17') { $versionFound=$true; break }
  }
  if (!$versionFound) { throw 'Installed UI version not found' }
  $check=Find-Button '检查更新'
  if (!$check) { throw 'Missing update check button' }
  $check.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
  $current=$false
  for ($i=0;$i -lt 60;$i++) {
    foreach ($e in $win.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition)) {
      if ($e.Current.Name -like '*已是最新版本*') { $current=$true; break }
    }
    if ($current) { break }
    Start-Sleep -Milliseconds 250
  }
  if (!$current) { throw 'Missing updater current message' }
  'PASS Windows public app: timer, manual refresh and updater current state'
} finally {
  if ($old -and !$old.HasExited) { Stop-Process -Id $old.Id }
  Remove-Item Env:FUND_DESK_DATA_DIR -ErrorAction SilentlyContinue
  Remove-Item Env:WEBVIEW2_USER_DATA_FOLDER -ErrorAction SilentlyContinue
  Start-Sleep -Milliseconds 500
  Start-Process $exe
}
