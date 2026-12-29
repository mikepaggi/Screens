using System.Text.Json.Nodes;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Screens.Models;
using Windows.Storage.Pickers;
using WinRT.Interop;

namespace Screens;

public partial class MainWindow : Window {
    /// The open project, if any. Replaced when another is opened; the poll
    /// timer checks its identity so a slow reply from an old project is dropped.
    Core? core;
    DispatcherTimer? pollTimer;
    /// While a re-read of changed files is in flight, the next tick waits.
    bool reading;

    public MainWindow() {
        InitializeComponent();
        // A Window is not a FrameworkElement: its size is the AppWindow's.
        AppWindow.Resize(new Windows.Graphics.SizeInt32(1100, 720));
        CanvasNote.Text = "Open a project to begin.";
        // A Window has no Loaded of its own; its content does.
        if (Content is FrameworkElement root) {
            root.Loaded += async (_, _) => {
                // A project given on the command line opens at launch, the way
                // `build.sh run [dir]` does on the Mac.
                string[] args = Environment.GetCommandLineArgs();
                if (args.Length > 1 && Directory.Exists(args[1])) {
                    await OpenPathAsync(args[1]);
                }
            };
        }
    }

    async void OpenProject(object sender, RoutedEventArgs e) {
        var picker = new FolderPicker();
        // An unpackaged app gives the picker its window, or it cannot show.
        InitializeWithWindow.Initialize(picker, WinRT.Interop.WindowNative.GetWindowHandle(this));
        var folder = await picker.PickSingleFolderAsync();
        if (folder is not null) {
            await OpenPathAsync(folder.Path);
        }
    }

    /// Opens a project in place of the one that is open. Its files are read on
    /// a background thread, as that can take long, and the window stays usable
    /// meanwhile, the way `DocumentModel.open` does on the Mac.
    async Task OpenPathAsync(string path) {
        StopPolling();
        OpeningNote.Text = $"Opening {System.IO.Path.GetFileName(path.TrimEnd('\\', '/'))}…";
        Core opened;
        try {
            opened = await Task.Run(() => Core.Open(path));
        } catch (Exception error) {
            OpeningNote.Text = "";
            Status.Text = $"Couldn’t open the project: {error.Message}";
            return;
        }
        core?.Dispose();
        core = opened;
        OpeningNote.Text = "";
        ScreenList.ItemsSource = null;
        await ShowProjectAsync();
        StartPolling();
    }

    /// Lists the project's screens, as the `project` command says, in reading
    /// order, and names the project in the title bar.
    async Task ShowProjectAsync() {
        var current = core;
        if (current is null) return;
        JsonNode project;
        try {
            project = await Task.Run(() => current.Call("""{"cmd":"project"}"""));
        } catch (ObjectDisposedException) {
            return; // Another project was opened meanwhile.
        } catch (Exception error) {
            Status.Text = error.Message;
            return;
        }
        ProjectName.Text = project["name"]?.GetValue<string>() ?? "Screens";
        var rows = new List<ScreenRow>();
        if (project["screens"] is JsonArray screens) {
            foreach (var screen in screens) {
                if (screen is JsonObject row && row["id"] is JsonValue id) {
                    rows.Add(new ScreenRow {
                        Id = id.GetValue<string>(),
                        Name = row["name"]?.GetValue<string>() ?? id.GetValue<string>(),
                    });
                }
            }
        }
        ScreenList.ItemsSource = rows;
        Status.Text = $"{rows.Count} screens";
    }

    void ScreenSelected(object sender, SelectionChangedEventArgs e) {
        CanvasNote.Text = ScreenList.SelectedItem is ScreenRow row
            ? $"“{row.Name}” — the canvas draws it here."
            : "";
    }

    /// Asks the core what changed in the project's files, every half second,
    /// the way `DocumentModel.lookForChanges` does. An outside change is one
    /// undo step for the core; the app only shows that something landed.
    void StartPolling() {
        StopPolling();
        pollTimer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(500) };
        pollTimer.Tick += async (_, _) => await LookForChangesAsync();
        pollTimer.Start();
    }

    void StopPolling() {
        pollTimer?.Stop();
        pollTimer = null;
    }

    async Task LookForChangesAsync() {
        var current = core;
        if (current is null || reading) return;
        try {
            var reply = await Task.Run(() => current.Call(
                """{"cmd":"reload_if_changed","track":true,"later":true}"""));
            if (current != core) return; // Another project was opened meanwhile.
            if (reply["changed"]?.GetValue<bool>() == true) {
                await ShowProjectAsync();
            }
            if (reply["pending"]?.GetValue<bool>() != true) return;
            // Files changed while the core looked: read them again on a
            // background thread and hand them over. When one can't be read,
            // such as while an agent is writing it, the next tick tries again.
            bool fonts = reply["fonts"]?.GetValue<bool>() == true;
            reading = true;
            try {
                var taken = await Task.Run(() => {
                    IntPtr ptr = Core.Read(current.Root, fonts);
                    return current.Take(ptr);
                });
                if (current == core && taken?["changed"]?.GetValue<bool>() == true) {
                    await ShowProjectAsync();
                }
            } finally {
                reading = false;
            }
        } catch (ObjectDisposedException) {
            // The project went away; another open replaces it.
        } catch {
            // A project can be mid-write by an agent; the next tick asks again.
        }
    }
}
