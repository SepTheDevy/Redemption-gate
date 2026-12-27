// Windows x64, .NET Framework. No console, elevated token or build tools needed.
using System;
using System.Diagnostics;
using System.Text;
using System.Threading;
using System.IO;
using System.IO.Compression;
using System.Reflection;
using System.Security.Cryptography;
using System.Windows.Forms;

internal sealed class Gate
{
    internal static readonly string Here = Path.GetDirectoryName(Application.ExecutablePath);
    internal readonly string Home, Runtime, Campaign;
    internal readonly bool Local, Updated;
    internal string Game, Pack;
    internal bool Original, Repair, PrepareOnly, Verify;
    internal bool Shortcuts = true, Dropped;
    internal Action<string> Progress = delegate { };
    private readonly string preferences, log;
    private readonly object logLock = new object();

    internal Gate(string[] args)
    {
        Updated = Array.IndexOf(args, "--after-update") >= 0;
        Local = GateBuild.Hash.Length == 0 || File.Exists(Path.Combine(Here, "Gate.local"));
        if (Local)
        {
            if (args.Length != 0 && !(Updated && args.Length == 1) && args[0] != "--basic")
                throw new ArgumentException("This is the local Play launcher.");
            Home = Here;
            Campaign = Runtime = Play.Root;
            Game = Path.Combine(Campaign, "Data");
            Pack = "";
            Shortcuts = false;
            log = Path.Combine(Home, "Launcher.log");
            return;
        }
        string profile = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
        Home = Path.Combine(profile, "Redemption Gate");
        // Keep diagnostic installs separate from a real Windows profile.
        bool diagnostic = Array.IndexOf(args, "--verify") >= 0 || Array.IndexOf(args, "--prepare-only") >= 0;
        int idx = Array.IndexOf(args, "--profile");
        if (diagnostic && idx >= 0 && idx + 1 < args.Length)
            Home = Path.GetFullPath(args[idx + 1]);
        Campaign = Path.Combine(Home, "Campaign");
        Runtime = Path.Combine(Home, "Runtime", GateBuild.Hash.Substring(0, 16));
        Directory.CreateDirectory(Home);
        preferences = Path.Combine(Home, "launcher.txt");
        log = Path.Combine(Home, "Setup.log");
        Game = Here;
        Pack = "";
        bool chosen = false;
        if (File.Exists(preferences))
        {
            string[] saved = File.ReadAllLines(preferences);
            if (saved.Length >= 3)
            {
                if (!Finder.IsGame(Here)) Game = saved[0];
                if (String.Equals(Game, saved[0], StringComparison.OrdinalIgnoreCase))
                {
                    Original = saved[1] == "original";
                    if (File.Exists(saved[2]) || Directory.Exists(saved[2])) Pack = saved[2];
                }
                Shortcuts = saved.Length < 4 || saved[3] != "none";
            }
        }
        for (int i = 0; i < args.Length; i++)
        {
            switch (args[i])
            {
                case "--basic": case "--after-update": break;
                case "--profile": if (!diagnostic) throw new ArgumentException("Profile needs a diagnostic mode."); i++; break;
                case "--prepare-only": PrepareOnly = true; break;
                case "--verify": Verify = true; break;
                case "--game": Game = Path.GetFullPath(args[++i]); chosen = true; break;
                case "--no-shortcut": Shortcuts = false; break;
                case "--repair": Repair = true; break;
                case "--neural": Pack = Path.GetFullPath(args[++i]); Original = false; break;
                case "--auto": Pack = ""; Original = false; break;
                case "--original": Pack = ""; Original = true; break;
                default:
                    // Files dragged onto the program: the game, or the texture pack.
                    if (args[i].StartsWith("-") || !(File.Exists(args[i]) || Directory.Exists(args[i])))
                        throw new ArgumentException("Unknown launcher option " + args[i]);
                    Dropped = true;
                    if (String.Equals(Path.GetExtension(args[i]), ".zip", StringComparison.OrdinalIgnoreCase))
                    {
                        Pack = Path.GetFullPath(args[i]);
                        Original = false;
                    }
                    else
                    {
                        Game = Finder.Locate(args[i]) ?? Path.GetFullPath(args[i]);
                        chosen = true;
                    }
                    break;
            }
        }
        if (!chosen && !Finder.IsGame(Game))
        {
            string found = Finder.Find();
            if (found != null) Game = found;
            else if (Game == Here) Game = "";
        }
    }

    // True when this is the copy that the shortcuts start.
    internal bool Installed
    {
        get { return String.Equals(Here, Home, StringComparison.OrdinalIgnoreCase); }
    }

    internal static string Quote(string value)
    {
        if (value.IndexOfAny(new [] {'"', '\n', '\r', '\0'}) >= 0)
            throw new ArgumentException("Choose a valid Windows path.");
        int n = value.Length - value.TrimEnd('\\').Length;
        return "\"" + value + new string('\\', n) + "\"";
    }

    internal void Record(string line)
    {
        lock (logLock) File.AppendAllText(log, line + Environment.NewLine);
    }

    private void Report(string line)
    {
        Record(line);
        Progress(line);
    }

    internal static string Sha(Stream input)
    {
        using (var alg = SHA256.Create())
            return BitConverter.ToString(alg.ComputeHash(input)).Replace("-", "").ToLowerInvariant();
    }

    internal static bool Intact(string folder, string resource)
    {
        // Verify the embedded manifest before trusting a previously unpacked tool.
        using (Stream stream = typeof(Gate).Assembly.GetManifestResourceStream(resource))
        using (var reader = new StreamReader(stream, Encoding.UTF8))
        {
            string line;
            while ((line = reader.ReadLine()) != null)
            {
                string name = line.Substring(66);
                string path = Path.Combine(folder, name);
                if (!File.Exists(path)) return false;
                // The LGPL components may be replaced by the user.
                if (resource == "Gate.Files" &&
                    (name == "soft_oal.dll" || name == "libmp3lame.dll" || name == "ffmpeg.exe")) continue;
                using (var input = File.OpenRead(path))
                    if (Sha(input) != line.Substring(0, 64)) return false;
            }
        }
        return true;
    }

    private static void MoveRuntime(string source, string destination)
    {
        for (int attempt = 0; ; ++attempt)
        {
            try { Directory.Move(source, destination); return; }
            catch (UnauthorizedAccessException) { if (attempt >= 9) throw; }
            catch (IOException e) { if (attempt >= 9 || ((e.HResult & 65535) != 32 && (e.HResult & 65535) != 33)) throw; }
            Thread.Sleep(Math.Min(80 << attempt, 1000));
        }
    }

    internal void InstallTools()
    {
        if (Local || Intact(Runtime, "Gate.Files")) return;
        Report("Unpacking the engine and offline tools");
        string temp = Runtime + "-" + Guid.NewGuid().ToString("N");
        Directory.CreateDirectory(temp);
        try
        {
            using (var stream = typeof(Gate).Assembly.GetManifestResourceStream("Gate.Payload"))
            {
                if (Sha(stream) != GateBuild.Hash) throw new InvalidDataException("The launcher is damaged. Extract it again from the ZIP.");
                stream.Position = 0;
                using (var zip = new ZipArchive(stream, ZipArchiveMode.Read))
                {
                    foreach (var file in zip.Entries)
                    {
                        string target = Path.GetFullPath(Path.Combine(temp, file.FullName));
                        if (!target.StartsWith(temp + "\\", StringComparison.OrdinalIgnoreCase))
                            throw new InvalidDataException("Invalid package path.");
                        Directory.CreateDirectory(Path.GetDirectoryName(target));
                        using (Stream source = file.Open())
                        using (Stream output = new FileStream(target, FileMode.CreateNew, FileAccess.Write))
                            source.CopyTo(output);
                    }
                }
            }
            if (!Intact(temp, "Gate.Files")) throw new InvalidDataException("Engine verification failed. Extract the launcher again.");
            if (Directory.Exists(Runtime)) MoveRuntime(Runtime, Runtime + ".old-" + Guid.NewGuid().ToString("N"));
            MoveRuntime(temp, Runtime);
        }
        finally
        {
            if (Directory.Exists(temp)) Directory.Delete(temp, true);
        }
    }

    private void RunTool(string program, string args, bool game)
    {
        string failure = null;
        var start = new ProcessStartInfo(Path.Combine(Runtime, program), args);
        start.UseShellExecute = false;
        start.WorkingDirectory = game ? Campaign : Runtime;
        start.CreateNoWindow = true;
        start.RedirectStandardOutput = true;
        start.RedirectStandardError = true;
        start.StandardErrorEncoding = start.StandardOutputEncoding = Encoding.UTF8;
        using (var p = new Process())
        {
            p.StartInfo = start;
            p.ErrorDataReceived += delegate(object sender, DataReceivedEventArgs e)
            {
                if (e.Data != null) Record(e.Data);
            };
            p.Start();
            p.BeginErrorReadLine();
            string line;
            while ((line = p.StandardOutput.ReadLine()) != null)
            {
                if (line.StartsWith("ERROR|")) failure = line.Substring(6);
                if (game || failure != null) Record(line);
                else Report(line);
            }
            p.WaitForExit();
            if (p.ExitCode != 0)
            {
                if (failure != null) throw new InvalidDataException(failure);
                throw new InvalidOperationException(game ?
                    "The game stopped. Check your Vulkan graphics driver and open the setup log for details." :
                    "Setup stopped. Check free disk space and open the setup log for details.");
            }
        }
    }

    internal void Run(Action playing)
    {
        if (Local)
        {
            Play.Run(null, playing);
            return;
        }
        File.WriteAllText(log, "Redemption Gate " + GateBuild.Version + "   " + DateTime.Now + Environment.NewLine);
        if (String.IsNullOrWhiteSpace(Game))
            throw new InvalidDataException("Redemption was not found on this PC. Install it from Steam or GOG, or pick its folder.");
        Game = Finder.Locate(Game) ?? Path.GetFullPath(Game);
        InstallTools();
        string args = "-I -B -u -X utf8 -m gate_setup.setup --game " + Quote(Game) + " --campaign " + Quote(Campaign);
        if (Repair) args += " --repair";
        if (Original) args += " --original";
        else if (Pack.Length != 0) args += " --neural " + Quote(Pack);
        RunTool(@"python\python.exe", args, false);
        File.WriteAllLines(preferences, new [] {Game, Original ? "original" : "auto", Pack,
                                                Shortcuts ? "shortcut" : "none"});
        if (PrepareOnly && !Verify) return;
        // The installed copy leaves shortcuts alone, so a deleted one stays deleted.
        if (Shortcuts && !Verify && !Installed)
        {
            // A missing shortcut must never stop the game from starting.
            try { Finder.Install(Home); }
            catch (Exception ex) { Record(ex.ToString()); }
        }
        string data = Path.Combine(Campaign, "Data");
        args = "silver-mines " + Quote(data) + " --prague-profile --main-menu";
        if (Verify)
        {
            // Exercise the current HUD without touching a real slot or invoking the old HUD tests.
            string checks = Directory.CreateDirectory(Path.Combine(Campaign, "target")).FullName;
            string script = Path.Combine(checks, "launcher-check.ui");
            File.WriteAllText(script, "new-screen\nsettings PragueSaves\nsize 1280x720\nwait 6000\nshot launcher\n");
            args += " --verify --new-screen --ui-script " + Quote(script)
                + (Directory.Exists(Path.Combine(data, "HD")) ? " --hd-test" : "");
        }
        Report(Verify ? "Verifying the campaign" : "Starting Redemption Gate");
        playing();
        RunTool("RedemptionGate.exe", args, true);
        Record(Verify ? "Game verification passed." : "Game closed.");
    }

    [STAThread]
    public static int Main(string[] args)
    {
        if (args.Length == 2 && args[0] == "--verify-slot" &&
            (GateBuild.Hash.Length == 0 || File.Exists(Path.Combine(Here, "Gate.local"))))
        {
            try { return Play.Run(args[1], delegate {}); }
            catch (Exception) { return 1; }
        }
        bool silent = Array.IndexOf(args, "--verify") >= 0 || Array.IndexOf(args, "--prepare-only") >= 0;
        Gate gate = null;
        try
        {
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            gate = new Gate(args);
            string key;
            using (var bytes = new MemoryStream(Encoding.UTF8.GetBytes(gate.Home.ToLowerInvariant()))) key = Sha(bytes);
            bool owner;
            using (var mutex = new Mutex(true, @"Local\RedemptionGate-" + key, out owner))
            {
                if (!owner && gate.Updated)
                {
                    try { owner = mutex.WaitOne(15000); }
                    catch (AbandonedMutexException) { owner = true; }
                }
                if (!owner) throw new InvalidOperationException("Redemption Gate is already open for this Windows profile.");
                if (silent) gate.Run(delegate {});
                else Application.Run(new Launcher(gate, Array.IndexOf(args, "--basic") >= 0));
                GC.KeepAlive(mutex);
                mutex.ReleaseMutex();
            }
            return 0;
        }
        catch (Exception ex)
        {
            if (gate != null) { try { gate.Record(ex.ToString()); } catch (IOException) {} catch (UnauthorizedAccessException) {} }
            if (!silent) MessageBox.Show(ex.Message, "Redemption Gate", MessageBoxButtons.OK, MessageBoxIcon.Error);
            return 1;
        }
    }
}
