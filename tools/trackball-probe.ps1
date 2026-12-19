# Windows / PowerShell 7: pwsh -STA -File tools/trackball-probe.ps1
param([switch]$Check)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
$refs = @((Get-ChildItem "$PSHOME/ref/*.dll").FullName) + @('System.Windows.Forms','System.Windows.Forms.Primitives','System.Drawing.Common')
Add-Type -ReferencedAssemblies $refs -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Windows.Forms;

public class TrackballProbe : Form {
    [StructLayout(LayoutKind.Sequential)] struct Registration {
        public ushort page, usage; public uint flags; public IntPtr target;
    }
    [StructLayout(LayoutKind.Sequential)] struct MousePacket {
        public uint type, size; public IntPtr device, param;
        public ushort flags, padding; public uint buttons, raw; public int x, y; public uint extra;
    }
    [DllImport("user32.dll", SetLastError=true)] static extern bool RegisterRawInputDevices(ref Registration device, uint n, uint size);
    [DllImport("user32.dll")] static extern uint GetRawInputData(IntPtr h, uint cmd, out MousePacket data, ref uint size, uint header);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern uint GetRawInputDeviceInfo(IntPtr device, uint cmd, StringBuilder name, ref uint length);
    readonly Dictionary<IntPtr,string> devices = new Dictionary<IntPtr,string>();
    static string Identify(IntPtr h) {
        uint length = 1024;
        var name = new StringBuilder((int)length);
        if (GetRawInputDeviceInfo(h, 0x20000007, name, ref length) == uint.MaxValue) return "unknown";
        string path = name.ToString().ToUpperInvariant();
        if (path.Contains("VID_046D") || path.Contains("VID&02046D")) return "Logitech";
        if (path.Contains("VID&021D50_PID&615E")) return "M2R-BLE";
        if (path.Contains("VID_1D50&PID_615E")) return "M2R-USB";
        return "unknown";
    }
    // Compare Windows message creation with dispatch. Both tick values are coarse,
    // not timestamps from the sensor or Bluetooth radio. Handle 32-bit wraparound.
    [DllImport("user32.dll")] static extern int GetMessageTime();
    [DllImport("kernel32.dll")] static extern int GetTickCount();
    readonly List<(long us,int x,int y,int posted,int age)> samples = new List<(long,int,int,int,int)>();
    readonly Stopwatch clock = new Stopwatch();
    readonly Timer timer = new Timer { Interval=20 };
    readonly Label status = new Label { Left=18, Top=80, Width=630, Height=75 };
    readonly FlowLayoutPanel actions = new FlowLayoutPanel { Left=14, Top=155, Width=640, Height=55 };
    readonly string folder;
    string source, lastSeen;
    int round;
    long cue;
    protected override void WndProc(ref Message msg) {
        if (msg.Msg == 0x00FE) devices.Clear(); // WM_INPUT_DEVICE_CHANGE
        if (msg.Msg == 0x00FF) {
            long us = clock.Elapsed.Ticks / 10;
            uint size = (uint)Marshal.SizeOf<MousePacket>();
            MousePacket p;
            if (GetRawInputData(msg.LParam, 0x10000003, out p, ref size, (uint)(8+2*IntPtr.Size)) == size &&
                p.type == 0 && (p.flags & 1)==0 && (p.x!=0 || p.y!=0)) {
                if (!devices.TryGetValue(p.device, out lastSeen)) devices[p.device] = lastSeen = Identify(p.device);
                if (clock.IsRunning && us >= 3000000 && lastSeen == source) {
                    int posted = GetMessageTime();
                    samples.Add((us-3000000,p.x,p.y,posted,unchecked(GetTickCount()-posted)));
                }
            }
        }
        base.WndProc(ref msg);
    }
    public TrackballProbe(string output) {
        folder = output;
        Text = "M2R | トラックボール計測"; Width=680; Height=315;
        StartPosition=FormStartPosition.CenterScreen;
        Controls.Add(new Label { Left=18, Top=12, Width=630, Height=65, Text="対象を選択 → 3秒後から10秒間、小さな円を一定の速さで描いてください。\n「停止」で指でピタッと止めてください。自動で2回繰り返します。\n感度は変えず、各回とも同じくらいの速さで（目安：毎秒1周）。" });
        Controls.Add(status); Controls.Add(actions);
        status.Text="接続を確認して選択してください。Logitech は MX ERGO 用です。";
        foreach (string id in new[]{"Logitech","M2R-BLE","M2R-USB"}) {
            var button = new Button { Text=id, Width=190, Height=42 };
            button.Click += (s,e) => { source=id; round=1; actions.Enabled=false; BeginRound(); };
            actions.Controls.Add(button);
        }
        timer.Tick += (s,e) => UpdateRound();
        var reg = new Registration { page=1, usage=2, flags=0x2100, target=Handle };
        if (!RegisterRawInputDevices(ref reg,1,(uint)Marshal.SizeOf<Registration>())) throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
    }
    void BeginRound() {
        samples.Clear(); lastSeen=null; cue=0; clock.Restart(); timer.Start();
    }
    void UpdateRound() {
        long ms=clock.ElapsedMilliseconds;
        string prefix=$"{source}   {round}/2     ";
        if (ms<3000) status.Text=prefix+"準備   "+(3-ms/1000);
        else if (ms<13000) status.Text=prefix+"円を描いてください   残り "+(13-ms/1000)+" 秒\n受信："+samples.Count+" 件   直近の機器："+lastSeen;
        else if (cue==0) { status.Text=prefix+"停止 ！  ボールを押さえたままにしてください"; status.Refresh(); cue=clock.Elapsed.Ticks/10-3000000; }
        else if (ms >= 4500+cue/1000) {
            timer.Stop(); clock.Stop();
            int count=samples.Count(p=>p.us<10000000);
            if (count<100) {
                status.Text="対象の入力が不足しています。接続先を確認して再試行してください。\n直近の機器："+(lastSeen??"なし"); actions.Enabled=true; return;
            }
            Directory.CreateDirectory(folder);
            string file=Path.Combine(folder,$"{source}-{DateTime.Now:yyyyMMdd-HHmmss}-{round}.csv");
            using (var w=new StreamWriter(file)) {
                w.WriteLine("arrival_us,dx,dy,stop_cue_us,message_tick_ms,dispatch_age_ms");
                foreach (var p in samples) w.WriteLine($"{p.us},{p.x},{p.y},{cue},{p.posted},{p.age}");
            }
            if (round==1) { round++; BeginRound(); }
            else { status.Text=source+"  2回完了。次の機器を選択するか、閉じてください。\n"+folder; actions.Enabled=true; }
        }
    }
}
'@
$form = [TrackballProbe]::new((Join-Path $env:LOCALAPPDATA 'M2R-Trackball-Probe'))
try {
    if ($Check) { 'Raw Input registration OK' } else { [Windows.Forms.Application]::Run($form) }
} finally { $form.Dispose() }
