using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.WindowsRuntime;
using System.Text.Json.Nodes;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media.Imaging;
using WinRT;

namespace Screens;

public partial class MainWindow : Window {
    // Microsoft.UI.Xaml.Media.DXInterop.h, ISwapChainPanelNative.
    [ComImport, Guid("63AAD0B8-7C24-40FF-85A8-640D944CC325"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface ISwapChainPanelNative {
        void SetSwapChain(IntPtr chain);
    }

    enum GpuState { Disabled, WaitingForFrame, Preparing, Ready }
    GpuState gpu = Native.screens_has_d3d() && Environment.GetEnvironmentVariable("SCREENS_RENDERER") != "cpu"
        ? GpuState.WaitingForFrame : GpuState.Disabled;
    readonly bool showRenderer = Environment.GetEnvironmentVariable("SCREENS_SHOW_RENDERER") == "1";
    IntPtr attachedChain;
    bool HasCanvas => attachedChain != IntPtr.Zero || canvasBitmap != null;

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
    readonly Models.PlaybackClock motionClock = new();

    public MainWindow() {
        InitializeComponent();
        CanvasTheme.SelectionChanged += ChangeCanvasTheme;
        CanvasTheme.SelectedIndex = windowPreferences.Appearance;
        CanvasPane.ActualThemeChanged += (_, _) => RefreshAppearance();
        ConfigureMenus();
        ConfigurePanels();
        AppWindow.SetIcon(System.IO.Path.Combine(AppContext.BaseDirectory, "Screens.ico"));
        AnnounceChanges(OpeningNote);
        AnnounceChanges(Status);
        Workspace.SizeChanged += (_, _) => LayoutPanes();
        foreach (var text in new[] { Details, Diagnostics }) {
            text.RegisterPropertyChangedCallback(TextBlock.TextProperty, (_, _) => text.IsTabStop = text.Text.Length > 0);
        }
        // A Window is not a FrameworkElement: its size is the AppWindow's.
        AppWindow.Resize(new Windows.Graphics.SizeInt32(1100, 720));
#if CANVAS_BENCHMARK
        if (Environment.GetEnvironmentVariable("SCREENS_BENCH_SIZE") == "large")
            AppWindow.Resize(new Windows.Graphics.SizeInt32(2400, 1400));
#endif
        CanvasNote.Text = "Open a project to begin.";
        canvasTimer.Tick += (_, _) => { canvasTimer.Stop(); DrawCanvas(layout: true); };
        motionTimer.Tick += (_, _) => { motionTimer.Stop(); DrawCanvas(layout: false); };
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
                var folder = windowPreferences.LaunchFolder(Environment.GetCommandLineArgs());
                if (folder != null) await OpenPathAsync(folder);
            };
        }
    }

    // Preserve the user's choices when a narrow window temporarily hides a pane.
    bool wantsSidebar = true, wantsInspector = true, preferInspector;

    // On a phone-sized window display one pane at a time over the canvas.
    UIElement? compactPane;

    void TogglePane(object sender, RoutedEventArgs e) {
        bool inspector = ReferenceEquals(sender, InspectorToggle);
        if (Workspace.ActualWidth < 640) {
            var toggle = inspector ? InspectorToggle : SidebarToggle;
            compactPane = toggle.IsChecked == true ? (inspector ? Inspector : Sidebar) : null;
            LayoutPanes();
            return;
        }
        preferInspector = inspector;
        if (preferInspector) wantsInspector = InspectorToggle.IsChecked == true;
        else wantsSidebar = SidebarToggle.IsChecked == true;
        LayoutPanes();
    }

    void LayoutPanes() {
        var width = Workspace.ActualWidth;
        bool left = wantsSidebar, right = wantsInspector;
        if (width < 896 && left && right) {
            left = !preferInspector;
            right = preferInspector;
        }
        bool compact = width < 640;
        if (compact) {
            left = compactPane == Sidebar;
            right = compactPane == Inspector;
        } else compactPane = null;
        // Keep the menu reachable when text scaling or a narrow window leaves
        // too little room for the pane and review controls alongside it.
        bool wrap = width < 560 * Math.Max(1, settings.TextScaleFactor);
        Grid.SetRow(AppMenus, wrap ? 1 : 0);
        Grid.SetColumn(AppMenus, wrap ? 0 : 2);
        Grid.SetColumnSpan(AppMenus, wrap ? 5 : 1);
        DocumentTitle.Visibility = width < 760 && !wrap ? Visibility.Collapsed : Visibility.Visible;
        SidebarToggle.IsChecked = left;
        InspectorToggle.IsChecked = right;
        if (!right) closeProperty?.Invoke();
        Sidebar.Visibility = left ? Visibility.Visible : Visibility.Collapsed;
        Inspector.Visibility = right ? Visibility.Visible : Visibility.Collapsed;
        CanvasPane.Visibility = compactPane == null ? Visibility.Visible : Visibility.Collapsed;
        LeftPane.Width = new GridLength(left ? (compact ? width : 232) : 0);
        RightPane.Width = new GridLength(right ? (compact ? width : 304) : 0);
    }

    /// Opens a project in place of the one that is open. Its files are read on
    /// a background thread, as that can take long, and the window stays usable
    /// meanwhile, the way `DocumentModel.open` does on the Mac.
    async Task OpenPathAsync(string path) {
        OpenButton.IsEnabled = NewButton.IsEnabled = false;
        OpeningNote.Text = $"Opening {System.IO.Path.GetFileName(path.TrimEnd('\\', '/'))}…";
        Core opened;
        try {
            opened = await Task.Run(() => Core.Open(path));
        } catch (Exception error) {
            OpeningNote.Text = "";
            Status.Text = $"Couldn’t open the project: {error.Message}";
            return;
        } finally {
            if (!closed) OpenButton.IsEnabled = NewButton.IsEnabled = true;
        }
        if (closed) {
            opened.Dispose();
            return;
        }
        StopPolling();
        ClearCanvas();
        core?.Dispose();
        core = opened;
        dismissed = null;
        if (gpu != GpuState.Disabled) gpu = GpuState.WaitingForFrame;
        OpeningNote.Text = "";
        ProjectActions.Visibility = Visibility.Visible;
        EditMenu.IsEnabled = ViewMenu.IsEnabled = ScreenMenu.IsEnabled = LayerActions.IsEnabled = SystemButton.IsEnabled = true;
        ResetSelection();
        LoadPlatformPreferences(path);
        if (await ShowProjectAsync() && windowPreferences.Reopen)
            SaveWindowPreferences(windowPreferences with { LastProject = Path.GetFullPath(opened.Root) });
        if (opened == core) StartPolling();
    }

    /// Lists the project's screens, as the `project` command says, in reading
    /// order, and names the project in the title bar.
    async Task<bool> ShowProjectAsync() {
        var current = core;
        if (current is null) return false;
        JsonNode project;
        try {
            project = await Task.Run(() => current.Call("""{"cmd":"project"}"""));
            await RefreshOutside(current);
        } catch (ObjectDisposedException) {
            return false; // Another project was opened meanwhile.
        } catch (Exception error) {
            Status.Text = error.Message;
            return false;
        }
        if (current != core) return false;
        ProjectName.Text = project["name"]?.GetValue<string>() ?? "Screens";
        Title = $"{ProjectName.Text} — Screens";
        ShowSections(project);
        return true;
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
    void DrawCanvas(bool layout) {
        var current = core;
        if (current is null) return;
        var row = design;
        if (row is null) {
            ClearCanvas();
            return;
        }
        // Both targets use physical pixels: the canvas area's size at the
        // window's DPI, which is the core's `pixel_scale` from document points.
        double scale = CanvasArea.XamlRoot.RasterizationScale;
        int width = (int)Math.Round(CanvasArea.ActualWidth * scale);
        int height = (int)Math.Round(CanvasArea.ActualHeight * scale);
        if (width <= 0 || height <= 0) return; // Not laid out yet.
        double docWidth = row["width"]!.GetValue<double>();
        double docHeight = row["height"]!.GetValue<double>();
        if (board != null) (docWidth, docHeight) = (board.Width, board.Height);
        double zoom = manualZoom ?? Math.Min(2, Math.Min(CanvasArea.ActualWidth / docWidth, CanvasArea.ActualHeight / docHeight));
        var percent = $"{zoom:P0}";
        if (!Equals(ZoomLabel.Content, percent)) {
            ZoomLabel.Content = percent;
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(ZoomLabel, $"Zoom level, {percent}");
        }
        CanvasArea.Clip = new Microsoft.UI.Xaml.Media.RectangleGeometry {
            Rect = new Windows.Foundation.Rect(0, 0, CanvasArea.ActualWidth, CanvasArea.ActualHeight),
        };
        view = new ViewTransform {
            OffsetX = (CanvasArea.ActualWidth - docWidth * zoom) / 2 + panX,
            OffsetY = (CanvasArea.ActualHeight - docHeight * zoom) / 2 + panY,
            Zoom = zoom,
            PixelScale = scale,
        };
        view.OffsetX += (board?.Active.X ?? 0) * zoom;
        if (revealSelection) RevealLayer();
        var renderView = view;
        if (board != null) {
            renderView.OffsetX -= board.Active.X * zoom;
            Canvas.SetLeft(ActiveWidth, view.OffsetX - 3);
            Canvas.SetTop(ActiveWidth, view.OffsetY - 3);
            ActiveWidth.Width = board.Active.Width * zoom + 6;
            ActiveWidth.Height = board.Active.Height * zoom + 6;
            ActiveWidth.Visibility = Visibility.Visible;
        }
        // The pasteboard is transparent, so the canvas area's own background
        // shows through it, and the canvas matches the theme, light or dark.
        motionClock.FollowSettings(settings.AnimationsEnabled);
        double time = motionClock.Time;
#if CANVAS_BENCHMARK
        long started = Stopwatch.GetTimestamp();
#endif
        var (drew, motion, next) = DrawFrame(current, row["id"]!.ToString(), width, height, time, renderView);
#if CANVAS_BENCHMARK
        if (drew) BenchmarkFrame(started, width, height);
#endif
        if (!drew) {
            ClearCanvas();
            CanvasNote.Text = $"Couldn’t draw {row["name"]?.ToString()}.";
            CanvasNote.Visibility = Visibility.Visible;
            return;
        }
        CanvasNote.Visibility = Visibility.Collapsed;
        if (showRenderer) {
            string renderer = attachedChain == IntPtr.Zero ? "CPU" : "D3D";
            string title = $"{ProjectName.Text} — Screens [{renderer} {width}x{height}]";
            if (Title != title) Title = title;
        }
        if (layout) PositionReadingOrder();
        ShowOutline();
        // Something in view moves: draw again when the core says the canvas will
        // look different then, and no more often than that.
        motionTimer.Stop();
        if (motion == 3 && motionClock.Running) { // The core's MOTION_IN_VIEW.
            double delay = Math.Max(next - motionClock.Time, 0);
            motionTimer.Interval = TimeSpan.FromSeconds(Math.Max(delay, 0.001));
            motionTimer.Start();
        }
        if (gpu == GpuState.WaitingForFrame) {
            gpu = GpuState.Preparing;
            _ = PrepareGpuAsync(current, row["id"]!.ToString(), board?.RenderKey ?? breakpoint, state, width, height, renderView);
        }
    }

    async Task PrepareGpuAsync(Core current, string screen, string? bp, string? selectedState,
        int width, int height, ViewTransform initialView) {
        bool ready = await Task.Run(() => current.PrepareGpu(screen, bp, selectedState, width, height, initialView));
        if (closed || core != current) return;
        if (!ready) {
            gpu = GpuState.Disabled;
            return;
        }
        gpu = GpuState.Ready;
        // The user may have edited, switched screens or resized during setup.
        // Only present the current design, keeping the bitmap until attachment.
        if (design != null) DrawCanvas(layout: true);
    }

    void AttachChain(IntPtr chain) {
        if (chain == attachedChain) return;
#if CANVAS_BENCHMARK
        if (rejectAttachment && chain != IntPtr.Zero) throw new COMException("Simulated panel failure");
#endif
        try {
            GpuCanvas.As<ISwapChainPanelNative>().SetSwapChain(chain);
        } catch (COMException) when (chain == IntPtr.Zero) {
            // A lost device can also refuse detachment. Still hide the panel.
        }
        attachedChain = chain;
        GpuCanvas.Visibility = chain == IntPtr.Zero ? Visibility.Collapsed : Visibility.Visible;
    }

    (bool drew, int motion, double next) DrawFrame(Core current, string screen, int width, int height, double time, ViewTransform renderView) {
        var widthName = board?.RenderKey ?? breakpoint;
        if (gpu == GpuState.Ready) {
            try {
                var frame = current.RenderGpu(screen, widthName, state, width, height, renderView, time, AttachChain, RenderModes, locale, CanvasColor);
                if (frame.drew) {
                    if (canvasBitmap != null) ClearBitmap();
                    return frame;
                }
            } catch (Exception error) when (error is COMException or InvalidCastException) {
                Debug.WriteLine(error);
            }
            // A missing adapter or lost device should not interrupt editing.
            gpu = GpuState.Disabled;
            AttachChain(IntPtr.Zero);
        }
        EnsureCanvasBitmap(width, height);
        var result = current.Render(screen, widthName, state, canvasPixels!, width, height, renderView, CanvasColor, time, RenderModes, locale);
        if (result.drew) ShowCanvasPixels();
        return result;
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
        AttachChain(IntPtr.Zero);
        ReadingOrder.Children.Clear();
        ReviewMarks.Children.Clear();
        CommentPins.Children.Clear();
        Handle.Visibility = Outline.Visibility = Visibility.Collapsed;
        ClearBitmap();
        motionTimer.Stop();
    }

    void ClearBitmap() {
        CanvasImage.Source = null;
        canvasBitmap = null;
        canvasStream?.Dispose();
        canvasStream = null;
        canvasPixels = null;
        CanvasImage.Visibility = Visibility.Collapsed;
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
        if (current is null || reading || busy) return;
        reading = true;
        try {
            var reply = await Task.Run(() => current.Call(
                """{"cmd":"reload_if_changed","track":true,"later":true}"""));
            if (current != core) return; // Another project was opened meanwhile.
            if (reply["changed"]?.GetValue<bool>() == true) {
                outsideVersion++;
                await ShowProjectAsync();
            }
            if (reply["pending"]?.GetValue<bool>() != true) return;
            // Files changed while the core looked: read them again on a
            // background thread and hand them over. When one can't be read,
            // such as while an agent is writing it, the next tick tries again.
            bool fonts = reply["fonts"]?.GetValue<bool>() == true;
            var taken = await Task.Run(() => current.Take(Core.Read(current.Root, fonts)));
            if (current == core && taken?["changed"]?.GetValue<bool>() == true) {
                outsideVersion++;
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
