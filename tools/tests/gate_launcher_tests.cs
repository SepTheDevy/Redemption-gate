// An isolated fake release, built by test_gate_launcher.py and never shipped.
using System;
using System.IO;
using System.IO.Compression;
using System.Reflection;
using System.Web.Script.Serialization;
using System.Windows.Forms;

[assembly: AssemblyProduct("Redemption Gate")]
[assembly: AssemblyInformationalVersion("1.10.0")]
[assembly: System.Runtime.Versioning.TargetFramework(".NETFramework,Version=v4.8")]

internal static class GateBuild
{
    internal const string Version = "1.9.9", Hash = "0123456789abcdef";
}

internal sealed class Launcher : Form
{
    internal Launcher(Gate gate, bool basic) { throw new Exception("Unexpected GUI"); }
}

internal static class GateTests
{
    const string Name = "Redemption Gate.exe";
    const string Engine = "RedemptionGate.exe";
    const string FileName = "Redemption-Gate-1.10.0-Windows-x64.zip";

    static void Check(bool value, string what)
    {
        if (!value) throw new Exception(what);
    }

    static void Reject<T>(Action action) where T : Exception
    {
        try { action(); }
        catch (T) { return; }
        throw new Exception("Expected " + typeof(T));
    }

    static string Release(Stream archive, bool duplicate)
    {
        archive.Position = 0;
        var asset = new {
            name = FileName, state = "uploaded", size = archive.Length,
            digest = "sha256:" + Gate.Sha(archive),
            browser_download_url = Update.Repository + "/releases/download/v1.10.0/" + FileName
        };
        return new JavaScriptSerializer().Serialize(new {
            draft = false, prerelease = false, tag_name = "v1.10.0", published_at = "2026-01-03T00:00:00Z",
            body = "<b>text</b>", assets = duplicate ? new[] { asset, asset } : new[] { asset }
        });
    }

    static MemoryStream Archive(params string[] names)
    {
        var stream = new MemoryStream();
        using (var zip = new ZipArchive(stream, ZipArchiveMode.Create, true))
        {
            foreach (string name in names)
            using (var output = zip.CreateEntry(name).Open())
            using (var input = File.OpenRead(Application.ExecutablePath))
                input.CopyTo(output);
        }
        return stream;
    }

    static void Metadata(string valid)
    {
        var offer = Update.Read(valid, GateBuild.Version);
        Check(offer.Number == "1.10.0" && offer.Notes == "<b>text</b>", "Version order or changelog");
        Check(Update.Read(valid, "1.10.0") == null, "Reinstall");
        Check(Update.Read(valid, "1.11.0") == null, "Downgrade");
        foreach (var invalid in new[] {
            valid.Replace("\"draft\":false", "\"draft\":true"),
            valid.Replace("\"prerelease\":false", "\"prerelease\":true"),
            valid.Replace("\"draft\":false,", ""),
            valid.Replace("2026-01-03T00:00:00Z", ""),
            valid.Replace("v1.10.0", "v1.10.0-beta"),
            valid.Replace("Windows-x64", "Windows-x86"),
            valid.Replace("uploaded", "open"),
            valid.Replace("sha256:", "sha256:a"),
            valid.Replace(Update.Repository, "https://example.com"),
            valid.Replace("\"size\":", "\"size\":900000")
        }) Reject<InvalidDataException>(() => Update.Read(invalid, GateBuild.Version));
        foreach (var url in new[] {
            "http://github.com/download", "https://github.com.example.com/download",
            "https://user@github.com/download", "https://github.com:123/download", "/file.zip"
        }) Check(!Update.AllowedRedirect(new Uri(url, UriKind.RelativeOrAbsolute)), "Bad redirect " + url);
        Check(Update.AllowedRedirect(new Uri("https://release-assets.githubusercontent.com/download")), "GitHub CDN");
    }

    static void Swap(string stage)
    {
        string exe = Path.GetFullPath(Application.ExecutablePath);
        string previous = exe + ".gate-previous";
        File.WriteAllText(Engine, "old engine");
        File.WriteAllText(previous, "backup");
        File.WriteAllText(Engine + ".gate-previous", "older engine");
        Directory.CreateDirectory("PragueSaves");
        File.WriteAllText("PragueSaves/test.json", "save");
        using (File.OpenRead(Engine))
            Reject<IOException>(() => Update.Commit(stage, exe, Engine, delegate {}));
        Check(File.ReadAllText(Engine) == "old engine", "Locked engine");
        Reject<InvalidOperationException>(() => Update.Commit(stage, exe, Engine, delegate {
            throw new InvalidOperationException("Failed to restart");
        }));
        Check(File.ReadAllText(Engine) == "old engine" && File.ReadAllText(previous) == "backup",
              "Rollback did not restore the old release");
        Check(File.ReadAllText(Engine + ".gate-previous") == "older engine", "Lost the previous engine");
        bool started = false;
        Update.Commit(stage, exe, Engine, delegate { started = true; });
        Check(started && File.ReadAllText(Engine) == "new engine", "Restart");
        Check(File.ReadAllText(Engine + ".gate-previous") == "old engine", "Backup");
        Check(File.ReadAllText("PragueSaves/test.json") == "save", "Save changed");
    }

    static int Main()
    {
        string stage = Directory.CreateDirectory("Staging folder").FullName;
        foreach (var names in new[] { new[] { "../" + Name }, new[] { Name, Name } })
        using (var wrong = Archive(names))
        {
            var offer = Update.Read(Release(wrong, false), GateBuild.Version);
            Reject<InvalidDataException>(() => offer.Stage(wrong, stage, true));
        }
        using (var file = Archive("../never", Name))
        {
            string valid = Release(file, false);
            Metadata(valid);
            Reject<InvalidDataException>(() => Update.Read(Release(file, true), GateBuild.Version));
            var offer = Update.Read(valid, GateBuild.Version);
            var modified = new MemoryStream(file.ToArray());
            modified.WriteByte(0);
            Reject<InvalidDataException>(() => offer.Stage(modified, stage, true));
            Check(Directory.GetFiles(stage).Length == 0, "Extracted before verification");
            var mismatched = Update.Read(valid.Replace("1.10.0", "1.11.0"), GateBuild.Version);
            Reject<InvalidDataException>(() => mismatched.Stage(file, stage, false));
            File.Delete(Path.Combine(stage, Name));
            offer.Stage(file, stage, false);
            Check(!File.Exists(Path.Combine(stage, Engine)), "Public install must leave local engine alone");
            File.Delete(Path.Combine(stage, Name));
            offer.Stage(file, stage, true);
            Check(!File.Exists("never"), "Extracted an unexpected file");
            Swap(stage);
        }
        return 0;
    }
}
