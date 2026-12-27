// Updates are opt-in. The renderer never chooses the host, version, path or executable.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Net;
using System.Net.Http;
using System.Reflection;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;
using System.Web.Script.Serialization;

internal sealed class Update
{
    internal const string Repository = "https://github.com/SepTheDevy/Redemption-gate";
    const string Latest = "https://api.github.com/repos/SepTheDevy/Redemption-gate/releases/latest";
    const string Launcher = "Redemption Gate.exe";
    const string Engine = "RedemptionGate.exe";
    const long Limit = 512L * 1024 * 1024;
    internal readonly string Number, Notes, Address, Digest;
    internal readonly long Size;

    class Release
    {
        public string tag_name { get; set; }
        public string body { get; set; }
        public bool? draft { get; set; }
        public bool? prerelease { get; set; }
        public string published_at { get; set; }
        public Asset[] assets { get; set; }
    }

    class Asset
    {
        public string name { get; set; }
        public string browser_download_url { get; set; }
        public string state { get; set; }
        public long size { get; set; }
        public string digest { get; set; }
    }

    Update(string number, string notes, Asset asset)
    {
        Number = number;
        Notes = notes ?? "";
        Address = asset.browser_download_url;
        Digest = asset.digest.Substring(7).ToLowerInvariant();
        Size = asset.size;
    }

    internal static Update Read(string json, string current)
    {
        var release = new JavaScriptSerializer { RecursionLimit = 16, MaxJsonLength = 1024 * 1024 }
            .Deserialize<Release>(json);
        if (release == null || release.draft != false || release.prerelease != false ||
            String.IsNullOrWhiteSpace(release.published_at) ||
            !Regex.IsMatch(release.tag_name ?? "", @"\Av(?:0|[1-9][0-9]{0,8})(?:\.(?:0|[1-9][0-9]{0,8})){2}\z"))
            throw new InvalidDataException("No stable Redemption Gate release was found.");
        string number = release.tag_name.Substring(1);
        if (new Version(number) <= new Version(current)) return null;
        string file = "Redemption-Gate-" + number + "-Windows-x64.zip";
        string address = Repository + "/releases/download/v" + number + "/" + file;
        Asset found = null;
        foreach (var asset in release.assets ?? new Asset[0])
        {
            if (asset == null || asset.name != file) continue;
            if (found != null || asset.state != "uploaded" || asset.browser_download_url != address ||
                asset.size <= 0 || asset.size > Limit ||
                !Regex.IsMatch(asset.digest ?? "", @"\Asha256:[0-9a-fA-F]{64}\z"))
                throw new InvalidDataException("GitHub could not confirm the Windows package and its checksum.");
            found = asset;
        }
        if (found == null) throw new InvalidDataException("The Windows download is not ready yet.");
        return new Update(number, release.body, found);
    }

    internal static bool AllowedRedirect(Uri uri)
    {
        return uri != null && uri.IsAbsoluteUri && uri.Scheme == "https" && uri.IsDefaultPort &&
            uri.UserInfo.Length == 0 && (uri.Host == "release-assets.githubusercontent.com" ||
                uri.Host == "objects.githubusercontent.com" || uri.Host == "github.com");
    }

    static async Task Receive(string url, Stream output, long size, Action<int> progress, CancellationToken token)
    {
        // The build targets .NET Framework 4.8 so Windows negotiates TLS with GitHub.
        using (var client = new HttpClient(new HttpClientHandler { AllowAutoRedirect = false, UseCookies = false }))
        using (var timeout = CancellationTokenSource.CreateLinkedTokenSource(token))
        {
            client.DefaultRequestHeaders.UserAgent.ParseAdd("Redemption-Gate/" + GateBuild.Version);
            client.Timeout = Timeout.InfiniteTimeSpan;
            var uri = new Uri(url);
            // The release endpoint never needs a redirect. GitHub serves assets from its CDN.
            for (int hop = 0; hop <= 3; hop++)
            {
                timeout.CancelAfter(size == 0 ? 10000 : 45000);
                using (var response = await client.GetAsync(uri, HttpCompletionOption.ResponseHeadersRead, timeout.Token))
                {
                    if ((int)response.StatusCode >= 300 && (int)response.StatusCode < 400 &&
                        size != 0 && AllowedRedirect(response.Headers.Location))
                    {
                        uri = response.Headers.Location;
                        continue;
                    }
                    if (response.StatusCode != HttpStatusCode.OK)
                        throw new IOException("GitHub returned " + (int)response.StatusCode + ". Try again later.");
                    long limit = size == 0 ? 1024L * 1024 : size;
                    if (response.Content.Headers.ContentLength > limit)
                        throw new InvalidDataException("Unexpected download size.");
                    using (var source = await response.Content.ReadAsStreamAsync())
                    using (timeout.Token.Register(source.Dispose))
                    {
                        var buffer = new byte[81920];
                        long total = 0;
                        int n, last = -1;
                        while ((n = await source.ReadAsync(buffer, 0, buffer.Length, timeout.Token)) > 0)
                        {
                            total += n;
                            if (total > limit) throw new InvalidDataException("Unexpected download size.");
                            output.Write(buffer, 0, n);
                            if (size == 0) continue;
                            timeout.CancelAfter(45000);
                            int percent = (int)(100 * total / size);
                            if (percent != last) progress(last = percent);
                        }
                        timeout.Token.ThrowIfCancellationRequested();
                        if (size != 0 && total != size)
                            throw new EndOfStreamException("The download stopped early. Please try again.");
                        return;
                    }
                }
            }
            throw new IOException("The GitHub download could not be reached.");
        }
    }

    internal static async Task<Update> Check(CancellationToken token)
    {
        using (var response = new MemoryStream())
        {
            await Receive(Latest, response, 0, null, token);
            return Read(Encoding.UTF8.GetString(response.ToArray()), GateBuild.Version);
        }
    }

    static void ExtractOne(Stream input, string name, string output)
    {
        using (var archive = new ZipArchive(input, ZipArchiveMode.Read, true))
        {
            ZipArchiveEntry match = null;
            foreach (var entry in archive.Entries)
            {
                if (entry.FullName != name) continue;
                if (match != null || entry.Length <= 0 || entry.Length > Limit)
                    throw new InvalidDataException("Invalid package contents.");
                match = entry;
            }
            if (match == null) throw new InvalidDataException("The package is missing " + name + ".");
            // Extract only this exact member to a path chosen here, never a path from the archive.
            using (var file = new FileStream(output, FileMode.CreateNew, FileAccess.Write))
            using (var source = match.Open())
            {
                byte[] buffer = new byte[81920];
                int n;
                while ((n = source.Read(buffer, 0, buffer.Length)) > 0)
                {
                    if (file.Position + n > match.Length) throw new InvalidDataException("Invalid expanded size.");
                    file.Write(buffer, 0, n);
                }
                if (file.Position != match.Length) throw new InvalidDataException("Incomplete package.");
                file.Flush(true);
            }
        }
    }

    internal void Stage(Stream archive, string directory, bool local)
    {
        archive.Position = 0;
        if (archive.Length != Size || Gate.Sha(archive) != Digest)
            throw new InvalidDataException("SHA-256 verification failed. The download was discarded.");
        archive.Position = 0;
        string next = Path.Combine(directory, Launcher);
        ExtractOne(archive, Launcher, next);
        var info = FileVersionInfo.GetVersionInfo(next);
        if (info.ProductName != "Redemption Gate" || info.ProductVersion != Number)
            throw new InvalidDataException("The launcher does not match the release version.");
        if (!local) return;
        // The local Play button uses the engine beside Data. Read only the new engine from
        // the authenticated single-file installer. Never run setup in the local profile.
        var package = Assembly.Load(File.ReadAllBytes(next));
        using (var payload = package.GetManifestResourceStream("Gate.Payload"))
        {
            if (payload == null) throw new InvalidDataException("Missing game engine.");
            ExtractOne(payload, Engine, Path.Combine(directory, Engine));
        }
    }

    // Only the two programs are eligible for replacement. Each move stays on the same
    // volume. Windows can rename a running image even though it cannot overwrite it.
    internal static void Commit(string directory, string executable, string localEngine, Action restart)
    {
        var undo = new Stack<Action>();
        try
        {
            if (localEngine != null)
            {
                using (File.Open(localEngine, FileMode.Open, FileAccess.Read, FileShare.None)) {}
                Replace(directory, Engine, localEngine, undo);
            }
            Replace(directory, Launcher, executable, undo);
            restart();
        }
        catch (Exception failure)
        {
            // Still try to restore the other program if Windows holds one file open.
            var problems = new List<Exception> { failure };
            while (undo.Count > 0)
            {
                try { undo.Pop()(); }
                catch (Exception ex) { problems.Add(ex); }
            }
            if (problems.Count > 1)
                throw new AggregateException("Recovery files are in " + directory, problems);
            throw;
        }
    }

    static void Replace(string directory, string name, string target, Stack<Action> undo)
    {
        string staged = Path.Combine(directory, name);
        string previous = target + ".gate-previous";
        string older = staged + ".older";
        if (!File.Exists(staged) || (File.GetAttributes(target) & FileAttributes.ReparsePoint) != 0)
            throw new IOException("Cannot safely replace " + name + ".");
        if (File.Exists(previous))
        {
            File.Move(previous, older);
            undo.Push(delegate { File.Move(older, previous); });
        }
        File.Move(target, previous);
        undo.Push(delegate { File.Move(previous, target); });
        File.Move(staged, target);
        undo.Push(delegate { File.Move(target, staged); });
    }

    internal async Task Install(Gate gate, Action<string, int> report, CancellationToken token)
    {
        string directory = Path.Combine(Gate.Here, ".gate-update-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(directory);
        bool preserve = false;
        try
        {
            string file = Path.Combine(directory, "release.zip");
            using (var zip = new FileStream(file, FileMode.CreateNew, FileAccess.ReadWrite, FileShare.None))
            {
                await Receive(Address, zip, Size, n => report("Downloading " + Number + " from GitHub", n), token);
                report("Verifying SHA-256 and the Windows package", -1);
                Stage(zip, directory, gate.Local);
            }
            token.ThrowIfCancellationRequested();
            report("Installing " + Number + " and reopening the launcher", -2);
            string exe = Path.GetFullPath(System.Windows.Forms.Application.ExecutablePath);
            // The new single-file release needs to know which profile the local build uses.
            string marker = Path.Combine(Gate.Here, "Gate.local");
            if (gate.Local && !File.Exists(marker))
                using (File.Open(marker, FileMode.CreateNew, FileAccess.Write, FileShare.None)) {}
            Commit(directory, exe, gate.Local ? Path.Combine(gate.Campaign, Engine) : null, delegate {
                using (var process = Process.Start(new ProcessStartInfo(exe, "--after-update") {
                    WorkingDirectory = Gate.Here, UseShellExecute = false }))
                    if (process == null) throw new IOException("Could not reopen the launcher.");
            });
        }
        catch (AggregateException)
        {
            preserve = true;
            throw;
        }
        finally
        {
            try { if (!preserve) Directory.Delete(directory, true); }
            catch (IOException) {}
            catch (UnauthorizedAccessException) {}
        }
    }
}
