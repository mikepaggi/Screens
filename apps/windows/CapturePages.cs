using System.Text.Json;
using System.Text.Json.Nodes;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.Web.WebView2.Core;

namespace Screens;

public partial class MainWindow {
    void CapturePages(object sender, RoutedEventArgs e) => RunAction(async () => {
        var plan = await SessionAsync(new { cmd = "capture_script" });
        var address = new TextBox { Header = "Page address", PlaceholderText = "http://localhost:3000" };
        var go = new Button { Content = "Go" };
        var widths = new CheckBox { Content = "Include all breakpoints" };
        var dark = new CheckBox { Content = "Include dark colors" };
        var message = Note("Visible page content, including personal data, will go into the project and may go into Git.");
        AutomationProperties.SetLiveSetting(message, Microsoft.UI.Xaml.Automation.Peers.AutomationLiveSetting.Polite);
        AnnounceChanges(message);
        var browser = new WebView2 { Height = Math.Max(160, Content.XamlRoot.Size.Height * .32) };
        AutomationProperties.SetName(browser, "Page to capture");
        var capture = new Button { Content = "Capture", IsEnabled = false };
        var dialog = new ContentDialog {
            XamlRoot = Content.XamlRoot, Title = "Capture pages", CloseButtonText = "Close",
            Content = new ScrollViewer { Content = Panel(address, go, widths, dark, message, capture, browser) },
        };
        try {
            // Keep browsing data out of the install folder, including on portable drives.
            var profile = System.IO.Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Screens", "WebView2");
            var environment = await CoreWebView2Environment.CreateWithOptionsAsync("", profile, new CoreWebView2EnvironmentOptions());
            await browser.EnsureCoreWebView2Async(environment);
            var web = browser.CoreWebView2;
            int navigation = 0;
            bool capturing = false;
            web.NavigationStarting += (_, args) => {
                if (!WebAddress(args.Uri)) { args.Cancel = true; return; }
                navigation++;
                capture.IsEnabled = false;
            };
            web.NavigationCompleted += (_, args) => {
                address.Text = web.Source;
                capture.IsEnabled = !capturing && args.IsSuccess && WebAddress(web.Source);
                if (!args.IsSuccess) message.Text = $"Navigation failed ({args.WebErrorStatus}).";
            };
            web.NewWindowRequested += (_, args) => args.Handled = true;
            go.Click += (_, _) => {
                if (WebAddress(address.Text.Trim())) web.Navigate(address.Text.Trim());
                else message.Text = "Enter a full HTTP or HTTPS address.";
            };
            JsonArray captures = new();
            string url = "";
            bool ready = false;
            capture.Click += async (_, _) => {
                capturing = true;
                capture.IsEnabled = go.IsEnabled = widths.IsEnabled = dark.IsEnabled = false;
                try {
                    int start = navigation;
                    var source = new Uri(web.Source);
                    url = source.GetLeftPart(UriPartial.Path);
                    captures.Clear();
                    message.Text = "Reading the page…";
                    foreach (var size in plan["sizes"]!.AsArray()) {
                        captures.Add(await ReadPageAsync(web, plan["script"]!.ToString(), size!, false));
                        if (widths.IsChecked != true) break;
                    }
                    if (dark.IsChecked == true)
                        captures.Add(await ReadPageAsync(web, plan["script"]!.ToString(), plan["size"]!, true));
                    if (navigation != start || source.AbsoluteUri != web.Source)
                        throw new InvalidOperationException("The page changed. Capture it again.");
                    ready = true;
                    dialog.Hide();
                } catch (Exception error) {
                    message.Text = error.Message;
                    capturing = false;
                    go.IsEnabled = widths.IsEnabled = dark.IsEnabled = true;
                    capture.IsEnabled = WebAddress(address.Text);
                }
            };
            await dialog.ShowAsync();
            if (!ready || closed) return;
            var found = await RemoteAsync(core!.Root, new { cmd = "captured_page", url });
            if (!await ConfirmAsync("Import page", Note($"{url}\n{captures.Count} views. Visible personal data may be saved in Git."), "Add screen")) return;
            var added = await WriteAsync(new { cmd = "import_capture", captures, page = found["page"] });
            if (added != null) {
                var report = added["report"]!;
                var summary = Panel(Note($"Imported {added["name"]} · {report["layers"]} layers · {report["linked"]} token links"));
                foreach (var loss in report["lost"]!.AsArray()) summary.Children.Add(Note($"{loss!["text"]} ({loss["count"]})"));
                await ConfirmAsync("Page added", summary);
            }
        } finally {
            browser.Close();
        }
    });

    static bool WebAddress(string address) => Uri.TryCreate(address, UriKind.Absolute, out var uri)
        && uri.Scheme is "http" or "https" && uri.UserInfo.Length == 0;

    // Run the core's async reader in a separate JavaScript world in the top frame.
    static async Task<JsonNode> ReadPageAsync(CoreWebView2 web, string script, JsonNode size, bool dark) {
        async Task<JsonNode> Send(string method, object args) =>
            JsonNode.Parse(await web.CallDevToolsProtocolMethodAsync(method, JsonSerializer.Serialize(args)))!;
        int width = (int)size["width"]!.GetValue<double>(), height = (int)size["height"]!.GetValue<double>();
        await Send("Emulation.setDeviceMetricsOverride", new { width, height, mobile = false, deviceScaleFactor = 1 });
        var value = dark ? "dark" : "light";
        await Send("Emulation.setEmulatedMedia", new { features = new[] { new { name = "prefers-color-scheme", value } } });
        var tree = await Send("Page.getFrameTree", new { });
        var world = await Send("Page.createIsolatedWorld", new { frameId = tree["frameTree"]!["frame"]!["id"], worldName = "Screens" });
        var result = await Send("Runtime.evaluate", new {
            contextId = world["executionContextId"], awaitPromise = true, returnByValue = true,
            expression = "(async () => { await new Promise(resolve => setTimeout(resolve, 200));" +
                $"if (innerWidth !== {width} || !matchMedia('(prefers-color-scheme: {value})').matches) throw Error();" +
                script + "\n})()",
        }).WaitAsync(TimeSpan.FromSeconds(45));
        if (result["result"]?["value"] is not JsonNode text || JsonNode.Parse(text.ToString()) is not JsonObject page)
            throw new InvalidOperationException($"Could not read the page at {width} × {height}.");
        page["dark"] = dark;
        if (dark) page["images"] = new JsonObject();
        return page;
    }
}
