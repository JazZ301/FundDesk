$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
$ae=[Windows.Automation.AutomationElement]
$p=Get-Process funddesk | Select-Object -First 1
$root=$ae::RootElement
$condition=New-Object Windows.Automation.PropertyCondition($ae::ProcessIdProperty,$p.Id)
$win=$root.FindFirst([Windows.Automation.TreeScope]::Children,$condition)
if (!$win) { throw 'Missing window' }
function Find-Button($label,[bool]$prefix=$false) {
  foreach ($e in $win.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition)) {
    $c=$e.Current
    if ($c.ControlType.ProgrammaticName -ne 'ControlType.Button' -or !$c.Name) { continue }
    if (($prefix -and $c.Name.StartsWith($label)) -or (!$prefix -and $c.Name -eq $label)) { return $e }
  }
}
$settings=Find-Button '设置'
if (!$settings) { throw 'Missing settings' }
$settings.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
Start-Sleep -Milliseconds 500
$about=Find-Button '关于 版本与更新'
if (!$about) { throw 'Missing about' }
$about.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
Start-Sleep -Milliseconds 700
$elements=$win.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition)
foreach ($e in $elements) {
  $n=$e.Current.Name
  if ($n -match '1\.0\.17|检查更新|最新版本') { "UIA <$n> $($e.Current.ControlType.ProgrammaticName)" }
}
$check=Find-Button '检查更新'
if (!$check) { throw 'Missing update button' }
$check.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
$current=$false
for ($i=0;$i -lt 60;$i++) {
  foreach ($e in $win.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition)) {
    if ($e.Current.Name -like '*已是最新版本*') { "UPDATE <$($e.Current.Name)>"; $current=$true; break }
  }
  if ($current) { break }
  Start-Sleep -Milliseconds 250
}
if (!$current) { throw 'Missing updater current message' }
'PASS updater current state'
