// Finds the player's copy of the game and keeps a launcher they can start again.
// C# 5 only: the launcher is built with the compiler that ships with .NET Framework.
using System;
using System.Collections.Generic;
using System.IO;
using System.Reflection;
using System.Text.RegularExpressions;
using System.Windows.Forms;
using Microsoft.Win32;

internal static class Finder
{
    private const string SteamId = "559680";
    private const string Folder = "Vampire The Masquerade - Redemption";

    internal static bool IsGame(string folder)
    {
        try
        {
            return !String.IsNullOrEmpty(folder) && File.Exists(Path.Combine(folder, "Levels.nob"))
                && File.Exists(Path.Combine(folder, "Local_Eng.nob"));
        }
        catch (ArgumentException) { return false; }
    }

    // Accepts whatever the player points at: the folder, a file in it, the folder
    // above it or a shortcut to the game.
    internal static string Locate(string path)
    {
        if (String.IsNullOrWhiteSpace(path)) return null;
        try
        {
            path = Path.GetFullPath(path.Trim().Trim('"'));
            if (File.Exists(path))
            {
                string extension = Path.GetExtension(path).ToLowerInvariant();
                if (extension == ".url")
                    return File.ReadAllText(path).Contains("rungameid/" + SteamId) ? Find() : null;
                if (extension == ".lnk") path = Target(path);
                if (File.Exists(path)) path = Path.GetDirectoryName(path);
            }
            if (String.IsNullOrEmpty(path) || !Directory.Exists(path)) return null;
            string up = path;
            for (int i = 0; i < 3 && up != null; i++, up = Path.GetDirectoryName(up))
                if (IsGame(up)) return up;
            foreach (string child in Directory.GetDirectories(path))
                if (IsGame(child)) return child;
        }
        catch (ArgumentException) {}
        catch (IOException) {}
        catch (UnauthorizedAccessException) {}
        catch (NotSupportedException) {}
        return null;
    }

    // Steam first, then GOG, then the usual places on every fixed drive.
    internal static string Find()
    {
        foreach (string library in SteamLibraries())
        {
            string folder = Path.Combine(library, @"steamapps\common\" + Folder);
            if (IsGame(folder)) return folder;
        }
        foreach (string folder in GogGames())
            if (IsGame(folder)) return folder;
        foreach (string folder in CommonPlaces())
            if (IsGame(folder)) return folder;
        return null;
    }

    private static string Setting(RegistryKey root, string key, string name)
    {
        try
        {
            using (RegistryKey found = root.OpenSubKey(key))
                return found == null ? null : found.GetValue(name) as string;
        }
        catch (IOException) { return null; }
        catch (System.Security.SecurityException) { return null; }
        catch (UnauthorizedAccessException) { return null; }
    }

    private static void Add(List<string> list, string path)
    {
        if (String.IsNullOrEmpty(path)) return;
        try
        {
            path = Path.GetFullPath(path);
            if (!list.Exists(delegate(string other) { return String.Equals(other, path, StringComparison.OrdinalIgnoreCase); }))
                list.Add(path);
        }
        catch (ArgumentException) {}
        catch (NotSupportedException) {}
        catch (IOException) {}
    }

    private static List<string> SteamLibraries()
    {
        var roots = new List<string>();
        // Steam stores its own path in lower case, so ask the properly written ones first.
        Add(roots, Setting(Registry.LocalMachine, @"SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"));
        Add(roots, Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFilesX86), "Steam"));
        Add(roots, Setting(Registry.CurrentUser, @"Software\Valve\Steam", "SteamPath"));
        foreach (string root in roots.ToArray())
        {
            try
            {
                string list = Path.Combine(root, @"steamapps\libraryfolders.vdf");
                if (!File.Exists(list)) continue;
                foreach (Match m in Regex.Matches(File.ReadAllText(list), "\"path\"\\s+\"([^\"]+)\""))
                    Add(roots, m.Groups[1].Value.Replace(@"\\", @"\"));
            }
            catch (IOException) {}
            catch (UnauthorizedAccessException) {}
        }
        return roots;
    }

    private static List<string> GogGames()
    {
        var found = new List<string>();
        foreach (string key in new [] {@"SOFTWARE\WOW6432Node\GOG.com\Games", @"SOFTWARE\GOG.com\Games"})
        {
            try
            {
                using (RegistryKey games = Registry.LocalMachine.OpenSubKey(key))
                {
                    if (games == null) continue;
                    foreach (string id in games.GetSubKeyNames())
                        Add(found, Setting(Registry.LocalMachine, key + @"\" + id, "path"));
                }
            }
            catch (IOException) {}
            catch (System.Security.SecurityException) {}
            catch (UnauthorizedAccessException) {}
        }
        return found;
    }

    private static List<string> CommonPlaces()
    {
        var found = new List<string>();
        foreach (DriveInfo drive in DriveInfo.GetDrives())
        {
            if (drive.DriveType != DriveType.Fixed) continue;
            string top = drive.RootDirectory.FullName;
            Add(found, Path.Combine(top, @"SteamLibrary\steamapps\common\" + Folder));
            foreach (string shelf in new [] {"GOG Games", "Games", @"Program Files (x86)\GOG Galaxy\Games",
                                             @"Program Files (x86)\Activision", @"Program Files\Activision"})
            {
                try
                {
                    string parent = Path.Combine(top, shelf);
                    if (!Directory.Exists(parent)) continue;
                    foreach (string child in Directory.GetDirectories(parent, "*Redemption*"))
                        Add(found, child);
                }
                catch (IOException) {}
                catch (UnauthorizedAccessException) {}
            }
        }
        return found;
    }

    private static object Item(string link)
    {
        Type type = Type.GetTypeFromProgID("WScript.Shell");
        object shell = Activator.CreateInstance(type);
        return type.InvokeMember("CreateShortcut", BindingFlags.InvokeMethod, null, shell, new object[] {link});
    }

    private static string Target(string link)
    {
        try
        {
            object item = Item(link);
            return item.GetType().InvokeMember("TargetPath", BindingFlags.GetProperty, null, item, null) as string;
        }
        catch (Exception) { return null; }
    }

    internal static void Shortcut(string link, string target)
    {
        object item = Item(link);
        Type kind = item.GetType();
        kind.InvokeMember("TargetPath", BindingFlags.SetProperty, null, item, new object[] {target});
        kind.InvokeMember("WorkingDirectory", BindingFlags.SetProperty, null, item,
                          new object[] {Path.GetDirectoryName(target)});
        kind.InvokeMember("Description", BindingFlags.SetProperty, null, item,
                          new object[] {"Redemption Gate, the turn-based chronicle"});
        kind.InvokeMember("Save", BindingFlags.InvokeMethod, null, item, null);
    }

    // Keep a copy in the player's profile, so the download can be thrown away,
    // and point the desktop and the Start menu at it.
    internal static void Install(string home)
    {
        string running = Path.GetFullPath(Application.ExecutablePath);
        string copy = Path.Combine(home, "Redemption Gate.exe");
        var source = new FileInfo(running);
        var kept = new FileInfo(copy);
        // The launcher is large: copy it once per version, not on every start.
        if (!kept.Exists || kept.Length != source.Length || kept.LastWriteTimeUtc != source.LastWriteTimeUtc)
            File.Copy(running, copy, true);
        foreach (var place in new [] {Environment.SpecialFolder.DesktopDirectory, Environment.SpecialFolder.Programs})
        {
            string folder = Environment.GetFolderPath(place);
            if (folder.Length != 0) Shortcut(Path.Combine(folder, "Redemption Gate.lnk"), copy);
        }
    }
}
