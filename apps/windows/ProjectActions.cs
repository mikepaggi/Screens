using System.Text.Json;
using System.Text.Json.Nodes;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Screens.Models;
using Windows.Storage.Pickers;
using WinRT.Interop;

namespace Screens;

public partial class MainWindow {
    bool busy;
    int actionVersion;

    async void RunAction(Func<Task> action, bool keepProperty = false) {
        if (busy || closed) return;
        busy = true;
        actionVersion = outsideVersion;
        try {
            if (!keepProperty) closeProperty?.Invoke();
            await action();
        } catch (Exception error) {
            if (!closed) Status.Text = error.Message;
        } finally {
            busy = false;
        }
    }

    static StackPanel Panel(params UIElement[] items) {
        var panel = new StackPanel { Spacing = 12 };
        foreach (var item in items) panel.Children.Add(item);
        return panel;
    }

    static TextBlock Note(string text) => new() {
        Text = text, TextWrapping = TextWrapping.Wrap, IsTextSelectionEnabled = true,
    };

    async Task<bool> ConfirmAsync(string title, UIElement content, string? primary = null) {
        if (closed) return false;
        var dialog = new ContentDialog {
            XamlRoot = Content.XamlRoot, Title = title,
            Content = new ScrollViewer { Content = content, MaxHeight = Content.XamlRoot.Size.Height * 0.55 },
            PrimaryButtonText = primary ?? "", CloseButtonText = primary == null ? "Close" : "Cancel",
        };
        var result = await dialog.ShowAsync();
        ((ScrollViewer)dialog.Content).Content = null;
        return result == ContentDialogResult.Primary && !closed;
    }

    async Task<string?> PickFolderAsync(string label) {
        var picker = new FolderPicker { CommitButtonText = label };
        picker.FileTypeFilter.Add("*");
        InitializeWithWindow.Initialize(picker, WindowNative.GetWindowHandle(this));
        return (await picker.PickSingleFolderAsync())?.Path;
    }

    static Task<JsonNode> RemoteAsync(string root, object command) =>
        Task.Run(() => Core.RemoteCall(root, JsonSerializer.Serialize(command)));

    Task<JsonNode> SessionAsync(object command) => CallAsync(core!, command);

    static Task<JsonNode> CallAsync(Core session, object command) =>
        Task.Run(() => session.Call(JsonSerializer.Serialize(command)));

    void OpenProject(object sender, RoutedEventArgs e) => RunAction(async () => {
        if (await PickFolderAsync("Open project") is string folder) await OpenPathAsync(folder);
    });

    void NewProject(object sender, RoutedEventArgs e) => RunAction(async () => {
        if (await PickFolderAsync("Scan for app and tokens") is not string folder) return;
        Status.Text = "Looking for an app and tokens…";
        var reply = await RemoteAsync(folder, new { cmd = "setup_suggest" });
        Status.Text = "";
        var suggestion = reply["suggestion"]!;
        var setup = suggestion["setup"]!;
        var name = new TextBox { Header = "Project name", Text = setup["name"]!.ToString() };
        var parent = new TextBox {
            Header = "Create in", Text = System.IO.Path.GetDirectoryName(setup["folder"]!.ToString()) ?? folder,
        };
        var link = new CheckBox { Content = "Link to the scanned app folder" };
        var found = reply["found"]!;
        var panel = Panel(name, parent, link);
        CheckBox[] ChecksFor(string heading, IEnumerable<string> choices) {
            var boxes = choices.Select(value => new CheckBox { Content = value }).ToArray();
            if (boxes.Length > 0) panel.Children.Add(Note(heading));
            foreach (var box in boxes) panel.Children.Add(box);
            return boxes;
        }
        static string[] Checked(CheckBox[] boxes) =>
            boxes.Where(b => b.IsChecked == true).Select(b => (string)b.Content).ToArray();
        var apps = ChecksFor("Detected apps · leave empty for suggested apps",
            found["apps"]!.AsArray().Select(a => a!["file"]!.ToString()));
        var first = Options("First platform", ["Suggested", .. Platforms]);
        panel.Children.Add(first);
        var targets = ChecksFor("Other target platforms", Platforms);
        var tokens = Options("Tokens", "Suggested", "import", "starter", "none");
        panel.Children.Add(tokens);
        var files = ChecksFor("Token files · selecting files requests import",
            found["tokens"]!.AsArray().Select(t => t!["file"]!.ToString()));
        var start = Options("Starter content", "Suggested", "starter", "form", "list", "blank");
        panel.Children.Add(start);
        while (await ConfirmAsync("New project", panel, "Review")) {
            try {
                if (!System.IO.Path.IsPathFullyQualified(parent.Text.Trim()))
                    throw new ArgumentException("Enter a full path for the parent folder.");
                var place = await RemoteAsync(folder, new { cmd = "setup_place", name = name.Text.Trim(), parent = parent.Text.Trim() });
                static string? Value(ComboBox box) => box.SelectedIndex == 0 ? null : box.SelectedItem.ToString();
                var platforms = Checked(targets).AsEnumerable();
                if (Value(first) is string primary) platforms = platforms.Prepend(primary);
                var answers = new {
                    name = name.Text.Trim(), folder = place["folder"], apps = Checked(apps),
                    platforms = platforms.Distinct(), tokens = Value(tokens), tokenFiles = Checked(files),
                    start = Value(start), linkCode = link.IsChecked == true,
                };
                suggestion = (await RemoteAsync(folder, new { cmd = "setup_suggest", answers }))["suggestion"]!;
                if (suggestion["inTheWay"] is JsonArray conflicts && conflicts.Count > 0)
                    throw new ArgumentException($"Choose another destination. Already contains {string.Join(", ", conflicts)}.");
            } catch (Exception error) when (error is CoreException or ArgumentException) {
                await ConfirmAsync("Check project choices", Note(error.Message));
                continue;
            }
            setup = suggestion["setup"]!;
            var size = setup["screen"]!;
            var review = Panel(Note($"{setup["folder"]}\n{DesignSystem.List(setup["platforms"])} · {size["width"]} × {size["height"]}\n" +
                $"Content · {setup["content"]}\nTokens · {setup["tokens"]}\nCode · {setup["codeRoot"] ?? "Unlinked"}"));
            foreach (var reason in suggestion["reasons"]!.AsArray()) review.Children.Add(Note(reason!["message"]!.ToString()));
            if (!await ConfirmAsync("Create project", review, "Create")) continue;
            var created = await RemoteAsync(folder, new { cmd = "setup_create", setup });
            await OpenPathAsync(created["folder"]!.ToString());
            return;
        }
    });

    static readonly string[] Platforms = ["web", "ios", "ipados", "android", "macos"];

    async Task AddPlatform() {
        var target = Options("Platform", Platforms);
        if (!await ConfirmAsync("Add platform", target, "Preview")) return;
        var platform = (string)target.SelectedItem;
        var plan = await SessionAsync(new { cmd = "plan_platform", platform });
        var panel = Panel();
        var choices = new List<CheckBox>();
        foreach (var item in plan["changes"]!.AsArray()) {
            var box = new CheckBox { Tag = item!["id"]!.ToString(), IsChecked = item["included"]!.GetValue<bool>(),
                Content = $"{item["message"]} · {item["from"]} → {item["to"]}" };
            choices.Add(box);
            panel.Children.Add(box);
        }
        foreach (var note in plan["notes"]!.AsArray()) panel.Children.Add(Note(note!.ToString()));
        if (choices.Count == 0) panel.Children.Add(Note("No changes needed."));
        if (!await ConfirmAsync("Include platform changes", panel, choices.Count > 0 ? "Review" : null)) return;
        var changes = choices.Where(b => b.IsChecked == true).Select(b => (string)b.Tag).ToArray();
        if (changes.Length == 0) return;
        var preview = await SessionAsync(new { cmd = "plan_platform", platform, changes });
        var summary = Panel();
        foreach (var item in preview["changes"]!.AsArray().Where(i => i!["included"]!.GetValue<bool>()))
            summary.Children.Add(Note($"{item!["message"]} · {item["from"]} → {item["to"]}"));
        foreach (var problem in preview["problems"]!.AsArray()) summary.Children.Add(Note(problem!.ToString()));
        if (await ConfirmAsync("Apply platform changes", summary, "Apply"))
            await WriteAsync(new { cmd = "add_platform", platform, changes });
    }

    void Library(object sender, RoutedEventArgs e) => RunAction(ManageLibrary);

    async Task ManageLibrary() {
        var current = core!;
        var options = new ComboBox { Header = "Action", HorizontalAlignment = HorizontalAlignment.Stretch };
        options.Items.Add(libraryPath == null ? "Attach library" : "Replace library");
        if (libraryPath != null) options.Items.Add("Detach library");
        options.SelectedIndex = 0;
        if (!await ConfirmAsync("Library", Panel(Note(libraryPath ?? "No library attached"), options), "Continue")) return;
        bool detach = options.SelectedIndex == 1;
        string? path = detach ? null : await PickFolderAsync("Preview library");
        if (!detach && path == null) return;
        var plan = await Task.Run(() => current.Call(JsonSerializer.Serialize(new { cmd = "plan_library", path })));
        var panel = Panel(Note($"{plan["path"] ?? plan["replaces"]}\n{plan["tokens"]} tokens · {plan["components"]?.AsArray().Count} components · {plan["collections"]?.AsArray().Count} collections\n{plan["overrides"]?.AsArray().Count} project overrides"));
        panel.Children.Add(Note($"Replacing · {plan["replaces"] ?? "None"}\nComponents · {DesignSystem.List(plan["components"])}\nCollections · {DesignSystem.List(plan["collections"])}\nOverrides · {DesignSystem.List(plan["overrides"])}"));
        foreach (var issue in plan["problems"]!.AsArray()) panel.Children.Add(Note($"{issue!["severity"]} · {issue["message"]}"));
        if (await ConfirmAsync("Review library changes", panel, detach ? "Detach" : "Attach"))
            await WriteAsync(new { cmd = detach ? "detach_library" : "attach_library", path });
    }

    void ConnectAgent(object sender, RoutedEventArgs e) => RunAction(async () => {
        string root = core!.Root;
        var reply = await RemoteAsync(root, new { cmd = "agents" });
        var agents = reply["agents"]!.AsArray();
        var list = new ComboBox { Header = "Agent", HorizontalAlignment = HorizontalAlignment.Stretch, DisplayMemberPath = "Label" };
        var team = new CheckBox { Content = "Set up for the team" };
        list.SelectionChanged += (_, _) => {
            team.IsChecked = false;
            team.IsEnabled = list.SelectedIndex >= 0 && agents[list.SelectedIndex]!["team"]!.GetValue<bool>();
        };
        Choose(list, agents.Select(a => new Choice(a!["id"]!.ToString(), a["name"]!.ToString())), null);
        if (!await ConfirmAsync("Connect agent", Panel(list, team), "Show steps")) return;
        var setup = await RemoteAsync(root, new { cmd = "agent_setup", agent = Selected(list), team = team.IsChecked == true });
        var panel = Panel();
        foreach (var step in setup["steps"]!.AsArray()) {
            panel.Children.Add(new TextBox { Header = step!["intro"]?.ToString(), Text = step["text"]!.ToString(),
                                             IsReadOnly = true, TextWrapping = TextWrapping.Wrap, AcceptsReturn = true });
        }
        foreach (var note in setup["notes"]!.AsArray()) panel.Children.Add(Note(note!.ToString()));
        await ConfirmAsync($"Connect {setup["name"]}", panel);
    });
}
