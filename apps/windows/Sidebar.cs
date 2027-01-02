using System.Text.Json;
using System.Text.Json.Nodes;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Screens.Models;

namespace Screens;

public partial class MainWindow {
    List<ScreenRow> screens = [];
    JsonNode? design;
    string? breakpoint, state, layerId;
    ViewTransform view;
    bool binding;
    int revision;
    const string Ideas = ":explorations";
    const string Unfiled = ":unfiled";
    string? libraryPath;
    string[] availableWidths = [];
    bool strictTokens;

    static string? Selected(ComboBox box) => (box.SelectedItem as Choice)?.Id;

    static void Choose(ComboBox box, IEnumerable<Choice> source, string? id) {
        var choices = source.ToList();
        box.ItemsSource = choices;
        box.SelectedItem = choices.FirstOrDefault(item => item.Id == id) ?? choices.FirstOrDefault();
    }

    void ResetSelection() {
        comparePlatforms = false;
        ShowWidths.IsChecked = false;
        previousSelection = null;
        UsageBack.Visibility = Visibility.Collapsed;
        CloseSystem();
        CloseOverview();
        ShowSectionPane(false);
        locale = null;
        modes.Clear();
        explicitModes.Clear();
        LibrarySearch.Text = "";
        LayersTab.IsChecked = DesignTab.IsChecked = true;
        binding = true;
        SectionList.ItemsSource = ScreenList.ItemsSource = null;
        binding = false;
        ClearDesign();
    }

    void ShowSections(JsonNode project) {
        CloseSystem();
        UpdateCanvasColors(project["canvas"]);
        UpdateSystem(project);
        if (LibraryTab.IsChecked == true) RefreshLibrary();
        strictTokens = project["strictTokens"]?.GetValue<bool>() == true;
        availableWidths = project["breakpoints"]!.AsArray().Select(p => p!["name"]!.ToString()).ToArray();
        libraryPath = project["designSystem"]?["library"]?["path"]?.ToString();
        sections = project["sections"]!.AsArray();
        screens = project["screens"]!.AsArray().Select(row => SidebarRow(row!)).ToList();
        var choices = new List<Choice> { new(null, "All screens") };
        foreach (var section in project["sections"]!.AsArray()) {
            choices.Add(new(section!["id"]!.ToString(), section["name"]!.ToString()));
        }
        if (choices.Count > 1 && screens.Any(row => row.Section is null)) choices.Add(new(Unfiled, "Unsectioned"));
        var ideas = project["explorations"]!.AsArray();
        if (ideas.Count > 0) {
            choices.Add(new(Ideas, "Explorations"));
            screens.AddRange(ideas.Select(row => SidebarRow(row!)));
        }
        binding = true;
        SectionList.Visibility = choices.Count > 1 ? Visibility.Visible : Visibility.Collapsed;
        platformRows = new(screens, preferences.Combine);
        ChooseLanguages(project);
        Choose(SectionList, choices, Selected(SectionList));
        binding = false;
        ShowScreens();
        if (SectionToggle.IsChecked == true) PopulateSections();
        if (InOverview) RefreshOverview();
    }

    void SectionSelected(object sender, SelectionChangedEventArgs e) {
        if (!binding) ShowScreens();
    }

    ScreenRow? CurrentScreen => (ScreenList.SelectedItem as SidebarEntry)?.Screen;

    bool ScreenListFocused => FocusManager.GetFocusedElement(Content.XamlRoot) is DependencyObject focused &&
        Ancestor<ListView>(focused) == ScreenList;

    void ShowScreens() {
        var previous = CurrentScreen?.Id;
        bool focused = ScreenListFocused;
        binding = true;
        BindScreens(previous);
        binding = false;
        ShowScreen(previous != CurrentScreen?.Id);
        if (focused) FocusScreen();
    }

    void FocusScreen() {
        ScreenList.UpdateLayout();
        if (ScreenList.SelectedItem is { } entry && ScreenList.ContainerFromItem(entry) is ListViewItem item)
            item.Focus(FocusState.Keyboard);
        else ScreenList.Focus(FocusState.Keyboard);
    }

    void BindScreens(string? previous) {
        var filter = Selected(SectionList);
        var rows = screens.Where(platformRows.First).Where(row => filter switch {
            null => true,
            Ideas => row.IsExploration,
            Unfiled => !row.IsExploration && row.Section is null,
            var section => row.Section == section,
        }).Select(row => new SidebarEntry(platformRows.Open(row, previous, preferences), platformRows.Label(row))).ToList();
        ScreenList.ItemsSource = rows;
        ScreenList.SelectedItem = rows.FirstOrDefault(row => row.Screen.Id == previous) ?? rows.FirstOrDefault();
        if (ScreenList.SelectedItem != null) ScreenList.ScrollIntoView(ScreenList.SelectedItem);
    }

    void ScreenSelected(object sender, SelectionChangedEventArgs e) {
        if (!binding) { CloseSystem(); CloseOverview(); ShowScreen(true); }
    }

    void ShowScreen(bool changed, bool switching = false) {
        if (changed) {
            if (!switching) comparePlatforms = false;
            ShowWidths.IsChecked = false;
            if (!comparePlatforms) ResetView();
            breakpoint = layerId = null;
            state = switching ? CurrentScreen?.StateFor(state) : null;
            ResetPlayback();
        }
        binding = true;
        States.ItemsSource = null;
        if (CurrentScreen is ScreenRow row) {
            Choose(Breakpoints, row.Breakpoints(), breakpoint);
            breakpoint = Selected(Breakpoints);
        } else {
            Breakpoints.ItemsSource = null;
        }
        binding = false;
        LoadDesign();
    }

    void LayoutSelected(object sender, SelectionChangedEventArgs e) {
        if (binding) return;
        if (ReferenceEquals(sender, Breakpoints)) comparePlatforms = false;
        if (!comparePlatforms && ShowWidths.IsChecked != true) ResetView();
        SelectTool.IsChecked = true;
        breakpoint = Selected(Breakpoints);
        state = Selected(States);
        ResetPlayback();
        LoadDesign();
    }

    void ClearDesign() {
        CancelGesture();
        InlinePanel.Visibility = Visibility.Collapsed;
        Tools.IsEnabled = false;
        document = null;
        board = null;
        ActiveWidth.Visibility = Visibility.Collapsed;
        inspection = null;
        marks = [];
        Checks.Children.Clear();
        ChecksTab.Content = "Checks";
        SpacingHandles.Children.Clear();
        OrderSummary.Text = "";
        revision++;
        design = null;
        Layers.ItemsSource = null;
        Inspect(null);
        Diagnostics.Text = "";
        ClearCanvas();
        CanvasNote.Visibility = Visibility.Visible;
    }

    // A slow screen reply must never populate the inspector for a later selection.
    async void LoadDesign(string? focusField = null) {
        if (breakpoint != null || platformRows.Versions(CurrentScreen).Length == 0) comparePlatforms = false;
        UpdateBreakpointStrip();
        var resume = resumePoints;
        resumePoints = null;
        var previous = FocusManager.GetFocusedElement(Content.XamlRoot);
        var focused = previous as ReadingTarget;
        if (focusField != null) {
            if (focusField.StartsWith("Edit.a11y.")) AccessibilityTab.IsChecked = true;
            else DesignTab.IsChecked = true;
        }
        string? field = focusField ?? (previous is Button b && (Fields.Children.Contains(b) || AccessibilityFields.Children.Contains(b))
            ? Microsoft.UI.Xaml.Automation.AutomationProperties.GetAutomationId(b) : null);
        ClearDesign();
        var fallback = FocusManager.GetFocusedElement(Content.XamlRoot);
        var current = core;
        if (current is null || CurrentScreen is not ScreenRow row) {
            CanvasNote.Text = "No screens in this view.";
            Status.Text = "";
            return;
        }
        CanvasNote.Text = "Loading…";
        var request = JsonSerializer.Serialize(new { cmd = "screen", screen = row.Id, breakpoint, state, modes, locale, asShown = true });
        int pending = revision;
        try {
            var reply = await Task.Run(() => current.Call(request));
            if (pending != revision || current != core) return;
            if (row.Outside && outside?["group"] is JsonNode group) {
                var changed = await CallAsync(current, new { cmd = "outside_layers", group = group["id"],
                    screen = row.Id, breakpoint, state, modes });
                if (pending != revision || current != core) return;
                marks = changed["layers"]!.AsArray();
            }
            if (comparePlatforms || ShowWidths.IsChecked == true) {
                var frames = await CallAsync(current, new { cmd = "board", screen = row.Id, platforms = comparePlatforms });
                if (pending != revision || current != core) return;
                board = new WidthBoard(frames["frames"]!.AsArray(), comparePlatforms ? row.Id : breakpoint, comparePlatforms);
            }
            design = reply["screen"]!;
            inspection = reply;
            document = new CanvasDocument(reply["document"]!, design);
            Tools.IsEnabled = true;
            binding = true;
            Choose(States, ScreenRow.States(reply), state);
            state = Selected(States);
            binding = false;
            RefreshThumbnails(pending, current);
            var rows = LayerRow.Flatten(design).ToList();
            Layers.ItemsSource = rows;
            var order = ReadingEntry.From(reply, rows).ToList();
            SetReadingOrder(order);
            OrderSummary.Text = string.Join("\n", order.Select((r, i) => $"{i + 1}. {r.Name} · {r.Role}"));
            Layers.SelectedItem = rows.FirstOrDefault(r => r.Kind != "screen" && r.Id == layerId) ?? rows[0];
            Layers.ScrollIntoView(Layers.SelectedItem);
            // A reload replaces the controls. Respect any navigation during the read.
            if (focused != null && FocusManager.GetFocusedElement(Content.XamlRoot) == fallback) {
                var targets = ReadingOrder.Children.Cast<ReadingTarget>().Where(t => t.Entry.Layer.Id == layerId);
                var target = targets.FirstOrDefault(t => t.Entry.Id == focused.Entry.Id) ?? targets.FirstOrDefault();
                if (target != null) target.Focus(FocusState.Keyboard);
                else Layers.Focus(FocusState.Keyboard);
            }
            var diagnostics = reply["diagnostics"]!.AsArray();
            var count = diagnostics.Count == 1 ? "1 diagnostic" : $"{diagnostics.Count} diagnostics";
            Status.Text = (comparePlatforms ? "All platforms · Editing " : "") + $"{platformRows.Title(row)}    {design["width"]} × {design["height"]}    {rows.Count - 1} layers    {count}" +
                (outside == null ? "" : $" · {outsideSummary}");
            ShowChecks(diagnostics);
            if (field != null && FocusManager.GetFocusedElement(Content.XamlRoot) == fallback) {
                var restored = Fields.Children.Concat(AccessibilityFields.Children).OfType<Button>().FirstOrDefault(button =>
                    Microsoft.UI.Xaml.Automation.AutomationProperties.GetAutomationId(button) == field);
                if (restored != null) {
                    // A row near the end of the inspector has no scroll bounds
                    // until WinUI measures the replacement controls.
                    InspectorScroll.UpdateLayout();
                    restored.Focus(FocusState.Keyboard);
                    restored.StartBringIntoView();
                } else Details.Focus(FocusState.Keyboard);
            }
            RequestCanvasDraw();
            if (resume is { } point && layerId == point.Node) await OpenPoints(point.Node, point.Index);
        } catch (Exception error) {
            binding = false;
            if (pending != revision || current != core) return;
            ClearDesign();
            CanvasNote.Text = "Couldn’t load the screen.";
            Status.Text = error.Message;
        }
    }

    void LayerSelected(object sender, SelectionChangedEventArgs e) {
        if (Layers.SelectedItem is not LayerRow layer) return;
        if (pathPoints.Length > 0 && layer.Id != layerId) ResetDrawing();
        layerId = layer.Kind == "screen" ? null : layer.Id;
        Inspect(layer);
        revealSelection = !selectingAtPoint && layerId != null;
        if (revealSelection && HasCanvas) DrawCanvas(true);
        else ShowOutline();
        try {
            core?.Call(JsonSerializer.Serialize(new {
                cmd = "publish_state", screen = design?["id"]?.ToString(), breakpoint, state,
                selection = layerId is null ? Array.Empty<string>() : new[] { layerId }, active = true,
            }));
        } catch (CoreException error) {
            Status.Text = error.Message;
        }
    }

    void SelectAt(Windows.Foundation.Point point) {
        if (core is null || design is null || !HasCanvas) return;
        var (x, y) = view.Document(point.X, point.Y);
        try {
            var hit = core.Call(JsonSerializer.Serialize(new {
                cmd = "hit", screen = design["id"]!.ToString(), breakpoint, state, modes, locale, asShown = true,
                slack = Math.Max(3, 3 / view.Zoom),
                x, y,
            }));
            var id = hit["node"]?.ToString();
            selectingAtPoint = true;
            Layers.SelectedItem = Layers.Items.Cast<LayerRow>()
                .FirstOrDefault(r => r.Id == id && r.Kind != "screen") ?? Layers.Items[0];
            Layers.ScrollIntoView(Layers.SelectedItem);
        } catch (CoreException error) {
            Status.Text = error.Message;
        } finally {
            selectingAtPoint = false;
        }
    }

    void ShowOutline() {
        SpacingHandles.Children.Clear();
        DrawReviewMarks();
        DrawPoints();
        Handle.Visibility = Outline.Visibility = Visibility.Collapsed;
        if (!HasCanvas || Layers.SelectedItem is not LayerRow layer || layer.Node["rect"] is not JsonNode rect) return;
        double Scaled(string key) => rect[key]!.GetValue<double>() * view.Zoom;
        var at = view.CanvasPoint(CanvasDocument.Number(rect, "x"), CanvasDocument.Number(rect, "y"));
        Canvas.SetLeft(Outline, at.X);
        Canvas.SetTop(Outline, at.Y);
        Outline.Width = Math.Max(2, Scaled("w"));
        Outline.Height = Math.Max(2, Scaled("h"));
        Outline.Visibility = Visibility.Visible;
        ShowSlots(layer);
        ShowSpacing();
        if (Editable && BaseDesign) {
            Canvas.SetLeft(Handle, Canvas.GetLeft(Outline) + Outline.Width - 5);
            Canvas.SetTop(Handle, Canvas.GetTop(Outline) + Outline.Height - 5);
            Handle.Visibility = Visibility.Visible;
        }
    }
}
