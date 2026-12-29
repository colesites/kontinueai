# Saves the screen that has the window in front as a PNG (KONTINUE_SNAPSHOT) and
# prints that window's accessibility tree as JSON. Used by snapshot.rs.
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
$out = @{ app = ''; windows = @() }
Add-Type -Namespace Kontinue -Name Native -MemberDefinition @'
[DllImport("user32.dll")] public static extern System.IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(System.IntPtr window, out uint process);
'@
# Before anything measures the screen, or a scaled display is cut off.
[void][Kontinue.Native]::SetProcessDPIAware()
$front = [Kontinue.Native]::GetForegroundWindow()

try {
  Add-Type -AssemblyName System.Windows.Forms, System.Drawing
  $area = [System.Windows.Forms.Screen]::FromHandle($front).Bounds
  $image = New-Object System.Drawing.Bitmap $area.Width, $area.Height
  $canvas = [System.Drawing.Graphics]::FromImage($image)
  $canvas.CopyFromScreen($area.Location, [System.Drawing.Point]::Empty, $area.Size)
  $image.Save($env:KONTINUE_SNAPSHOT, [System.Drawing.Imaging.ImageFormat]::Png)
  $canvas.Dispose(); $image.Dispose()
} catch { $out.imageError = $_.Exception.Message }

try {
  $process = [uint32]0
  [void][Kontinue.Native]::GetWindowThreadProcessId($front, [ref]$process)
  $running = Get-Process -Id $process
  $out.app = if ($running.Description) { $running.Description } else { $running.ProcessName }
} catch {}

try {
  Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
  $walker = [System.Windows.Automation.TreeWalker]::ControlViewWalker
  $clock = [System.Diagnostics.Stopwatch]::StartNew()
  $script:count = 0
  function Read-Element($element, $depth) {
    if ($script:count -ge 400 -or $depth -gt 14 -or $clock.ElapsedMilliseconds -gt 6000) { return $null }
    $script:count++
    $info = $element.Current
    $node = @{ role = $info.ControlType.ProgrammaticName -replace '^ControlType\.', ''; name = $info.Name }
    # What is typed in a password box stays there.
    if (-not $info.IsPassword) {
      $pattern = $null
      if ($element.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern, [ref]$pattern)) {
        $value = [string]$pattern.Current.Value
        $node.value = $value.Substring(0, [Math]::Min(200, $value.Length))
      }
    }
    $children = New-Object System.Collections.ArrayList
    $child = $walker.GetFirstChild($element)
    while ($child -ne $null) {
      try { $read = Read-Element $child ($depth + 1); if ($read) { [void]$children.Add($read) } } catch {}
      if ($script:count -ge 400 -or $clock.ElapsedMilliseconds -gt 6000) { break }
      try { $child = $walker.GetNextSibling($child) } catch { break }
    }
    if ($children.Count) { $node.children = $children.ToArray() }
    return $node
  }
  $out.windows = @(Read-Element ([System.Windows.Automation.AutomationElement]::FromHandle($front)) 0)
} catch { $out.error = $_.Exception.Message }

ConvertTo-Json -InputObject $out -Depth 60 -Compress
