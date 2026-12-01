using System;
using System.Diagnostics;
using System.Drawing;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows.Forms;

[assembly: AssemblyTitle("Cyber Snail")]
[assembly: AssemblyDescription("Cyber Snail desktop pet")]
[assembly: AssemblyProduct("Cyber Snail")]
[assembly: AssemblyVersion("1.2.0.0")]
[assembly: AssemblyFileVersion("1.2.0.0")]

internal static class Program
{
    [STAThread]
    private static void Main()
    {
        bool first;
        using (var instance = new Mutex(false, @"Local\CyberSnail.App.1", out first))
        {
            if (!first) { CommandWindow.ShowExisting(); return; }
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            try
            {
                using (var context = new SnailContext())
                {
                    context.ShowPet();
                    Application.Run(context);
                }
            }
            catch (Exception error)
            {
                MessageBox.Show(error.Message, "赛博小蜗无法启动", MessageBoxButtons.OK, MessageBoxIcon.Error);
            }
        }
    }
}

internal sealed class SnailContext : ApplicationContext
{
    private readonly NotifyIcon tray;
    private readonly Icon icon;
    private readonly ContextMenuStrip menu;
    private readonly ToolStripMenuItem toggle;
    private readonly ToolStripMenuItem picker;
    private readonly ToolStripMenuItem details;
    private readonly CommandWindow commands;
    private PetWindow window;
    private bool exiting;
    private bool pickingFiles;
    private string lastError;

    internal SnailContext()
    {
        using (var stream = Assembly.GetExecutingAssembly().GetManifestResourceStream("Pet.ico"))
        using (var embedded = new Icon(stream, SystemInformation.SmallIconSize))
            icon = (Icon)embedded.Clone();
        menu = new ContextMenuStrip();
        toggle = (ToolStripMenuItem)menu.Items.Add("呼出小蜗", null, (s, e) => Toggle());
        picker = (ToolStripMenuItem)menu.Items.Add("选择文件送入回收站…", null, (s, e) => PickFiles());
        menu.Items.Add("打开回收站", null, (s, e) => OpenBin());
        details = (ToolStripMenuItem)menu.Items.Add("上次回收详情", null, (s, e) => ShowDetails());
        details.Visible = false;
        menu.Items.Add(new ToolStripSeparator());
        menu.Items.Add("退出小蜗", null, (s, e) => Quit());
        menu.Opening += (s, e) =>
        {
            toggle.Text = window != null && window.Visible ? "收起小蜗" : "呼出小蜗";
            toggle.Enabled = picker.Enabled = Ready;
        };
        commands = new CommandWindow(Toggle, ShowPet);
        if (commands.Shortcut != null) toggle.ShortcutKeyDisplayString = commands.Shortcut;
        tray = new NotifyIcon { Icon = icon, ContextMenuStrip = menu, Visible = true,
            Text = commands.Shortcut == null ? "赛博小蜗" : "赛博小蜗  " + commands.Shortcut };
        tray.MouseDoubleClick += (s, e) => { if (e.Button == MouseButtons.Left) Toggle(); };
        tray.BalloonTipClicked += (s, e) => { if (lastError != null) ShowDetails(); };
        if (commands.Shortcut == null)
            tray.ShowBalloonTip(3500, "全局快捷键被占用", "可双击系统托盘的小蜗图标呼出或收起。", ToolTipIcon.Info);
    }

    private bool Ready { get { return !exiting && !pickingFiles && (window == null || window.Ready); } }

    private PetWindow Window()
    {
        if (window == null) window = new PetWindow(Parked, RecycleReported);
        return window;
    }

    internal void ShowPet()
    {
        if (Ready) Window().Appear(true);
    }

    private void Toggle()
    {
        if (!Ready) return;
        if (window == null || !window.Visible) ShowPet();
        else window.Depart();
    }

    private void Quit()
    {
        exiting = true;
        Parked();
    }

    private void Parked()
    {
        if (!exiting || pickingFiles) return;
        if (window == null || !window.Visible) ExitThread();
        else if (window.Ready) window.Depart();
    }

    private void PickFiles()
    {
        if (!Ready) return;
        pickingFiles = true;
        try
        {
            using (var picker = new OpenFileDialog
            {
                Title = "选择要送入 Windows 回收站的文件", Multiselect = true, CheckFileExists = true,
                DereferenceLinks = false, Filter = "所有文件|*.*"
            })
            {
                if (picker.ShowDialog() == DialogResult.OK && !exiting) Window().Feed(picker.FileNames, null);
            }
        }
        finally
        {
            pickingFiles = false;
            Parked();
        }
    }

    private void RecycleReported(Recycle.Result report)
    {
        lastError = report.Failed.Count == 0 ? null
            : "已移入回收站：" + report.Succeeded + " 项\r\n未完成：" + report.Failed.Count + " 项\r\n\r\n" +
                String.Join("\r\n", report.Failed.GetRange(0, Math.Min(5, report.Failed.Count)));
        details.Visible = lastError != null;
        if (lastError != null)
            tray.ShowBalloonTip(4200, "有项目无法移入回收站", "可在托盘菜单中查看上次回收详情。", ToolTipIcon.Warning);
    }

    private void ShowDetails()
    {
        if (lastError != null) MessageBox.Show(lastError, "赛博小蜗 · 回收详情", MessageBoxButtons.OK, MessageBoxIcon.Information);
    }

    internal static void OpenBin()
    {
        try
        {
            using (Process.Start(new ProcessStartInfo("explorer.exe", "shell:RecycleBinFolder") { UseShellExecute = true })) { }
        }
        catch (Exception error) { MessageBox.Show(error.Message, "无法打开回收站"); }
    }

    protected override void ExitThreadCore()
    {
        tray.Visible = false;
        base.ExitThreadCore();
    }

    protected override void Dispose(bool disposing)
    {
        if (disposing)
        {
            commands.Dispose();
            if (window != null) window.Dispose();
            tray.Dispose();
            menu.Dispose();
            icon.Dispose();
        }
        base.Dispose(disposing);
    }
}

internal sealed class CommandWindow : NativeWindow, IDisposable
{
    private const string Caption = "CyberSnail.Command.1";
    private const int ShowMessage = 0x8148;
    private const int HotkeyMessage = 0x0312;
    private readonly Action onToggle, onShow;
    internal string Shortcut { get; private set; }

    internal CommandWindow(Action onToggle, Action onShow)
    {
        this.onToggle = onToggle;
        this.onShow = onShow;
        CreateHandle(new CreateParams { Caption = Caption });
        const uint altControlNoRepeat = 0x4003;
        if (RegisterHotKey(Handle, 1, altControlNoRepeat, (uint)Keys.F10))
            Shortcut = "Ctrl+Alt+F10";
        else if (RegisterHotKey(Handle, 1, altControlNoRepeat | 4, (uint)Keys.S))
            Shortcut = "Ctrl+Alt+Shift+S";
    }

    internal static void ShowExisting()
    {
        for (int attempt = 0; attempt < 12; attempt++)
        {
            IntPtr window = FindWindow(null, Caption);
            if (window != IntPtr.Zero) { PostMessage(window, ShowMessage, IntPtr.Zero, IntPtr.Zero); return; }
            Thread.Sleep(40);
        }
    }

    protected override void WndProc(ref Message message)
    {
        if (message.Msg == HotkeyMessage && message.WParam.ToInt32() == 1) onToggle();
        else if (message.Msg == ShowMessage) onShow();
        else base.WndProc(ref message);
    }

    public void Dispose()
    {
        if (Shortcut != null) UnregisterHotKey(Handle, 1);
        DestroyHandle();
    }

    [DllImport("user32.dll", SetLastError = true)]
    private static extern bool RegisterHotKey(IntPtr window, int id, uint modifiers, uint key);
    [DllImport("user32.dll", SetLastError = true)]
    private static extern bool UnregisterHotKey(IntPtr window, int id);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern IntPtr FindWindow(string type, string title);
    [DllImport("user32.dll", SetLastError = true)]
    private static extern bool PostMessage(IntPtr window, int message, IntPtr wParam, IntPtr lParam);
}
