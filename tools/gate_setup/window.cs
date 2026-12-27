using System;
using System.ComponentModel;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.IO;
using System.Windows.Forms;

internal sealed partial class Launcher : Form
{
    static readonly Color Ink = Color.FromArgb(25, 20, 23), Raised = Color.FromArgb(47, 36, 39),
        Gold = Color.FromArgb(225, 185, 122), Ivory = Color.FromArgb(246, 232, 210),
        Muted = Color.FromArgb(196, 177, 166), Wine = Color.FromArgb(128, 34, 51);
    readonly Gate gate;
    readonly TextBox game;
    readonly Button play, original, auto, chooseZip, chooseFolder;
    readonly Label pack, status;
    readonly ProgressBar bar;
    readonly CheckBox shortcut;
    readonly BackgroundWorker worker = new BackgroundWorker();
    readonly float scale;
    bool running;

    internal Launcher(Gate state, bool basic)
    {
        gate = state;
        Text = "Redemption Gate";
        using (Graphics g = CreateGraphics()) scale = g.DpiX / 96f;
        AutoScaleMode = AutoScaleMode.None;
        ClientSize = new Size(U(664), U(534));
        BackColor = Ink;
        ForeColor = Ivory;
        Font = new Font("Segoe UI", 10);
        FormBorderStyle = FormBorderStyle.FixedSingle;
        StartPosition = FormStartPosition.CenterScreen;
        MaximizeBox = false;
        DoubleBuffered = true;
        Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        Title("R E D E M P T I O N    G A T E", 103, 23, 535, 38, "Georgia", 19f, Ivory);
        Title("T U R N - B A S E D    C H R O N I C L E     /     " + GateBuild.Version, 106, 62, 506, 22, "Segoe UI", 8.5f, Gold);
        Title("ENGLISH GAME FOLDER", 32, 123, 200, 22, "Segoe UI Semibold", 9, Gold);
        Title("or drag Vampire.exe or the folder onto this window", 232, 123, 398, 22, "Segoe UI", 8.5f, Muted)
            .TextAlign = ContentAlignment.MiddleRight;
        game = new TextBox { Text = gate.Game, ForeColor = Ivory, BackColor = Raised, BorderStyle = BorderStyle.FixedSingle,
                             Bounds = Box(34, 154, 475, 30), Font = new Font("Segoe UI", 11) };
        game.AccessibleName = "English game folder";
        game.TextChanged += delegate { RefreshPaths(); };
        Controls.Add(game);
        Clicker("Browse…", 520, 149, 110, 35, delegate { PickGame(); });
        Title("TEXTURES", 32, 209, 250, 22, "Segoe UI Semibold", 9, Gold);
        original = Clicker("Original", 34, 237, 122, 36, delegate { SelectMode(true, ""); });
        auto = Clicker("Auto-detect", 164, 237, 142, 36, delegate { SelectMode(false, ""); });
        chooseZip = Clicker("Choose ZIP…", 314, 237, 148, 36, delegate { TextureZip(); });
        chooseFolder = Clicker("Choose folder…", 470, 237, 160, 36, delegate { TextureFolder(); });
        pack = Title("", 32, 280, 598, 25, "Segoe UI", 9.5f, Muted);
        pack.AutoEllipsis = true;
        status = Title("", 32, 323, 600, 25, "Segoe UI", 10, Ivory);
        status.AutoEllipsis = true;
        bar = new ProgressBar { Bounds = Box(34, 354, 596, 4), Visible = false, Style = ProgressBarStyle.Marquee };
        Controls.Add(bar);
        play = Clicker("Set up & play", 34, 376, 295, 52, delegate { Begin(false, false); });
        play.Font = new Font("Georgia", 14);
        play.BackColor = Wine;
        play.FlatAppearance.BorderColor = Gold;
        AcceptButton = play;
        ActiveControl = play;
        Clicker("Repair", 339, 376, 128, 52, delegate { Begin(true, false); }).Enabled = !gate.Local;
        Clicker("Open saves", 477, 376, 153, 52, delegate { OpenSaves(); });
        shortcut = new CheckBox { Text = "Add a desktop and Start menu shortcut", Checked = gate.Shortcuts,
                                  Bounds = Box(36, 440, 380, 26), ForeColor = Ivory, BackColor = Color.Transparent,
                                  Font = new Font("Segoe UI", 9.5f), Visible = !gate.Installed };
        shortcut.CheckedChanged += delegate { gate.Shortcuts = shortcut.Checked; };
        Controls.Add(shortcut);
        Title("NVIDIA RTX™    /    Uses the NVIDIA DLSS SDK", 32, 492, 355, 21, "Segoe UI", 8.5f, Muted);
        Foot(gate.Local ? "Game log" : "Setup log", 416, delegate { OpenLog(); });
        Foot("Licenses", 531, delegate { Begin(false, true); });
        updateButton = Clicker("Check for updates", 428, 437, 202, 34, delegate {
            if (download != null) download.Cancel();
            else if (offer == null) CheckRelease();
            else InstallRelease();
        });
        SelectMode(gate.Original, gate.Pack);
        RefreshPaths();
        gate.Progress = delegate(string s) { BeginInvoke(new Action(delegate {
            status.Text = s;
            Send(new { type = "busy", text = s });
        })); };
        AllowDrop = game.AllowDrop = !gate.Local;
        DragEnter += Entering;
        DragDrop += Dropping;
        game.DragEnter += Entering;
        game.DragDrop += Dropping;
        PrepareWindow(basic);
        FormClosing += delegate(object sender, FormClosingEventArgs e) {
            if (running && e.CloseReason == CloseReason.UserClosing) e.Cancel = true;
        };
    }

    int U(int n) { return (int)Math.Round(n * scale); }
    Rectangle Box(int x, int y, int w, int h) { return new Rectangle(U(x), U(y), U(w), U(h)); }

    Label Title(string text, int x, int y, int w, int h, string family, float size, Color tint)
    {
        var label = new Label { Text = text, UseMnemonic = false, Font = new Font(family, size),
            Bounds = Box(x, y, w, h), TextAlign = ContentAlignment.MiddleLeft,
            BackColor = Color.Transparent, ForeColor = tint };
        Controls.Add(label);
        return label;
    }

    Button Clicker(string text, int x, int y, int w, int h, EventHandler click)
    {
        var button = new Button { Text = text, UseMnemonic = false, FlatStyle = FlatStyle.Flat,
            Bounds = Box(x, y, w, h), BackColor = Raised, ForeColor = Ivory, Cursor = Cursors.Hand };
        button.FlatAppearance.BorderColor = Color.FromArgb(95, 73, 65);
        button.FlatAppearance.MouseOverBackColor = Color.FromArgb(102, 52, 52);
        button.Click += click;
        Controls.Add(button);
        return button;
    }

    void Foot(string name, int left, EventHandler click)
    {
        var b = Clicker(name, left, 485, 99, 34, click);
        b.BackColor = Ink;
        b.FlatAppearance.BorderSize = 0;
        b.ForeColor = Gold;
        b.Font = new Font("Segoe UI", 9);
    }

    protected override void OnPaintBackground(PaintEventArgs e)
    {
        base.OnPaintBackground(e);
        if (scale <= 0) return;
        var g = e.Graphics;
        g.SmoothingMode = SmoothingMode.AntiAlias;
        g.ScaleTransform(scale, scale);
        using (var fade = new LinearGradientBrush(new Point(0, 0), new Point(680, 108),
                   Color.FromArgb(86, 24, 42), Color.FromArgb(35, 22, 30)))
        using (var line = new Pen(Gold, 1.3f))
        using (var faint = new Pen(Color.FromArgb(87, 67, 60)))
        using (var red = new SolidBrush(Color.FromArgb(193, 53, 65)))
        {
            g.FillRectangle(fade, 0, 0, 665, 104);
            g.DrawLine(line, 0, 104, 664, 104);
            g.DrawLine(faint, 34, 311, 630, 311);
            g.DrawLine(faint, 34, 476, 630, 476);
            g.DrawPolygon(line, new [] {new Point(61, 14), new Point(89, 52), new Point(61, 90), new Point(33, 52)});
            g.DrawEllipse(line, 40, 31, 42, 42);
            using (var drop = new GraphicsPath())
            {
                drop.AddBezier(61, 35, 61, 41, 50, 50, 51, 56);
                drop.AddBezier(51, 56, 51, 69, 71, 69, 71, 56);
                drop.AddBezier(71, 56, 72, 50, 61, 41, 61, 35);
                g.FillPath(red, drop);
                g.DrawPath(line, drop);
            }
        }
        g.ResetTransform();
    }

    void PickGame()
    {
        using (var d = new OpenFileDialog { Title = "Pick Vampire.exe (or any file) in your Redemption folder",
            Filter = "Redemption files (Vampire.exe, *.nob)|Vampire.exe;*.nob|All files|*.*", RestoreDirectory = true })
        {
            if (Directory.Exists(game.Text)) d.InitialDirectory = game.Text;
            if (d.ShowDialog(this) == DialogResult.OK) Choose(d.FileName);
        }
    }

    void TextureZip()
    {
        using (var d = new OpenFileDialog { Filter = "Neural Redemption ZIP|*.zip", RestoreDirectory = true })
            if (d.ShowDialog(this) == DialogResult.OK) SelectMode(false, d.FileName);
    }

    void OpenSaves()
    {
        string saves = Path.Combine(gate.Campaign, "PragueSaves");
        if (Directory.Exists(saves)) OpenPath(saves);
        else MessageBox.Show(this, "Your saves will appear here after you start a game.", Text);
    }

    void OpenLog()
    {
        string log = gate.Local ? Path.Combine(gate.Campaign, "PragueDemo.log") : Path.Combine(gate.Home, "Setup.log");
        if (File.Exists(log)) OpenPath(log);
        else MessageBox.Show(this, "The log is created when you start the game.", Text);
    }

    void Choose(string path)
    {
        string folder = Finder.Locate(path);
        if (folder != null) game.Text = folder;
        else MessageBox.Show(this, "That isn't part of an English Redemption installation. " +
            "Its folder holds Levels.nob and Local_Eng.nob.", Text, MessageBoxButtons.OK, MessageBoxIcon.Information);
    }

    void TextureFolder()
    {
        using (var d = new FolderBrowserDialog { ShowNewFolderButton = false,
            Description = "Choose your extracted Neural Redemption folder." })
        {
            if (Directory.Exists(game.Text)) d.SelectedPath = game.Text;
            if (d.ShowDialog(this) == DialogResult.OK) SelectMode(false, d.SelectedPath);
        }
    }

    void Entering(object sender, DragEventArgs e)
    {
        e.Effect = !running && e.Data.GetDataPresent(DataFormats.FileDrop) ? DragDropEffects.Copy : DragDropEffects.None;
    }

    void Dropping(object sender, DragEventArgs e)
    {
        var files = e.Data.GetData(DataFormats.FileDrop) as string[];
        if (running || files == null) return;
        foreach (string file in files)
        {
            if (file.EndsWith(".zip", StringComparison.OrdinalIgnoreCase)) SelectMode(false, file);
            else
            {
                // Let the drag finish before a message box can open.
                string dropped = file;
                BeginInvoke(new Action(delegate { Choose(dropped); }));
            }
        }
    }

    void SelectMode(bool stock, string source)
    {
        gate.Original = stock;
        gate.Pack = source;
        Button selected = stock ? original : source.Length == 0 ? auto : File.Exists(source) ? chooseZip : chooseFolder;
        foreach (var b in new [] {original, auto, chooseZip, chooseFolder})
        {
            b.BackColor = b == selected ? Wine : Raised;
            b.FlatAppearance.BorderColor = b == selected ? Gold : Color.FromArgb(95, 73, 65);
        }
        pack.Text = stock ? "Use the original textures. Your installed HD pack stays available." :
            source.Length != 0 ? "Neural Redemption  /  " + source :
            "Uses Neural Redemption v1 if it is by the game or in Downloads, else original textures.";
        SyncSettings();
    }

    void RefreshPaths()
    {
        bool installed = InstalledGame;
        string text = game.Text.Trim().Trim('"');
        play.Text = installed ? "Play" : "Set up & play";
        status.Text = gate.Local ? "Local campaign. Your saves stay beside Data." :
            installed ? "Campaign installed. Your saves stay in your Windows profile." :
            Finder.IsGame(text) ? "Found your game. Allow 3 GB free, or 5 GB with HD." :
            text.Length == 0 ? "Show me your game: press Browse, or drag its folder here." :
            "That folder needs Levels.nob and Local_Eng.nob (the English game).";
        SyncSettings();
    }

    internal void OpenPath(string path)
    {
        try { Process.Start(new ProcessStartInfo(path) { UseShellExecute = true }); }
        catch (Exception ex) { MessageBox.Show(this, ex.Message, Text); }
    }

    void Begin(bool repair, bool licenses)
    {
        if (running) return;
        if (!licenses && String.IsNullOrWhiteSpace(game.Text)) { PickGame(); return; }
        string located = gate.Local ? null : Finder.Locate(game.Text);
        if (located != null) game.Text = located;
        gate.Game = game.Text.Trim().Trim('"');
        gate.Repair = repair;
        running = true;
        EnableBasic(false);
        status.Text = "Checking the launcher files…";
        Send(new { type = "busy", text = status.Text });
        bar.Visible = true;
        DoWorkEventHandler action = delegate {
            if (licenses) gate.InstallTools();
            else gate.Run(delegate { BeginInvoke(new Action(Hide)); });
        };
        RunWorkerCompletedEventHandler end = null;
        end = delegate(object sender, RunWorkerCompletedEventArgs e) {
            worker.DoWork -= action;
            worker.RunWorkerCompleted -= end;
            running = false;
            if (e.Error == null && !licenses) { Close(); return; }
            EnableBasic(true);
            bar.Visible = false;
            Show();
            RefreshPaths();
            Send(new { type = "idle" });
            if (e.Error != null)
            {
                LogProblem(e.Error);
                status.Text = "Couldn’t finish. Check your choices or open the setup log.";
                MessageBox.Show(this, e.Error.Message, Text, MessageBoxButtons.OK, MessageBoxIcon.Warning);
            }
            else OpenPath(gate.Runtime);
        };
        worker.DoWork += action;
        worker.RunWorkerCompleted += end;
        worker.RunWorkerAsync();
    }
}
