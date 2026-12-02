param([string]$Exe, [string]$Out)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type -Name U -Namespace T -MemberDefinition @'
public delegate bool EnumProc(System.IntPtr h, System.IntPtr l);
[DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc f, System.IntPtr l);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(System.IntPtr h, out uint pid);
[DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern int GetClassName(System.IntPtr h, System.Text.StringBuilder s, int n);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(System.IntPtr h);
[DllImport("user32.dll")] public static extern bool PostMessage(System.IntPtr h, uint m, System.IntPtr w, System.IntPtr l);
[DllImport("user32.dll")] public static extern bool PrintWindow(System.IntPtr h, System.IntPtr dc, uint f);
[DllImport("user32.dll")] public static extern bool GetWindowRect(System.IntPtr h, out RECT r);
[DllImport("user32.dll")] public static extern bool GetClientRect(System.IntPtr h, out RECT r);
[DllImport("user32.dll")] public static extern bool ClientToScreen(System.IntPtr h, ref POINT p);
[DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, System.UIntPtr extra);
[DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern uint RegisterWindowMessage(string s);
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(System.IntPtr h);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern bool GetCursorPos(out POINT p);
[DllImport("user32.dll")] public static extern void mouse_event(uint f, int dx, int dy, uint d, System.UIntPtr e);
[DllImport("shell32.dll")] public static extern int Shell_NotifyIconGetRect(ref NII id, out RECT r);
public struct RECT { public int L,T,R,B; }
public struct POINT { public int X,Y; }
public struct NII { public uint cbSize; public System.IntPtr hWnd; public uint uID; public System.Guid guid; }
'@

$results = New-Object System.Collections.Generic.List[string]
function Check($name, $ok, $detail='') { $script:results.Add(("[{0}] {1}{2}" -f ($(if($ok){'PASS'}else{'FAIL'}), $name, $(if($detail){" - $detail"}else{''})))) }

function Get-Wins($procId) {
  $list = New-Object System.Collections.Generic.List[object]
  [T.U]::EnumWindows({ param($h,$l) $p=0; [void][T.U]::GetWindowThreadProcessId($h,[ref]$p)
    if ($p -eq $procId) { $sb=New-Object Text.StringBuilder 256; [void][T.U]::GetClassName($h,$sb,256); $list.Add([pscustomobject]@{H=$h;Class=$sb.ToString()}) }; $true }, [IntPtr]::Zero) | Out-Null
  $list
}
function Main-Win($procId) { (Get-Wins $procId | ? Class -eq 'Window Class' | select -First 1).H }
function Tray-Win($procId) { (Get-Wins $procId | ? Class -eq 'PurgoTrayWindow' | select -First 1).H }
function Icon-Present($tray) { $id=New-Object T.U+NII; $id.cbSize=[Runtime.InteropServices.Marshal]::SizeOf($id); $id.hWnd=$tray; $id.uID=1; $r=New-Object T.U+RECT; [T.U]::Shell_NotifyIconGetRect([ref]$id,[ref]$r) -eq 0 }
function Shot($h, $name) {
  $r=New-Object T.U+RECT; [void][T.U]::GetWindowRect($h,[ref]$r)
  $bmp=New-Object Drawing.Bitmap ($r.R-$r.L),($r.B-$r.T); $g=[Drawing.Graphics]::FromImage($bmp); $dc=$g.GetHdc()
  [void][T.U]::PrintWindow($h,$dc,2); $g.ReleaseHdc($dc); $bmp.Save((Join-Path $Out "$name.png")); $g.Dispose(); $bmp.Dispose()
}
function Click($h, $x, $y) {   # client coordinates, real mouse input
  $pt=New-Object T.U+POINT; $pt.X=$x; $pt.Y=$y; [void][T.U]::ClientToScreen($h,[ref]$pt)
  [void][T.U]::SetCursorPos($pt.X,$pt.Y); Start-Sleep -Milliseconds 150
  [T.U]::mouse_event(0x2,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 60
  [T.U]::mouse_event(0x4,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 500
}
function Log-Count($pattern) { $f="$env:APPDATA\Purgo\Purgo.log"; if (Test-Path $f) { @(Select-String -Path $f -Pattern $pattern).Count } else { 0 } }
function Wait-Until($sb, $sec=8) { $t=[Diagnostics.Stopwatch]::StartNew(); while ($t.Elapsed.TotalSeconds -lt $sec) { if (& $sb) { return $true }; Start-Sleep -Milliseconds 200 }; $false }

New-Item -ItemType Directory -Force $Out | Out-Null
$env:__COMPAT_LAYER = 'RunAsInvoker'
Remove-Item -Recurse -Force "$env:APPDATA\Purgo" -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force "$env:APPDATA\Purgo" | Out-Null
'{ "language": "Turkish", "auto_low_memory_pct": 0 }' | Set-Content -Encoding utf8 "$env:APPDATA\Purgo\settings.json"

# ---- 1. start ----
$saved=New-Object T.U+POINT; [void][T.U]::GetCursorPos([ref]$saved)
$p = Start-Process $Exe -PassThru
$ok = Wait-Until { (Main-Win $p.Id) -and (Tray-Win $p.Id) -and [T.U]::IsWindowVisible((Main-Win $p.Id)) }
Check 'app starts: main window + tray window' $ok
Start-Sleep 1
$main = Main-Win $p.Id; $tray = Tray-Win $p.Id
Check 'tray icon registered in notification area' (Icon-Present $tray)
Shot $main '01-memory'

# ---- 2. tabs ----
$cr = New-Object T.U+RECT; [void][T.U]::GetClientRect($main,[ref]$cr)
Click $main 102 16;  Start-Sleep 1; Shot $main '02-settings'
Click $main 196 16; Start-Sleep 1; Shot $main '03-exclusions'
Click $main 288 16; Start-Sleep 1; Shot $main '04-history'
Click $main 35 16;  Start-Sleep 1

# ---- 3. manual optimize button ----
$before = Log-Count 'reason: Manual'
Click $main ([int]($cr.R/2)) 470
Check 'Optimize button runs optimization' (Wait-Until { (Log-Count 'reason: Manual') -gt $before } 10)
Start-Sleep 2; Shot $main '05-after-optimize'

# ---- 4. close -> tray ----
[void][T.U]::PostMessage($main, 0x10, [IntPtr]0, [IntPtr]0)
$hidden = Wait-Until { -not [T.U]::IsWindowVisible($main) } 4
$p.Refresh()
Check 'close button hides to tray (process keeps running)' ($hidden -and -not $p.HasExited)

# ---- 5. tray menu "Show" ----
[void][T.U]::PostMessage($tray, 0x111, [IntPtr]101, [IntPtr]0)
Check 'tray menu Show restores window' (Wait-Until { [T.U]::IsWindowVisible($main) } 4)

# ---- 6. tray left click toggles ----
[void][T.U]::PostMessage($tray, 0x8001, [IntPtr]1, [IntPtr]0x202)
Check 'tray left click hides window' (Wait-Until { -not [T.U]::IsWindowVisible($main) } 4)
[void][T.U]::PostMessage($tray, 0x8001, [IntPtr]1, [IntPtr]0x202)
Check 'tray left click shows window again' (Wait-Until { [T.U]::IsWindowVisible($main) } 4)

# ---- 7. middle click optimize ----
$before = Log-Count 'reason: Tray'
[void][T.U]::PostMessage($tray, 0x8001, [IntPtr]1, [IntPtr]0x208)
Check 'tray middle click optimizes' (Wait-Until { (Log-Count 'reason: Tray') -gt $before } 10)

# ---- 8. tray menu "Optimize" ----
Start-Sleep 1; $before = Log-Count 'reason: Tray'
[void][T.U]::PostMessage($tray, 0x111, [IntPtr]100, [IntPtr]0)
Check 'tray menu Optimize' (Wait-Until { (Log-Count 'reason: Tray') -gt $before } 10)

# ---- 9. global hotkey Ctrl+Alt+M ----
Start-Sleep 1; $before = Log-Count 'reason: Hotkey'
foreach ($vk in 0x11,0x12) { [T.U]::keybd_event($vk,0,0,[UIntPtr]::Zero) }
[T.U]::keybd_event(0x4D,0,0,[UIntPtr]::Zero); [T.U]::keybd_event(0x4D,0,2,[UIntPtr]::Zero)
foreach ($vk in 0x12,0x11) { [T.U]::keybd_event($vk,0,2,[UIntPtr]::Zero) }
Check 'global hotkey Ctrl+Alt+M optimizes' (Wait-Until { (Log-Count 'reason: Hotkey') -gt $before } 10)

# ---- 10. hotkey mashing is collapsed (no overlapping runs) ----
Start-Sleep 2; $before = Log-Count 'reason: Hotkey'
1..6 | % { foreach ($vk in 0x11,0x12) { [T.U]::keybd_event($vk,0,0,[UIntPtr]::Zero) }; [T.U]::keybd_event(0x4D,0,0,[UIntPtr]::Zero); [T.U]::keybd_event(0x4D,0,2,[UIntPtr]::Zero); foreach ($vk in 0x12,0x11) { [T.U]::keybd_event($vk,0,2,[UIntPtr]::Zero) } }
Start-Sleep 6
$runs = (Log-Count 'reason: Hotkey') - $before
$started = Log-Count 'optimization started'; $finished = Log-Count 'optimization finished'
Check '6 rapid hotkey presses do not overlap / pile up' (($runs -ge 1) -and ($runs -le 3) -and ($started -eq $finished)) "$runs run(s); started=$started finished=$finished"

# ---- 11. Explorer restart (TaskbarCreated) re-adds icon ----
$tc = [T.U]::RegisterWindowMessage('TaskbarCreated')
[void][T.U]::PostMessage($tray, $tc, [IntPtr]0, [IntPtr]0); Start-Sleep 1
$p.Refresh()
Check 'TaskbarCreated handled (icon still present, no crash)' ((Icon-Present $tray) -and -not $p.HasExited)

# ---- 12. second instance brings window to front ----
[void][T.U]::PostMessage($main, 0x10, [IntPtr]0, [IntPtr]0); Start-Sleep 1
$p2 = Start-Process $Exe -PassThru; $p2.WaitForExit(5000) | Out-Null
Check 'second instance exits and shows the first window' ($p2.HasExited -and (Wait-Until { [T.U]::IsWindowVisible($main) } 4))

# ---- 13. compact mode ----
$wr = New-Object T.U+RECT; [void][T.U]::GetClientRect($main,[ref]$wr)
Click $main ($wr.R - 40) 16; Start-Sleep 1.5
$cr2 = New-Object T.U+RECT; [void][T.U]::GetClientRect($main,[ref]$cr2)
Shot $main '06-compact'
Check 'compact mode shrinks window' ($cr2.B -lt $wr.B - 150) "height $($wr.B) -> $($cr2.B)"
$s = Get-Content "$env:APPDATA\Purgo\settings.json" -Raw | ConvertFrom-Json
Check 'compact mode persisted to settings.json' ($s.compact -eq $true)
Click $main ($cr2.R - 45) ($cr2.B - 48); Start-Sleep 1.5
$cr3 = New-Object T.U+RECT; [void][T.U]::GetClientRect($main,[ref]$cr3)
Check 'expand returns to normal size' ($cr3.B -gt $cr2.B + 150) "height $($cr2.B) -> $($cr3.B)"

[void][T.U]::SetCursorPos($saved.X,$saved.Y)
# ---- 14. exit via tray removes the icon ----
[void][T.U]::PostMessage($tray, 0x8005, [IntPtr]0, [IntPtr]0)
$exited = $p.WaitForExit(5000)
Check 'Exit terminates process' $exited
Check 'notification icon removed on exit (no ghost icon)' (-not (Icon-Present $tray))

# ---- 15. --minimized start + Russian UI ----
'{ "language": "Russian" }' | Set-Content -Encoding utf8 "$env:APPDATA\Purgo\settings.json"
$p = Start-Process $Exe -ArgumentList '--minimized' -PassThru
Wait-Until { (Tray-Win $p.Id) } | Out-Null; Start-Sleep 3
$main = Main-Win $p.Id; $tray = Tray-Win $p.Id
Check '--minimized starts hidden in tray' ((-not [T.U]::IsWindowVisible($main)) -and (Icon-Present $tray))
[void][T.U]::PostMessage($tray, 0x8002, [IntPtr]0, [IntPtr]0); Start-Sleep 1.5
Shot $main '07-russian'
[void][T.U]::PostMessage($tray, 0x8005, [IntPtr]0, [IntPtr]0); $p.WaitForExit(5000) | Out-Null

# ---- 16. corrupt settings do not crash ----
'{ broken json' | Set-Content "$env:APPDATA\Purgo\settings.json"
$p = Start-Process $Exe -PassThru; Start-Sleep 3; $p.Refresh()
Check 'corrupt settings.json: app still starts, backup kept' ((-not $p.HasExited) -and (Test-Path "$env:APPDATA\Purgo\settings.json.bak"))
Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue

$results | Set-Content -Encoding utf8 (Join-Path $Out 'gui-report.txt')
$results
"RESULT: $(@($results | ? { $_ -like '`[PASS*' }).Count) passed, $(@($results | ? { $_ -like '`[FAIL*' }).Count) failed"
