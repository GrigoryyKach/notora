# Starts Notora with a throwaway data folder, waits for its window and saves a picture of that window only.
# The window is made topmost for the moment of the capture, so nothing else can overlap the picture.
# Usage: powershell -File scripts\shot.ps1 -Out shot.png -Args '--demo','--theme','dark'
param(
  [string]$Exe = "$PSScriptRoot\..\src-tauri\target\debug\Notora.exe",
  [Parameter(Mandatory = $true)][string]$Out,
  [string[]]$AppArgs = @('--demo'),
  [int]$Wait = 5,
  [int]$Width = 1320,
  [int]$Height = 840,
  [string]$DataDir = ''
)

Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class NWin {
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, int attr, out RECT r, int size);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int hh, bool repaint);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, System.Text.StringBuilder sb, int n);
  delegate bool EnumProc(IntPtr h, IntPtr l);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  /// The biggest visible top-level window of a process that is not its console (debug builds have one).
  public static IntPtr MainOf(uint pid) {
    IntPtr best = IntPtr.Zero; long area = 0;
    EnumWindows((h, l) => {
      uint p; GetWindowThreadProcessId(h, out p);
      if (p != pid || !IsWindowVisible(h)) return true;
      var sb = new System.Text.StringBuilder(256); GetClassName(h, sb, 256);
      if (sb.ToString() == "ConsoleWindowClass" || sb.ToString().StartsWith("PseudoConsole")) return true;
      RECT r; GetWindowRect(h, out r);
      long a = (long)(r.R - r.L) * (r.B - r.T);
      if (a > area && r.R - r.L > 300 && r.B - r.T > 200) { area = a; best = h; }
      return true;
    }, IntPtr.Zero);
    return best;
  }
}
'@

[void][NWin]::SetProcessDPIAware()
$area = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea
if ($Width -gt $area.Width - 40) { $Width = $area.Width - 40 }
if ($Height -gt $area.Height - 40) { $Height = $area.Height - 40 }
if (-not $DataDir) { $DataDir = Join-Path ([IO.Path]::GetTempPath()) ("notora-shot-" + [Guid]::NewGuid().ToString('N').Substring(0, 8)) }
New-Item -ItemType Directory -Force $DataDir | Out-Null
$env:NOTORA_DATA_DIR = $DataDir
$p = Start-Process -FilePath $Exe -ArgumentList ($AppArgs | ForEach-Object { if ($_ -match '\s') { '"' + $_ + '"' } else { $_ } }) -PassThru
try {
  $deadline = (Get-Date).AddSeconds(30)
  $h = [IntPtr]::Zero
  while ((Get-Date) -lt $deadline -and $h -eq [IntPtr]::Zero) { Start-Sleep -Milliseconds 250; $h = [NWin]::MainOf([uint32]$p.Id) }
  if ($h -eq [IntPtr]::Zero) { throw 'The window did not appear.' }
  # The window is looked up by the id of the process started above, so no other window is touched.
  [void][NWin]::MoveWindow($h, 40, 40, $Width, $Height, $true)
  [void][NWin]::SetWindowPos($h, [IntPtr](-1), 0, 0, 0, 0, 0x0013)
  # Our own window, found by process id above: bring it forward so popups that close on blur stay open.
  [void][NWin]::SetForegroundWindow($h)
  Start-Sleep -Seconds $Wait
  $r = New-Object NWin+RECT
  # The visible frame, without the invisible resize border that Windows adds around a window.
  [void][NWin]::DwmGetWindowAttribute($h, 9, [ref]$r, 16)
  $w = $r.R - $r.L; $hh = $r.B - $r.T
  $bmp = New-Object System.Drawing.Bitmap $w, $hh
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($r.L, $r.T, 0, 0, $bmp.Size)
  $g.Dispose()
  $bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
  $bmp.Dispose()
  Write-Output "saved $Out ($w x $hh), data dir $DataDir"
}
finally {
  if (-not $p.HasExited) { $p.CloseMainWindow() | Out-Null; Start-Sleep -Milliseconds 800; if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force } }
}
