# Read the window's UI Automation tree and print every named control.
#
# Read-only: this script reads the UI Automation tree and never ends any process. AccessKit
# publishes gpui's accessibility tree to Windows through UIA, so this reads exactly what Narrator
# reads: no screen reader, no focus, no clicks. The probe starts its own instance and leaves it
# running; any banape already open is left alone. A control that is only named after a restart
# needs a manual restart before the probe runs.
#
#   pwsh -File scripts/a11y_probe.ps1                       # first screen
#   $env:BANAPE_DEV_SCREEN='buildrun'; pwsh -File scripts/a11y_probe.ps1
#
# Exit codes: 0 = the window answered and at least one control carried a name, 1 = no window or no
# named control (which means the annotations stopped reaching UIA).
param(
    [string]$Exe = 'A:\tmp\banape-gpui-target\debug\banape.exe',
    [string]$WorkDir = 'A:\tmp\locale-run',
    [int]$WaitSeconds = 4
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes

$p = Start-Process $Exe -WorkingDirectory $WorkDir -PassThru
Start-Sleep -Seconds $WaitSeconds
$p.Refresh()
$hwnd = $p.MainWindowHandle
if ($hwnd -eq [IntPtr]::Zero) {
    Write-Output 'no window'
    exit 1
}

$root = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
"window: " + $root.Current.Name
$all = $root.FindAll(
    [System.Windows.Automation.TreeScope]::Descendants,
    [System.Windows.Automation.Condition]::TrueCondition
)
"nodes: " + $all.Count

$named = @()
foreach ($n in $all) {
    $c = $n.Current
    if ($c.Name -and $c.ControlType.ProgrammaticName -match 'Button|MenuItem|Tab|ListItem|TabItem') {
        $named += ($c.ControlType.ProgrammaticName.Replace('ControlType.', '') + ' <' + $c.Name + '>')
    }
}
$named
if ($named.Count -eq 0) { exit 1 }
exit 0
