// The developer's local game and profile live beside the Launcher folder.
using System;
using System.Diagnostics;
using System.IO;
using System.Windows.Forms;

internal static class Play
{
    internal static readonly string Root = Path.GetFullPath(Path.Combine(Application.StartupPath, ".."));

    internal static int Run(string slotNumber, Action playing)
    {
        bool check = slotNumber != null;
        string root = Root;
        string engine = Path.Combine(root, "RedemptionGate.exe");
        string data = Path.Combine(root, "Data");
        if (!File.Exists(engine) || !File.Exists(Path.Combine(data, "Levels.nob")))
            throw new FileNotFoundException("Keep the launcher in the Launcher folder beside the installed game and Data folder.");
        string options = "silver-mines \"" + data + "\" --prague-profile --main-menu";
        if (check)
        {
            int slot;
            if (!Int32.TryParse(slotNumber, out slot) || slot < 1 || slot > 4) return 2;
            string save = Path.Combine(root, "PragueSaves", "manual-" + slot + ".json");
            if (!File.Exists(save)) return 3;
            options += " --verify --with-profile --turn-test \"" + save + "\"";
        }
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
            playing();
            game.BeginOutputReadLine();
            game.BeginErrorReadLine();
            game.WaitForExit();
            if (game.ExitCode != 0 && !check)
                throw new InvalidOperationException("The game stopped. See " + output);
            return game.ExitCode;
        }
    }
}
