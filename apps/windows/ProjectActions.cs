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

    async void RunAction(Func<Task> action) {
        if (busy || closed) return;
        busy = true;
        try {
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
        var size = setup["screen"]!;
        var panel = Panel(name, parent, link, Note($"Starting size   {size["width"]} × {size["height"]}\nContent   {setup["content"]?["kind"]}"));
        foreach (var reason in suggestion["reasons"]!.AsArray()) panel.Children.Add(Note(reason!["message"]!.ToString()));
        if (!await ConfirmAsync("New project", panel, "Review")) return;
        if (!System.IO.Path.IsPathFullyQualified(parent.Text.Trim()))
            throw new ArgumentException("Enter a full path for the parent folder.");
        var place = await RemoteAsync(folder, new { cmd = "setup_place", name = name.Text.Trim(), parent = parent.Text.Trim() });
        if (place["inTheWay"] is JsonArray conflicts && conflicts.Count > 0)
            throw new ArgumentException($"Choose another destination. The folder already contains {string.Join(", ", conflicts)}.");
        setup["name"] = name.Text.Trim();
        setup["folder"] = place["folder"]!.ToString();
        if (link.IsChecked == true) {
            setup["codeRoot"] = place["codeRoot"]?.ToString()
                ?? throw new ArgumentException("Choose a project folder inside the app repository to link the code.");
        }
        if (!await ConfirmAsync("Create project", Note(setup["folder"]!.ToString()), "Create")) return;
        var created = await RemoteAsync(folder, new { cmd = "setup_create", setup });
        await OpenPathAsync(created["folder"]!.ToString());
    });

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
