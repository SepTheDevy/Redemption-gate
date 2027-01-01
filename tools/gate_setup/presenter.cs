// Both the desktop and the basic window call the same setup, game and updater code.
using System;
using System.Drawing;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Forms;

internal sealed partial class Launcher
{
    internal Action<object> Send = delegate {};
    internal bool Loading { get { return loading && !IsDisposed && !Disposing; } }
    bool loading, checking, started, interactive;
    readonly Button updateButton;
    readonly CancellationTokenSource lifetime = new CancellationTokenSource();
    CancellationTokenSource download;
    global::Update offer;
    Label splash;
    string updateState = "checking", updateInfo = "Checking GitHub…";

    [DllImport("dwmapi.dll")]
    static extern int DwmSetWindowAttribute(IntPtr handle, int attribute, ref int value, int size);

    bool InstalledGame
    {
        get { return gate.Local || File.Exists(Path.Combine(gate.Campaign, "Data", ".gate-source")); }
    }

    void LogProblem(Exception ex)
    {
        try { gate.Record(ex.ToString()); }
        catch (IOException) {}
        catch (UnauthorizedAccessException) {}
    }

    void PrepareWindow(bool basic)
    {
        FormClosed += delegate { lifetime.Cancel(); };
        if (basic)
        {
            EnableBasic(true);
            Shown += delegate { StartActions(); };
            return;
        }
        loading = true;
        AcceptButton = null;
        foreach (Control control in Controls) control.Hide();
        FormBorderStyle = FormBorderStyle.Sizable;
        MaximizeBox = true;
        BackColor = Color.FromArgb(10, 9, 15);
        var screen = Screen.FromPoint(Cursor.Position).WorkingArea;
        int w = Math.Min(U(1366), (int)(screen.Width * 0.94));
        int h = Math.Min(U(810), screen.Height - U(72));
        ClientSize = new Size(w, h);
        MinimumSize = SizeFromClientSize(new Size(Math.Min(U(910), w), Math.Min(U(550), h)));
        splash = new Label { ForeColor = Color.FromArgb(221, 218, 228), Dock = DockStyle.Fill,
            Text = "R E D E M P T I O N    G A T E", Font = new Font("Georgia", 17),
            TextAlign = ContentAlignment.MiddleCenter };
        Controls.Add(splash);
        Shown += async delegate {
            try
            {
                int dark = 1;
                DwmSetWindowAttribute(Handle, 20, ref dark, 4);
                var folder = await Task.Run(() => Front.Prepare(gate.Home));
                if (!Loading) return;
                var timeout = Task.Delay(15000, lifetime.Token);
                var start = Front.Start(this, folder, gate.Home);
                if (await Task.WhenAny(start, timeout) == start) await start;
                if (Loading) await timeout;
                if (Loading) Fallback(new TimeoutException("The desktop took too long to start."));
            }
            catch (Exception ex) { if (Loading) Fallback(ex); }
        };
    }

    internal void Fallback(Exception ex)
    {
        if (IsDisposed || Disposing || (!loading && !interactive)) return;
        loading = interactive = false;
        LogProblem(ex);
        Send = delegate {};
        BeginInvoke(new Action(delegate {
            if (IsDisposed) return;
            var view = Controls["Front"];
            if (view != null) view.Dispose();
            splash.Dispose();
            WindowState = FormWindowState.Normal;
            MinimumSize = Size.Empty;
            FormBorderStyle = FormBorderStyle.FixedSingle;
            MaximizeBox = false;
            ClientSize = new Size(U(664), U(534));
            BackColor = Ink;
            foreach (Control c in Controls) c.Visible = c != bar && (c != shortcut || !gate.Installed);
            AcceptButton = play;
            CenterToScreen();
            EnableBasic(!running);
            status.Text = "Basic mode. Install Microsoft Edge WebView2 for the animated launcher.";
            StartActions();
        }));
    }

    void EnableBasic(bool enabled)
    {
        foreach (Control c in Controls)
        {
            if (!(c is Button || c is TextBox || c is CheckBox)) continue;
            c.Enabled = enabled && !(gate.Local &&
                (c == game || c == original || c == auto || c == chooseZip || c == chooseFolder ||
                 c.Text == "Repair" || c.Text.StartsWith("Browse")));
        }
        updateButton.Enabled = enabled && !checking;
    }

    void StartActions()
    {
        if (started) return;
        started = true;
        if (gate.Dropped && Finder.IsGame(game.Text)) Begin(false, false);
        else CheckRelease();
    }

    void SyncSettings()
    {
        if (!interactive) return;
        Send(new {
            type = "settings", local = gate.Local, installed = InstalledGame, updated = gate.Updated,
            found = gate.Local || Finder.IsGame(game.Text), folder = game.Text, pack = gate.Pack,
            mode = gate.Original ? "original" : gate.Pack.Length == 0 ? "auto" :
                File.Exists(gate.Pack) ? "zip" : "folder",
            hd = Directory.Exists(Path.Combine(gate.Campaign, "Data", "HD")),
            shortcuts = shortcut.Checked, canShortcut = !gate.Installed,
            saves = Directory.Exists(Path.Combine(gate.Campaign, "PragueSaves"))
        });
    }

    internal void Dropped(string path)
    {
        if (running || gate.Local || !interactive || String.IsNullOrEmpty(path)) return;
        if (path.EndsWith(".zip", StringComparison.OrdinalIgnoreCase)) SelectMode(false, path);
        else Choose(path);
        Send(new { type = "setup" });
    }

    internal void Command(string name)
    {
        if (name == "ready" && Loading)
        {
            loading = false;
            interactive = true;
            splash.Hide();
            SyncSettings();
            ShowRelease();
            StartActions();
            return;
        }
        if (!interactive) return;
        if (name == "cancel" && download != null) download.Cancel();
        if (running) return;
        switch (name)
        {
            case "play": Begin(false, false); return;
            case "saves": OpenSaves(); return;
            case "log": OpenLog(); return;
            case "licenses": Begin(false, true); return;
            case "check": CheckRelease(); return;
            case "install": InstallRelease(); return;
        }
        if (gate.Local) return;
        switch (name)
        {
            case "browse": PickGame(); break;
            case "original": SelectMode(true, ""); break;
            case "auto": SelectMode(false, ""); break;
            case "zip": TextureZip(); break;
            case "folder": TextureFolder(); break;
            case "repair": Begin(true, false); break;
            case "shortcuts": shortcut.Checked = !shortcut.Checked; SyncSettings(); break;
        }
    }

    void ShowRelease()
    {
        updateButton.Text = checking ? "Checking GitHub…" : offer == null ? "Check for updates" : "Update to " + offer.Number;
        updateButton.Enabled = !checking && !running;
        Send(new { type = "release", state = updateState, info = updateInfo,
            version = offer == null ? null : offer.Number, notes = offer == null ? null : offer.Notes,
            bytes = offer == null ? 0 : offer.Size });
    }

    async void CheckRelease()
    {
        if (running || checking) return;
        checking = true;
        updateState = "checking";
        updateInfo = "Checking GitHub…";
        ShowRelease();
        try
        {
            offer = await Task.Run(() => global::Update.Check(lifetime.Token));
            updateState = offer == null ? "current" : "new";
            updateInfo = offer == null ? "No newer public release" : "Update keeps your saves. No reinstall needed.";
        }
        catch (Exception ex)
        {
            if (lifetime.IsCancellationRequested) return;
            offer = null;
            LogProblem(ex);
            updateState = "offline";
            updateInfo = ex is InvalidDataException ? ex.Message : "Could not check GitHub. You can still play offline.";
        }
        if (IsDisposed || lifetime.IsCancellationRequested) return;
        checking = false;
        if (!interactive && !running) status.Text = updateInfo;
        ShowRelease();
    }

    async void InstallRelease()
    {
        if (running || checking || offer == null) return;
        running = true;
        EnableBasic(false);
        download = new CancellationTokenSource();
        Action<string, int> show = delegate(string text, int percent) {
            status.Text = text + (percent >= 0 ? "   " + percent + "%" : "");
            updateButton.Text = percent == -2 ? "Installing…" : "Cancel download";
            updateButton.Enabled = percent != -2;
            Send(new { type = "busy", text, percent, cancel = percent != -2 });
        };
        show("Connecting to GitHub…", 0);
        try
        {
            await Task.Run(() => offer.Install(gate, (text, percent) =>
                Invoke(new Action(delegate { show(text, percent); })), download.Token));
            running = false;
            Close();
        }
        catch (Exception ex)
        {
            running = false;
            EnableBasic(true);
            bool cancelled = download.IsCancellationRequested;
            string message = cancelled ? "Download cancelled." :
                ex is InvalidDataException ? ex.Message :
                "Update failed. Close the game and check your connection, disk space and write access.";
            if (!cancelled) LogProblem(ex);
            status.Text = message;
            ShowRelease();
            Send(new { type = "idle", message });
        }
        finally
        {
            download.Dispose();
            download = null;
        }
    }
}
