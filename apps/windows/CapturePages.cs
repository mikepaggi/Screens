using System.Text.Json;
using System.Text.Json.Nodes;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.Web.WebView2.Core;

namespace Screens;

public partial class MainWindow {
    void CapturePages(object sender, RoutedEventArgs e) => RunAction(async () => {
        var plan = await SessionAsync(new { cmd = "capture_script", popups = true });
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
        var discover = new Button { Content = "Discover app screens" };
        var choices = Panel();
        var batch = new Button { Content = "Capture selected" };
        var copy = new Button { Content = "Copy agent request" };
        var stop = new Button { Content = "Cancel batch", Visibility = Visibility.Collapsed };
        var done = new Button { Content = "Finish batch", Visibility = Visibility.Collapsed };
        var reportText = Note("");
        var selection = Panel(choices, copy, batch);
        selection.Visibility = Visibility.Collapsed;
        var pages = new ScrollViewer { Content = Panel(address, go, widths, dark,
            Note($"Destination · {core!.Root} · Imported. Visible personal data may be saved in Git."),
            discover, selection, message, stop, reportText, done, capture, browser) };
        var host = new Grid { Children = { pages } };
        var dialog = new ContentDialog {
            XamlRoot = Content.XamlRoot, Title = "Capture pages", CloseButtonText = "Close",
            Content = host,
        };
        WebView2? popup = null;
        try {
            // Keep browsing data out of the install folder, including on portable drives.
            var profile = System.IO.Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Screens", "WebView2");
            var environment = await CoreWebView2Environment.CreateWithOptionsAsync("", profile, new CoreWebView2EnvironmentOptions());
            await browser.EnsureCoreWebView2Async(environment);
            var web = browser.CoreWebView2;
            await web.AddScriptToExecuteOnDocumentCreatedAsync(plan["watch"]!.ToString());
            int navigation = 0;
            CancellationTokenSource? running = null;
            // A stopped navigation can complete after the batch has reported
            // cancellation. Only the batch should report its own results.
            var batchNavigations = new HashSet<ulong>();
            bool capturing = false, ready = false;
            web.NavigationStarting += (_, args) => {
                if (!WebAddress(args.Uri)) { args.Cancel = true; return; }
                if (running != null) batchNavigations.Add(args.NavigationId);
                navigation++;
                capture.IsEnabled = false;
            };
            web.NavigationCompleted += (_, args) => {
                if (batchNavigations.Remove(args.NavigationId)) return;
                address.Text = web.Source;
                capture.IsEnabled = !capturing && args.IsSuccess && args.HttpStatusCode < 400 && WebAddress(web.Source);
                if (args.HttpStatusCode >= 400) message.Text = $"HTTP {args.HttpStatusCode}";
                if (!args.IsSuccess) message.Text = $"Navigation failed ({args.WebErrorStatus}).";
            };
            // Keep the opener alive so a sign-in site can post its result and close.
            // Only the original page can be captured.
            web.NewWindowRequested += async (_, args) => {
                args.Handled = true;
                if (capturing || popup != null || !args.IsUserInitiated || !WebAddress(args.Uri)) return;
                var child = new WebView2 { Height = browser.Height };
                AutomationProperties.SetName(child, "Sign-in page");
                var origin = Note(new Uri(args.Uri).GetLeftPart(UriPartial.Authority));
                var back = new Button { Content = "Return to page" };
                var pane = new ScrollViewer { Content = Panel(origin, child, back) };
                void ReturnToPage() {
                    if (popup != child) return;
                    popup = null;
                    host.Children.Remove(pane);
                    child.Close();
                    pages.Visibility = Visibility.Visible;
                    browser.Focus(FocusState.Programmatic);
                }
                var deferral = args.GetDeferral();
                popup = child;
                try {
                    pages.Visibility = Visibility.Collapsed;
                    host.Children.Add(pane);
                    back.Click += (_, _) => ReturnToPage();
                    await child.EnsureCoreWebView2Async(environment);
                    if (popup != child) return;
                    var signIn = child.CoreWebView2;
                    signIn.NavigationStarting += (_, request) => {
                        if (!WebAddress(request.Uri)) request.Cancel = true;
                    };
                    signIn.SourceChanged += (_, _) => {
                        if (WebAddress(signIn.Source)) origin.Text = new Uri(signIn.Source).GetLeftPart(UriPartial.Authority);
                    };
                    signIn.NewWindowRequested += (_, request) => request.Handled = true;
                    signIn.WindowCloseRequested += (_, _) => DispatcherQueue.TryEnqueue(ReturnToPage);
                    args.NewWindow = signIn;
                    child.Focus(FocusState.Programmatic);
                } catch (Exception error) {
                    if (popup == child) {
                        ReturnToPage();
                        message.Text = error.Message;
                    }
                } finally {
                    deferral.Complete();
                }
            };
            var rows = new List<(CheckBox Pick, JsonNode Page, bool Web)>();
            discover.Click += async (_, _) => {
                discover.IsEnabled = false;
                try {
                    var result = await RemoteAsync(core!.Root, new { cmd = "app_screens" });
                    rows.Clear();
                    choices.Children.Clear();
                    foreach (var app in result["apps"]!.AsArray())
                        foreach (var page in app!["screens"]!.AsArray()) {
                            if (page!["screen"] != null) continue;
                            var pick = new CheckBox { Content = $"{page["route"]} · {page["source"]}" };
                            rows.Add((pick, page, app["web"]?.GetValue<bool>() == true));
                            choices.Children.Add(pick);
                        }
                    selection.Visibility = rows.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
                    message.Text = $"{rows.Count} missing screens. Select pages and enter the running app address.";
                } catch (Exception error) { message.Text = error.Message; }
                finally { discover.IsEnabled = true; }
            };
            copy.Click += async (_, _) => {
                try {
                    var screens = rows.Where(r => r.Pick.IsChecked == true)
                        .Select(r => new { source = r.Page["source"], route = r.Page["route"] }).ToArray();
                    var request = await RemoteAsync(core!.Root, new { cmd = "import_request", screens });
                    var data = new Windows.ApplicationModel.DataTransfer.DataPackage();
                    data.SetText(request["text"]!.ToString());
                    Windows.ApplicationModel.DataTransfer.Clipboard.SetContent(data);
                    message.Text = $"Copied request for {screens.Length} screens.";
                } catch (Exception error) { message.Text = error.Message; }
            };
            dialog.Closing += (_, args) => {
                if (running == null) { args.Cancel = capturing && !ready; return; }
                args.Cancel = true;
                running.Cancel();
            };
            done.Click += (_, _) => dialog.Hide();
            stop.Click += (_, _) => running?.Cancel();
            batch.Click += async (_, _) => {
                var selected = rows.Where(r => r.Pick.IsChecked == true).ToArray();
                if (selected.Length == 0 || selected.Any(r => !r.Web) || !WebAddress(address.Text.Trim())) {
                    message.Text = "Select web pages and enter a full HTTP or HTTPS app address.";
                    return;
                }
                var origin = new Uri(address.Text.Trim());
                using var cancel = new CancellationTokenSource();
                foreach (var row in rows) row.Pick.IsEnabled = false;
                running = cancel;
                capturing = true;
                capture.IsEnabled = address.IsEnabled = go.IsEnabled = widths.IsEnabled = dark.IsEnabled =
                    batch.IsEnabled = copy.IsEnabled = discover.IsEnabled = browser.IsHitTestVisible = false;
                done.Visibility = Visibility.Collapsed;
                stop.Visibility = Visibility.Visible;
                stop.Focus(FocusState.Programmatic);
                reportText.Text = "";
                int imported = 0, index = 0;
                try {
                    foreach (var row in selected) {
                        cancel.Token.ThrowIfCancellationRequested();
                        string route = row.Page["route"]!.ToString();
                        message.Text = $"Capturing {++index} of {selected.Length} · {route}";
                        try {
                            if (route.Contains('[')) throw new CoreException("Open a specific page and capture it individually.");
                            var target = new UriBuilder(origin.Scheme, origin.Host, origin.Port, route).Uri;
                            await NavigateForCapture(web, target, cancel.Token);
                            if (!WebAddress(web.Source) || new Uri(web.Source).GetLeftPart(UriPartial.Authority) != target.GetLeftPart(UriPartial.Authority))
                                throw new CoreException("The app redirected to another site. Sign in and retry.");
                            int start = navigation;
                            var views = await ReadViews(web, plan, widths.IsChecked == true, dark.IsChecked == true, cancel.Token);
                            if (start != navigation || !WebAddress(web.Source)) throw new CoreException(PageChanged(web));
                            var actual = new Uri(web.Source);
                            if (actual.GetLeftPart(UriPartial.Authority) != target.GetLeftPart(UriPartial.Authority))
                                throw new CoreException("Redirected to a different site.");
                            var page = (await RemoteAsync(core!.Root, new { cmd = "captured_page", url = actual.GetLeftPart(UriPartial.Path) }))["page"];
                            if (page?["route"]?.ToString() != route || page["source"]?.ToString() != row.Page["source"]!.ToString())
                                throw new CoreException(PageChanged(web));
                            cancel.Token.ThrowIfCancellationRequested();
                            var added = await WriteAsync(new { cmd = "import_capture", captures = views, page }, inDialog: true);
                            if (added == null) {
                                reportText.Text += $"{route} · Project changed. Review the latest design before retrying.\n";
                                break;
                            }
                            row.Pick.IsChecked = false;
                            row.Pick.Tag = "imported";
                            imported++;
                            var report = added["report"]!;
                            reportText.Text += $"{route} → Imported / {added["name"]} · {views.Count} views · {report["layers"]} layers\n";
                            foreach (var loss in report["lost"]!.AsArray()) reportText.Text += $"{loss!["text"]} ({loss["count"]})\n";
                        } catch (Exception error) when (!cancel.IsCancellationRequested) {
                            reportText.Text += $"{route} failed · {error.Message}\n";
                        }
                    }
                } catch (Exception) when (cancel.IsCancellationRequested) { web.Stop(); }
                finally {
                    foreach (var row in rows) row.Pick.IsEnabled = row.Pick.Tag == null;
                    running = null;
                    capturing = false;
                    done.Visibility = Visibility.Visible;
                    stop.Visibility = Visibility.Collapsed;
                    address.Text = origin.GetLeftPart(UriPartial.Authority);
                    address.IsEnabled = go.IsEnabled = widths.IsEnabled = dark.IsEnabled =
                        batch.IsEnabled = copy.IsEnabled = discover.IsEnabled = browser.IsHitTestVisible = true;
                    message.Text = (cancel.IsCancellationRequested ? "Canceled. " : "") +
                        $"Imported {imported} of {selected.Length}. Retry checked pages with Capture selected. Undo once per page.";
                    batch.Focus(FocusState.Programmatic);
                }
            };
            go.Click += (_, _) => {
                if (WebAddress(address.Text.Trim())) web.Navigate(address.Text.Trim());
                else message.Text = "Enter a full HTTP or HTTPS address.";
            };
            JsonArray captures = new();
            string url = "";

            capture.Click += async (_, _) => {
                capturing = true;
                batch.IsEnabled = copy.IsEnabled = discover.IsEnabled = capture.IsEnabled = go.IsEnabled = widths.IsEnabled = dark.IsEnabled = false;
                try {
                    int start = navigation;
                    var source = new Uri(web.Source);
                    url = source.GetLeftPart(UriPartial.Path);
                    captures.Clear();
                    message.Text = "Reading the page…";
                    captures = await ReadViews(web, plan, widths.IsChecked == true, dark.IsChecked == true, CancellationToken.None);
                    if (navigation != start || source.AbsoluteUri != web.Source)
                        throw new InvalidOperationException(PageChanged(web));
                    ready = true;
                    dialog.Hide();
                } catch (Exception error) {
                    message.Text = error.Message;
                    capturing = false;
                    batch.IsEnabled = copy.IsEnabled = discover.IsEnabled = go.IsEnabled = widths.IsEnabled = dark.IsEnabled = true;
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
            var child = popup;
            popup = null;
            child?.Close();
            browser.Close();
        }
    });

    static string PageChanged(CoreWebView2 web) => WebAddress(web.Source)
        ? $"The app went to {new Uri(web.Source).GetLeftPart(UriPartial.Path)}. Check the page and retry."
        : "The page changed. Capture it again.";

    static bool WebAddress(string address) => Uri.TryCreate(address, UriKind.Absolute, out var uri)
        && uri.Scheme is "http" or "https" && uri.UserInfo.Length == 0;

    static async Task NavigateForCapture(CoreWebView2 web, Uri target, CancellationToken token) {
        var loaded = new TaskCompletionSource<int>(TaskCreationOptions.RunContinuationsAsynchronously);
        ulong? navigation = null;
        void Starting(CoreWebView2 sender, CoreWebView2NavigationStartingEventArgs args) {
            if (args.Uri == target.AbsoluteUri) navigation ??= args.NavigationId;
        }
        void Completed(CoreWebView2 sender, CoreWebView2NavigationCompletedEventArgs args) {
            if (args.NavigationId != navigation) return;
            if (!args.IsSuccess || args.HttpStatusCode >= 400)
                loaded.TrySetException(new CoreException($"HTTP {args.HttpStatusCode} · {args.WebErrorStatus}"));
            else loaded.TrySetResult(args.HttpStatusCode);
        }
        web.NavigationStarting += Starting;
        web.NavigationCompleted += Completed;
        try {
            web.Navigate(target.AbsoluteUri);
            await loaded.Task.WaitAsync(TimeSpan.FromSeconds(30), token);
        } finally {
            web.NavigationStarting -= Starting;
            web.NavigationCompleted -= Completed;
        }
    }

    static async Task<JsonArray> ReadViews(CoreWebView2 web, JsonNode plan, bool all, bool dark, CancellationToken token) {
        for (int i = 0; i < 100; i++) {
            token.ThrowIfCancellationRequested();
            if (await web.ExecuteScriptAsync("window.__screensQuiet?.() >= 400") == "true") break;
            await Task.Delay(100, token);
        }
        var views = new JsonArray();
        string address = new Uri(web.Source).GetLeftPart(UriPartial.Path);
        async Task Read(JsonNode size, bool night) {
            token.ThrowIfCancellationRequested();
            var view = await ReadPageAsync(web, plan["script"]!.ToString(), size, night).WaitAsync(token);
            // A single-page app can change routes without a top-level navigation.
            if (!Uri.TryCreate(view["url"]?.ToString(), UriKind.Absolute, out var actual) ||
                actual.GetLeftPart(UriPartial.Path) != address) throw new CoreException(PageChanged(web));
            views.Add(view);
        }
        try {
            foreach (var size in plan["sizes"]!.AsArray()) {
                await Read(size!, false);
                if (!all) break;
            }
            if (dark) await Read(plan["size"]!, true);
            return views;
        } finally {
            await web.CallDevToolsProtocolMethodAsync("Emulation.clearDeviceMetricsOverride", "{}");
            await web.CallDevToolsProtocolMethodAsync("Emulation.setEmulatedMedia", "{\"features\":[]}");
        }
    }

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
