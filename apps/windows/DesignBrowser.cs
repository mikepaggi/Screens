using System.Text.Json;
using System.Text.Json.Nodes;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Screens.Models;
using Windows.ApplicationModel.DataTransfer;

namespace Screens;

public partial class MainWindow {
    JsonArray components = [], collections = [];
    Dictionary<string, string> modes = [];
    Dictionary<string, string> explicitModes = [];
    string? RenderModes => modes.Count == 0 ? null : JsonSerializer.Serialize(modes);

    void UpdateSystem(JsonNode project) {
        components = project["components"]!.AsArray();
        collections = project["collections"]!.AsArray();
        explicitModes = explicitModes.Where(pair => collections.Any(c => c!["name"]!.ToString() == pair.Key &&
            c["byWidth"]?.GetValue<bool>() != true && c["modes"]!.AsArray().Any(m => m!.ToString() == pair.Value))).ToDictionary();
        modes = new(explicitModes);
        foreach (var collection in collections.OfType<JsonObject>())
            if (windowPreferences.AutomaticMode(collection, DarkCanvas) is string mode)
                modes.TryAdd(collection["name"]!.ToString(), mode);
        var label = modes.Count == 0 ? "Design system…" : $"Preview · {string.Join(", ", modes.Values)}…";
        AutomationProperties.SetName(SystemButton, label);
        ToolTipService.SetToolTip(SystemButton, label);
    }

    static ComboBox Picker(string key, string title, IEnumerable<Choice> rows, string? selected = null) {
        var box = new ComboBox { Header = title, HorizontalAlignment = HorizontalAlignment.Stretch,
            DisplayMemberPath = "Label", IsTextSearchEnabled = true };
        AutomationProperties.SetAutomationId(box, key);
        AutomationProperties.SetName(box, title);
        Choose(box, rows, selected);
        return box;
    }

    // Close the current dialog before opening another or navigating to a layer.
    async Task Browse(string title, StackPanel panel, Action<Action<string, string, Func<Task>>> build) {
        var dialog = new ContentDialog { XamlRoot = Content.XamlRoot, Title = title, CloseButtonText = "Close",
            Content = new ScrollViewer { Content = panel, MaxHeight = Content.XamlRoot.Size.Height * .58 } };
        Func<Task>? next = null;
        build((key, label, action) => ActionRow(panel, key, label, () => {
            next = action;
            dialog.Hide();
        }));
        await dialog.ShowAsync();
        if (!closed && next != null) await next();
    }

    bool InSystem => SystemPage.Visibility == Visibility.Visible;
    (string Screen, string? State, string? Width, string? Layer)? previousSelection;

    void ShowSystemPage(string title, StackPanel panel, Action<Action<string, string, Func<Task>>> build) {
        if (closed || actionVersion != outsideVersion) return;
        build((key, label, action) => ActionRow(panel, key, label, () => RunAction(action)));
        CloseOverview();
        CancelGesture();
        compactPane = null;
        LayoutPanes();
        CanvasArea.Visibility = LayoutBar.Visibility = Tools.Visibility = UsageBack.Visibility = Visibility.Collapsed;
        SystemPage.Visibility = Visibility.Visible;
        UpdatePlatforms();
        SystemTitle.Text = title;
        SystemScroll.Content = panel;
        SystemScroll.ChangeView(null, 0, null, true);
        SystemBack.Focus(FocusState.Keyboard);
    }

    void CloseSystem() {
        if (!InSystem) return;
        SystemPage.Visibility = Visibility.Collapsed;
        SystemScroll.Content = null;
        CanvasArea.Visibility = Visibility.Visible;
        UpdateBreakpointStrip();
        if (core != null && design != null) RefreshThumbnails(revision, core);
        RequestCanvasDraw();
        if (previousSelection != null) UsageBack.Visibility = Visibility.Visible;
    }

    void ReturnCanvas(object sender, RoutedEventArgs e) {
        if (busy) return;
        CloseSystem();
        if (previousSelection is { } saved) {
            previousSelection = null;
            UsageBack.Visibility = Visibility.Collapsed;
            if (screens.Any(s => s.Id == saved.Screen)) {
                RunAction(() => Jump(saved.Screen, saved.State, saved.Width, saved.Layer));
                return;
            }
        }
        LayersTab.IsChecked = true;
        ShowSectionPane(false);
        if (!Layers.Focus(FocusState.Keyboard)) SelectTool.Focus(FocusState.Keyboard);
    }

    void OpenSystem(object sender, RoutedEventArgs e) => RunAction(async () => {
        var project = await SessionAsync(new { cmd = "project" });
        var system = project["designSystem"]!;
        var library = system["library"];
        var panel = Panel(Note($"{system["name"] ?? project["name"]} · {system["tokens"]} tokens · {components.Count} components"));
        if (library != null) panel.Children.Add(Note($"Library · {library["path"]}" +
            (library["missing"]?.GetValue<bool>() == true ? " · Unavailable" : " · Read-only") +
            $"\nProject overrides · {DesignSystem.List(library["overrides"])}"));
        var tokens = (await SessionAsync(new { cmd = "tokens", modes }))["tokens"]!.AsArray();
        var problems = (await SessionAsync(new { cmd = "validate" }))["diagnostics"]!.AsArray();
        ShowSystemPage("Design system", panel, add => {
            if (tokens.Count > 0) {
                var token = Picker("SystemToken", "Token", tokens.Select(t =>
                    new Choice(t!["path"]!.ToString(), $"{t["path"]} · {DesignSystem.Value(t)}")));
                panel.Children.Add(token);
                add("TokenDetails", "Token details and usages", () => TokenDetails(Selected(token)!));
            }
            if (components.Count > 0) {
                var component = Picker("SystemComponent", "Component", components.Select(c =>
                    new Choice(c!["id"]!.ToString(), $"{c["name"]} · {DesignSystem.Source(c)}")));
                panel.Children.Add(component);
                add("ComponentDetails", "Contract, previews and usages", () => ComponentDetails(Selected(component)!));
            }
            foreach (var c in collections.OfType<JsonObject>()) {
                string name = c["name"]!.ToString();
                panel.Children.Add(Note($"{name} · {DesignSystem.List(c["modes"])} · Default {c["default"]}\n{c["description"]}"));
                if (c["byWidth"]?.GetValue<bool>() == true) panel.Children.Add(Note("Follows width"));
                else add("Preview." + name, $"Preview {name} · {modes.GetValueOrDefault(name) ?? "As designed"}",
                    () => ChooseMode(c, null, true));
            }
            panel.Children.Add(Note(strictTokens ? "Project rules require tokens." : "Project rules allow raw values."));
            add("ManageLibrary", "Manage library…", ManageLibrary);
            foreach (var file in system["files"]!.AsArray().OfType<JsonObject>())
                panel.Children.Add(Note($"{DesignSystem.Source(file)} · {file["file"]} · {file["tokens"]} tokens"));
            foreach (var issue in problems.OfType<JsonObject>())
                panel.Children.Add(Note($"{issue["severity"]} · {issue["message"]}"));
        });
    });

    async Task TokenDetails(string path) {
        var reply = await SessionAsync(new { cmd = "token", token = path, modes });
        var token = reply["token"]!;
        var panel = Panel(Note($"{token["type"]} · {DesignSystem.Describe(token)}\n{token["description"]}"));
        ActionRow(panel, "CopyToken", "Copy {" + path + "}", () => {
            try {
                var data = new DataPackage();
                data.SetText("{" + path + "}");
                Clipboard.SetContent(data);
            } catch (Exception error) { panel.Children.Add(Note(error.Message)); }
        });
        foreach (var c in reply["collections"]!.AsArray().OfType<JsonObject>())
            foreach (var row in c["values"]!.AsArray().OfType<JsonObject>())
                panel.Children.Add(Note($"{c["name"]} · {row["mode"]} · {DesignSystem.Describe(row["token"])}"));
        if (reply["breakpoint"] != null) panel.Children.Add(Note($"Breakpoint · {reply["breakpoint"]}"));
        ShowSystemPage(path, panel, add => {
            if (token["alias"] is JsonValue alias)
                add("TokenAlias", $"View source token · {alias}", () => TokenDetails(alias.ToString()));
            foreach (var name in reply["tokens"]!.AsArray().OfType<JsonValue>())
                add("Reference." + name, $"Referenced by {name}", () => TokenDetails(name.ToString()));
            Usages(reply, panel, add);
        });
    }

    void Usages(JsonNode reply, StackPanel panel, Action<string, string, Func<Task>> add) {
        int index = 0;
        foreach (var usage in Usage.Read(reply)) {
            var key = $"Usage.{index++}";
            if (usage.Kind == "screen") add(key, usage.Label, () => {
                if (document != null) previousSelection ??= (document.Screen, state, breakpoint, layerId);
                return Jump(usage.Id, usage.State, usage.Breakpoint, usage.Layer);
            });
            else if (usage.Kind == "component") add(key, usage.Label, () => ComponentDetails(usage.Id));
            else panel.Children.Add(Note(usage.Label));
        }
        if (index == 0) panel.Children.Add(Note("No layer usages"));
    }

    void ModeRows(string? node) {
        if (state != null && node == null) return;
        foreach (var c in collections.OfType<JsonObject>().Where(c => c["byWidth"]?.GetValue<bool>() != true)) {
            string name = c["name"]!.ToString();
            string title = name.Replace('-', ' ');
            if (title.Length > 0) title = char.ToUpperInvariant(title[0]) + title[1..];
            ActionRow(Fields, "Mode." + name, title, () => RunAction(() => ChooseMode(c, node, false)),
                OwnMode(node, name) ?? "Inherit");
        }
    }

    string? OwnMode(string? node, string name) {
        var doc = inspection!["document"]!;
        var here = node == null ? breakpoint == null ? doc : doc["breakpoints"]?[breakpoint]
            : BaseDesign ? document!.Source(node) : inspection["overrides"]?[node];
        return here?["modes"]?[name]?.ToString();
    }

    async Task ChooseMode(JsonNode collection, string? node, bool preview) {
        string name = collection["name"]!.ToString();
        var rows = collection["modes"]!.AsArray().Select(m => new Choice(m!.ToString(), m.ToString()));
        var automatic = windowPreferences.AutomaticMode(collection, DarkCanvas);
        var defaultLabel = automatic == null ? "As designed" : $"Canvas appearance ({automatic})";
        var pick = Picker("ModeChoice", name, rows.Prepend(new(null, preview ? defaultLabel : "Inherit")),
            preview ? explicitModes.GetValueOrDefault(name) : OwnMode(node, name));
        if (!await ConfirmAsync(preview ? "Preview only" : "Save mode", Panel(pick,
            Note(preview ? "Applies to this window without changing files." : $"{Scope.Label} · {node ?? "Screen"}")),
            preview ? "Preview" : "Save")) return;
        var mode = Selected(pick);
        if (preview) {
            if (mode == null) explicitModes.Remove(name);
            else explicitModes[name] = mode;
            await ShowProjectAsync();
        } else await WriteAsync(new { cmd = "set_mode", screen = Scope.Screen, node, collection = name,
            mode, breakpoint, state, asShown = true });
    }
}
