param([string]$Step)
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$focused = [System.Windows.Automation.AutomationElement]::FocusedElement
if ($Step -eq "focused") { return }
$info = $focused.Current
switch ($Step) {
  "processid" { $null = $info.ProcessId }
  "nativewindow" { $null = $info.NativeWindowHandle }
  "framework" { $null = $info.FrameworkId }
  "haskeyboardfocus" { $null = $info.HasKeyboardFocus }
  "bounds" { $null = $info.BoundingRectangle }
  "controltype" { $null = $info.ControlType }
  "ispassword" { $null = $info.IsPassword }
  "name" { $null = $info.Name }
  "textpattern" { $p = $null; $null = $focused.TryGetCurrentPattern([System.Windows.Automation.TextPattern]::Pattern, [ref]$p) }
  "valuepattern" { $p = $null; $null = $focused.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern, [ref]$p) }
  "parent" { $null = [System.Windows.Automation.TreeWalker]::RawViewWalker.GetParent($focused) }
}
