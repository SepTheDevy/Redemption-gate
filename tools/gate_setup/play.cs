// Local Play button. The offline installer has its own entry point in launcher.cs.
using System;
using System.Diagnostics;
using System.IO;
using System.Windows.Forms;

internal static class Play
{
    [STAThread]
    public static int Main(string[] args)
    {
        bool check = args.Length == 2 && args[0] == "--verify-slot";
        try
        {
            string root = Path.GetFullPath(Path.Combine(Application.StartupPath, ".."));
            string engine = Path.Combine(root, "RedemptionGate.exe");
            string data = Path.Combine(root, "Data");
            if (!File.Exists(engine) || !File.Exists(Path.Combine(data, "Levels.nob")))
                throw new FileNotFoundException("Keep the launcher in the Launcher folder beside the installed game and Data folder.");
            string options = "silver-mines \"" + data + "\" --prague-profile --main-menu";
            if (check)
            {
                int slot;
                if (!Int32.TryParse(args[1], out slot) || slot < 1 || slot > 4) return 2;
                string save = Path.Combine(root, "PragueSaves", "manual-" + slot + ".json");
                if (!File.Exists(save)) return 3;
                options += " --verify --with-profile --turn-test \"" + save + "\"";
            }
            else if (args.Length != 0) return 2;
            string output = Path.Combine(root, check ? "VerifySlot.log" : "PragueDemo.log");
            // Hold the log open for the entire game so two copies can't write the same saves.
            using (var stream = new FileStream(output, FileMode.Create, FileAccess.Write, FileShare.Read))
            using (var log = new StreamWriter(stream) { AutoFlush = true })
            using (var game = new Process())
            {
                game.StartInfo = new ProcessStartInfo(engine, options) {
                    WorkingDirectory = Path.GetDirectoryName(root),
                    CreateNoWindow = true, UseShellExecute = false,
                    RedirectStandardOutput = true, RedirectStandardError = true
                };
                DataReceivedEventHandler write = delegate(object sender, DataReceivedEventArgs line) {
                    if (line.Data != null) lock (log) log.WriteLine(line.Data);
                };
                game.OutputDataReceived += write;
                game.ErrorDataReceived += write;
                game.Start();
                game.BeginOutputReadLine();
                game.BeginErrorReadLine();
                game.WaitForExit();
                if (game.ExitCode != 0 && !check)
                    MessageBox.Show("The game stopped. See " + output, "Redemption Gate");
                return game.ExitCode;
            }
        }
        catch (Exception e)
        {
            if (!check) MessageBox.Show(e.Message, "Redemption Gate");
            return 1;
        }
    }
}
