using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices.WindowsRuntime;
using System.Text.Json.Nodes;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media.Imaging;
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

    bool closed;
    readonly Windows.UI.ViewManagement.UISettings settings = new();
    WriteableBitmap? canvasBitmap;
    byte[]? canvasPixels;
    Stream? canvasStream;
    /// Coalesces the bursts a resize or a new selection makes into one draw,
    /// once the window settles, the way the poll timer drops ticks meanwhile.
    readonly DispatcherTimer canvasTimer = new() { Interval = TimeSpan.FromMilliseconds(50) };
    /// Redraws while something in view moves, at the time the core says the
    /// canvas will look different then, as Motion.swift's display link does.
    readonly DispatcherTimer motionTimer = new();
    /// When the images that move started, as Motion.swift's clock does.
    readonly Stopwatch motionClock = new();

    public MainWindow() {
        InitializeComponent();
        // A Window is not a FrameworkElement: its size is the AppWindow's.
        AppWindow.Resize(new Windows.Graphics.SizeInt32(1100, 720));
        CanvasNote.Text = "Open a project to begin.";
        canvasTimer.Tick += (_, _) => { canvasTimer.Stop(); DrawCanvas(); };
        motionTimer.Tick += (_, _) => { motionTimer.Stop(); DrawCanvas(); };
        Closed += (_, _) => {
            closed = true;
            StopPolling();
            canvasTimer.Stop();
            ClearCanvas();
            core?.Dispose();
            core = null;
        };
        // A Window has no Loaded of its own; its content does.
        if (Content is FrameworkElement root) {
            root.Loaded += async (_, _) => {
                root.XamlRoot.Changed += (_, _) => RequestCanvasDraw();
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
        picker.FileTypeFilter.Add("*");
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
        OpenButton.IsEnabled = false;
        OpeningNote.Text = $"Opening {System.IO.Path.GetFileName(path.TrimEnd('\\', '/'))}…";
        Core opened;
        try {
            opened = await Task.Run(() => Core.Open(path));
        } catch (Exception error) {
            OpeningNote.Text = "";
            Status.Text = $"Couldn’t open the project: {error.Message}";
            return;
        } finally {
            if (!closed) OpenButton.IsEnabled = true;
        }
        if (closed) {
            opened.Dispose();
            return;
        }
        StopPolling();
        core?.Dispose();
        core = opened;
        OpeningNote.Text = "";
        ScreenList.ItemsSource = null;
        await ShowProjectAsync();
        if (opened == core) StartPolling();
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
        if (current != core) return;
        ProjectName.Text = project["name"]?.GetValue<string>() ?? "Screens";
        var rows = new List<ScreenRow>();
        if (project["screens"] is JsonArray screens) {
            foreach (var screen in screens) {
                if (screen is JsonObject row && row["id"] is JsonValue id) {
                    rows.Add(new ScreenRow {
                        Id = id.GetValue<string>(),
                        Name = row["name"]?.GetValue<string>() ?? id.GetValue<string>(),
                        Width = row["width"]?.GetValue<double>() ?? 0,
                        Height = row["height"]?.GetValue<double>() ?? 0,
                    });
                }
            }
        }
        var selected = (ScreenList.SelectedItem as ScreenRow)?.Id;
        ScreenList.ItemsSource = rows;
        ScreenList.SelectedItem = rows.FirstOrDefault(row => row.Id == selected) ?? rows.FirstOrDefault();
        CanvasNote.Text = rows.Count == 0 ? "This project has no screens." : "Select a screen.";
        RequestCanvasDraw();
        Status.Text = $"{rows.Count} screens";
    }

    void ScreenSelected(object sender, SelectionChangedEventArgs e) {
        // The canvas draws the selected screen; the note only shows when there
        // is none. The images that move start over, as Motion.swift's clock
        // does when another screen is shown.
        CanvasNote.Visibility = ScreenList.SelectedItem is null ? Visibility.Visible : Visibility.Collapsed;
        motionClock.Restart();
        RequestCanvasDraw();
    }

    void CanvasAreaSizeChanged(object sender, SizeChangedEventArgs e) => RequestCanvasDraw();

    /// Asks for a draw once the window settles: a resize or a new selection
    /// asks, and the bursts of either become the one draw.
    void RequestCanvasDraw() {
        if (closed) return;
        motionTimer.Stop();
        canvasTimer.Stop();
        canvasTimer.Start();
    }

    /// Draws the selected screen into the canvas, as `CanvasView.draw` does on
    /// the Mac: the screen fitted and centered in the canvas area, and a redraw
    /// kept due while anything in view moves.
    void DrawCanvas() {
        var current = core;
        if (current is null) return;
        var row = ScreenList.SelectedItem as ScreenRow;
        if (row is null) {
            ClearCanvas();
            return;
        }
        // The bitmap is in physical pixels: the canvas area's size at the
        // window's DPI, which is the core's `pixel_scale` from document points.
        double scale = CanvasArea.XamlRoot.RasterizationScale;
        int width = (int)Math.Round(CanvasArea.ActualWidth * scale);
        int height = (int)Math.Round(CanvasArea.ActualHeight * scale);
        if (width <= 0 || height <= 0) return; // Not laid out yet.
        EnsureCanvasBitmap(width, height);
        double zoom = Math.Min(2, Math.Min(CanvasArea.ActualWidth / row.Width, CanvasArea.ActualHeight / row.Height));
        var view = new ViewTransform {
            OffsetX = CanvasArea.ActualWidth / 2 - row.Width / 2 * zoom,
            OffsetY = CanvasArea.ActualHeight / 2 - row.Height / 2 * zoom,
            Zoom = zoom,
            PixelScale = scale,
        };
        // The pasteboard is transparent, so the canvas area's own background
        // shows through it, and the canvas matches the theme, light or dark.
        double time = settings.AnimationsEnabled ? motionClock.Elapsed.TotalSeconds : -1;
        var (drew, motion, next) = current.Render(row.Id, canvasPixels!, width, height, view, 0, time);
        if (!drew) {
            ClearCanvas();
            CanvasNote.Text = $"Couldn’t draw {row.Name}.";
            CanvasNote.Visibility = Visibility.Visible;
            return;
        }
        CanvasNote.Visibility = Visibility.Collapsed;
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(CanvasImage, row.Name);
        ShowCanvasPixels();
        // Something in view moves: draw again when the core says the canvas will
        // look different then, and no more often than that.
        motionTimer.Stop();
        if (motion == 3) { // The core's MOTION_IN_VIEW.
            double delay = Math.Max(next - motionClock.Elapsed.TotalSeconds, 0);
            motionTimer.Interval = TimeSpan.FromSeconds(Math.Max(delay, 0.001));
            motionTimer.Start();
        }
    }

    // Reuse both buffers between animation frames.
    void EnsureCanvasBitmap(int width, int height) {
        if (canvasBitmap is { } bitmap && bitmap.PixelWidth == width && bitmap.PixelHeight == height) return;
        canvasStream?.Dispose();
        canvasBitmap = new WriteableBitmap(width, height);
        canvasStream = canvasBitmap.PixelBuffer.AsStream();
        canvasPixels = new byte[checked(width * height * 4)];
        CanvasImage.Source = canvasBitmap;
        CanvasImage.Visibility = Visibility.Visible;
    }

    /// Copies the frame the core drew into the bitmap the canvas shows.
    void ShowCanvasPixels() {
        if (canvasStream is null || canvasPixels is null) return;
        canvasStream.Position = 0;
        canvasStream.Write(canvasPixels, 0, canvasPixels.Length);
        canvasBitmap!.Invalidate();
    }

    void ClearCanvas() {
        CanvasImage.Source = null;
        canvasBitmap = null;
        canvasStream?.Dispose();
        canvasStream = null;
        canvasPixels = null;
        CanvasImage.Visibility = Visibility.Collapsed;
        motionTimer.Stop();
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
        reading = true;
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
            var taken = await Task.Run(() => current.Take(Core.Read(current.Root, fonts)));
            if (current == core && taken?["changed"]?.GetValue<bool>() == true) {
                await ShowProjectAsync();
            }
        } catch (ObjectDisposedException) {
            // The project went away; another open replaces it.
        } catch {
            // A project can be mid-write by an agent; the next tick asks again.
        } finally {
            reading = false;
        }
    }
}
