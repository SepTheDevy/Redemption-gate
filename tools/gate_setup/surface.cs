// Load only the embedded desktop and its pinned WebView2 bindings.
// Keep all WebView2 types out of the fallback window's signatures and fields.
using System;
using System.Drawing;
using System.IO;
using System.IO.Compression;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows.Forms;
using Microsoft.Web.WebView2.Core;
using Microsoft.Web.WebView2.WinForms;

internal static class Front
{
    internal static readonly string Origin = "https://gate-" + GateBuild.Front.Substring(0, 16) + ".invalid";
    internal static bool Trusted(string source)
    {
        return source == Origin + "/index.html" ||
            (source != null && source.StartsWith(Origin + "/index.html#", StringComparison.Ordinal));
    }

    internal static bool External(string url)
    {
        Uri uri;
        if (!Uri.TryCreate(url, UriKind.Absolute, out uri) || uri.Scheme != "https" ||
            !uri.IsDefaultPort || uri.UserInfo.Length != 0) return false;
        string path = uri.AbsolutePath.TrimEnd('/') + "/";
        return (uri.Host == "github.com" &&
            (path.StartsWith("/SepTheDevy/Redemption-gate/", StringComparison.Ordinal) ||
             path.StartsWith("/Vampire-The-Masquerade/VTM-Redemption/", StringComparison.Ordinal))) ||
            (uri.Host == "septhedevy.github.io" && path.StartsWith("/Redemption-gate/", StringComparison.Ordinal));
    }

    internal static string Prepare(string home)
    {
        string folder = Path.Combine(home, "Interface", GateBuild.Front.Substring(0, 16));
        if (!Gate.Intact(folder, "Gate.FrontFiles"))
        {
            string temp = folder + "-" + Guid.NewGuid().ToString("N");
            Directory.CreateDirectory(temp);
            try
            {
                using (var stream = typeof(Front).Assembly.GetManifestResourceStream("Gate.Front"))
                using (var zip = new ZipArchive(stream, ZipArchiveMode.Read))
                {
                    foreach (var member in zip.Entries)
                    {
                        string path = Path.GetFullPath(Path.Combine(temp, member.FullName));
                        if (!path.StartsWith(temp + "\\", StringComparison.OrdinalIgnoreCase))
                            throw new InvalidDataException("Invalid interface file.");
                        Directory.CreateDirectory(Path.GetDirectoryName(path));
                        using (var source = member.Open())
                        using (var output = new FileStream(path, FileMode.CreateNew, FileAccess.Write))
                            source.CopyTo(output);
                    }
                }
                if (!Gate.Intact(temp, "Gate.FrontFiles"))
                    throw new InvalidDataException("The embedded interface failed verification.");
                if (Directory.Exists(folder)) Directory.Move(folder, folder + ".old-" + Guid.NewGuid().ToString("N"));
                Directory.Move(temp, folder);
            }
            finally
            {
                if (Directory.Exists(temp)) Directory.Delete(temp, true);
            }
        }
        AppDomain.CurrentDomain.AssemblyResolve += delegate(object sender, ResolveEventArgs e) {
            var name = new AssemblyName(e.Name).Name;
            if (name != "Microsoft.Web.WebView2.Core" && name != "Microsoft.Web.WebView2.WinForms") return null;
            return Assembly.LoadFrom(Path.Combine(folder, "sdk", name + ".dll"));
        };
        return folder;
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    internal static async Task Start(Launcher window, string folder, string home)
    {
        CoreWebView2Environment.SetLoaderDllFolderPath(Path.Combine(folder, "sdk"));
        var env = await CoreWebView2Environment.CreateAsync(null, Path.Combine(home, "WebView2"));
        if (!window.Loading) return;
        var view = new WebView2 { Name = "Front", Dock = DockStyle.Fill,
            DefaultBackgroundColor = Color.FromArgb(10, 9, 15) };
        window.Controls.Add(view);
        view.BringToFront();
        await view.EnsureCoreWebView2Async(env);
        if (!window.Loading) { view.Dispose(); return; }
        var web = view.CoreWebView2;
        web.Settings.AreHostObjectsAllowed = false;
        web.Settings.AreDevToolsEnabled = false;
        web.Settings.AreDefaultContextMenusEnabled = false;
        web.Settings.AreDefaultScriptDialogsEnabled = false;
        web.Settings.AreBrowserAcceleratorKeysEnabled = false;
        web.Settings.IsStatusBarEnabled = false;
        web.Settings.IsZoomControlEnabled = false;
        web.Settings.IsBuiltInErrorPageEnabled = false;
        web.Settings.IsPasswordAutosaveEnabled = false;
        web.Settings.IsGeneralAutofillEnabled = false;
        web.SetVirtualHostNameToFolderMapping(new Uri(Origin).Host, Path.Combine(folder, "site"),
            CoreWebView2HostResourceAccessKind.Deny);
        web.NavigationStarting += delegate(object sender, CoreWebView2NavigationStartingEventArgs e) {
            e.Cancel = !Trusted(e.Uri);
        };
        web.FrameNavigationStarting += delegate(object sender, CoreWebView2NavigationStartingEventArgs e) {
            e.Cancel = true;
        };
        web.NewWindowRequested += delegate(object sender, CoreWebView2NewWindowRequestedEventArgs e) {
            e.Handled = true;
            if (Trusted(web.Source) && e.IsUserInitiated && External(e.Uri)) window.OpenPath(e.Uri);
        };
        web.DownloadStarting += delegate(object sender, CoreWebView2DownloadStartingEventArgs e) { e.Cancel = true; };
        web.PermissionRequested += delegate(object sender, CoreWebView2PermissionRequestedEventArgs e) {
            e.State = CoreWebView2PermissionState.Deny;
        };
        web.ProcessFailed += delegate(object sender, CoreWebView2ProcessFailedEventArgs e) {
            if (e.ProcessFailedKind == CoreWebView2ProcessFailedKind.BrowserProcessExited ||
                e.ProcessFailedKind == CoreWebView2ProcessFailedKind.RenderProcessExited)
                window.Fallback(new IOException("The graphics process stopped."));
        };
        web.NavigationCompleted += delegate(object sender, CoreWebView2NavigationCompletedEventArgs e) {
            if (!e.IsSuccess) window.Fallback(new IOException("Could not display the launcher."));
        };
        web.WebMessageReceived += delegate(object sender, CoreWebView2WebMessageReceivedEventArgs e) {
            if (!Trusted(e.Source) || !Trusted(web.Source)) return;
            string command;
            try { command = e.TryGetWebMessageAsString(); }
            catch (ArgumentException) { return; }
            if (command == "drop")
            {
                foreach (var item in e.AdditionalObjects)
                {
                    var file = item as CoreWebView2File;
                    if (file != null) window.Dropped(file.Path);
                }
            }
            else window.Command(command);
        };
        var serializer = new JavaScriptSerializer();
        window.Send = delegate(object state) {
            if (!view.IsDisposed && Trusted(web.Source))
                web.PostWebMessageAsJson(serializer.Serialize(state));
        };
        web.Navigate(Origin + "/index.html");
    }
}
