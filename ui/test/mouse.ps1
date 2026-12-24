Add-Type @'
using System; using System.Runtime.InteropServices; using System.Diagnostics; using System.Threading;
public static class M {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
  [DllImport("user32.dll")] public static extern bool SetDoubleClickTime(uint ms);
  [DllImport("user32.dll")] public static extern uint GetDoubleClickTime();
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow(); [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
  public static string Front() { var b = new System.Text.StringBuilder(200); GetWindowText(GetForegroundWindow(), b, 200); return b.ToString(); }
  static void Till(Stopwatch s, double ms) { while (s.Elapsed.TotalMilliseconds < ms) { if (ms - s.Elapsed.TotalMilliseconds > 20) Thread.Sleep(5); } }
  public static void Move(int x, int y) { SetCursorPos(x, y); mouse_event(1, 1, 0, 0, UIntPtr.Zero); Thread.Sleep(30); mouse_event(1, unchecked((uint)-1), 0, 0, UIntPtr.Zero); }
  public static void Press(int gap) { var s = Stopwatch.StartNew(); mouse_event(2,0,0,0,UIntPtr.Zero); Till(s, 40); mouse_event(4,0,0,0,UIntPtr.Zero); if (gap <= 0) return; Till(s, gap); mouse_event(2,0,0,0,UIntPtr.Zero); Till(s, gap + 40); mouse_event(4,0,0,0,UIntPtr.Zero); }
}
'@
[M]::SetProcessDPIAware() | Out-Null
[Console]::Out.WriteLine('ready')
while ($null -ne ($l = [Console]::In.ReadLine())) { $a = $l.Split(' ')
  if ($a[0] -eq 'move') { [M]::Move([int]$a[1], [int]$a[2]) } elseif ($a[0] -eq 'press') { [M]::Press([int]$a[1]) } elseif ($a[0] -eq 'time') { [M]::SetDoubleClickTime([uint32]$a[1]) | Out-Null }
  if ($a[0] -eq 'shot') { Add-Type -AssemblyName System.Windows.Forms, System.Drawing; $b = [System.Windows.Forms.SystemInformation]::VirtualScreen; $i = New-Object System.Drawing.Bitmap $b.Width, $b.Height; $g = [System.Drawing.Graphics]::FromImage($i); try { $g.CopyFromScreen(0, 0, 0, 0, $i.Size); $i.Save($a[1]) } catch { [Console]::Error.WriteLine($_) }; [Console]::Error.WriteLine('front: ' + [M]::Front() + ' session ' + (Get-Process -Id $PID).SessionId + ' screen ' + $b) }
  [Console]::Out.WriteLine('done ' + [M]::GetDoubleClickTime()) }
