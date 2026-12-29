# The mouse, the keyboard and the window of dev/window-check.mjs on Windows:
#   window-check.ps1 <process id> <step>...
# Points are in the window's client area. A step that asks prints its answer.
param([int]$ProcessId, [Parameter(ValueFromRemainingArguments)][string[]]$Steps)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public struct Point { public int X, Y; }
public struct Rect { public int Left, Top, Right, Bottom; }
public static class User {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr window, ref Point point);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr window, out Rect rect);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out Rect rect);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int width, int height, uint flags);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr window, uint message, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint x, uint y, int data, UIntPtr extra);
  [DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern short VkKeyScan(char character);
  [DllImport("user32.dll")] public static extern uint MapVirtualKey(uint code, uint type);
}
'@
[void][User]::SetProcessDPIAware()
$window = (Get-Process -Id $ProcessId).MainWindowHandle
if ($window -eq 0) { throw 'no window' }

function Send-Key([byte]$key, [switch]$Up) {
  $flags = if ($Up) { 2 } else { 0 }
  if ($key -eq 0x23) { $flags = $flags -bor 1 } # End is an extended key
  [User]::keybd_event($key, [byte][User]::MapVirtualKey($key, 0), $flags, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 15
}
function Press([byte]$key, [byte[]]$with) {
  foreach ($held in $with) { Send-Key $held }
  Send-Key $key
  Send-Key $key -Up
  foreach ($held in $with) { Send-Key $held -Up }
}
function Get-Screen([int]$x, [int]$y) {
  $point = New-Object Point
  $point.X = $x
  $point.Y = $y
  [void][User]::ClientToScreen($window, [ref]$point)
  $point
}

foreach ($step in $Steps) {
  $verb, $rest = $step -split ' ', 2
  $n = @($rest -split ' ')
  switch ($verb) {
    'move' { $p = Get-Screen $n[0] $n[1]; [void][User]::SetCursorPos($p.X, $p.Y) }
    'click' {
      [User]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero)
      Start-Sleep -Milliseconds 30
      [User]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
    }
    'wheel' { [User]::mouse_event(0x800, 0, 0, -120, [UIntPtr]::Zero) }
    'type' {
      foreach ($character in $rest.ToCharArray()) {
        $code = [User]::VkKeyScan($character)
        $with = @(if ($code -band 0x100) { 0x10 }; if ($code -band 0x200) { 0x11 }; if ($code -band 0x400) { 0x12 })
        Press ($code -band 0xff) $with
      }
    }
    'ctrl' { Press ([User]::VkKeyScan($rest[0]) -band 0xff) @(0x11) }
    'end' { Press 0x23 @() }
    'enter' { Press 0x0d @() }
    'resize' {
      $outer = New-Object Rect
      $inner = New-Object Rect
      [void][User]::GetWindowRect($window, [ref]$outer)
      [void][User]::GetClientRect($window, [ref]$inner)
      $width = [int]$n[0] + ($outer.Right - $outer.Left) - $inner.Right
      $height = [int]$n[1] + ($outer.Bottom - $outer.Top) - $inner.Bottom
      [void][User]::SetWindowPos($window, [IntPtr]::Zero, 20, 20, $width, $height, 4)
    }
    'color' {
      $p = Get-Screen $n[0] $n[1]
      $bitmap = New-Object System.Drawing.Bitmap 1, 1
      [System.Drawing.Graphics]::FromImage($bitmap).CopyFromScreen($p.X, $p.Y, 0, 0, $bitmap.Size)
      $c = $bitmap.GetPixel(0, 0)
      "$($c.R),$($c.G),$($c.B)"
    }
    'close' { [void][User]::PostMessage($window, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) }
    default { throw "unknown step $step" }
  }
  Start-Sleep -Milliseconds 60
}
