using System.Text.Json.Nodes;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Screens.Models;
using Windows.Foundation;

namespace Screens;

// Keep native keyboard and automation Invoke. A pointer activates only
// after release, so a drag cannot also open the screen.
sealed partial class MapButton : Button {
    public Action ArrangeItem = null!;
    public Action<PointerRoutedEventArgs> Begin = null!;
    protected override void OnPointerPressed(PointerRoutedEventArgs e) {
        if (!e.GetCurrentPoint(this).Properties.IsLeftButtonPressed) { base.OnPointerPressed(e); return; }
        Focus(FocusState.Pointer);
        Begin(e);
        e.Handled = true;
    }
}

public partial class MainWindow {
    bool InOverview => OverviewPane.Visibility == Visibility.Visible;
    int mapVersion;
    string? mapFocus;
    bool fitMap;
    MapButton? capturedTile;

    void Overview(object sender, RoutedEventArgs e) {
        CloseSystem();
        if (InOverview) { ExitOverview(sender, e); return; }
        CancelGesture();
        CanvasArea.Visibility = LayoutBar.Visibility = Tools.Visibility = Visibility.Collapsed;
        OverviewPane.Visibility = Visibility.Visible;
        // The overview has its own transform and always opens on base designs.
        if (comparePlatforms || ShowWidths.IsChecked == true || breakpoint != null || state != null)
            ShowScreen(true);
        else UpdatePlatforms();
        OverviewClose.Focus(FocusState.Keyboard);
        fitMap = true;
        mapFocus = null;
        RefreshOverview();
    }

    void CloseOverview() {
        if (!InOverview) return;
        CancelMapDrag();
        mapVersion++;
        OverviewPane.Visibility = Visibility.Collapsed;
        CanvasArea.Visibility = Visibility.Visible;
        UpdateBreakpointStrip();
        if (core != null && design != null) RefreshThumbnails(revision, core);
        RequestCanvasDraw();
    }

    void ExitOverview(object sender, RoutedEventArgs e) {
        CloseOverview();
        ScreenList.Focus(FocusState.Keyboard);
    }

    void OverviewSize(object sender, SizeChangedEventArgs e) {
        if (InOverview && fitMap) FitOverview(sender, e);
    }

    void FitOverview(object sender, RoutedEventArgs e) {
        fitMap = true;
        if (MapCanvas.Width > 0 && MapCanvas.Height > 0)
            MapScroll.ChangeView(0, 0, (float)Math.Clamp(Math.Min(MapScroll.ActualWidth / MapCanvas.Width,
                MapScroll.ActualHeight / MapCanvas.Height), .1, 1), true);
    }

    void GrowOverview(object sender, RoutedEventArgs e) => ZoomOverview(1.4f);
    void ShrinkOverview(object sender, RoutedEventArgs e) => ZoomOverview(1 / 1.4f);
    void ZoomOverview(float factor) {
        fitMap = false;
        MapScroll.ChangeView(null, null, Math.Clamp(MapScroll.ZoomFactor * factor, .1f, 5f), true);
    }

    bool CancelMapDrag() {
        if (capturedTile == null) return false;
        var tile = capturedTile;
        capturedTile = null;
        MapLine.Visibility = Visibility.Collapsed;
        tile.ReleasePointerCaptures();
        return true;
    }

    async void RefreshOverview() {
        int version = ++mapVersion;
        CancelMapDrag();
        try {
            var reply = await SessionAsync(new { cmd = "all_screens" });
            if (version != mapVersion || closed) return;
            var map = new OverviewMap(reply, screens);
            var previews = new List<(Image Image, MapItem Item)>();
            MapCanvas.Children.Clear();
            MapCanvas.Children.Add(MapLine);
            const double scale = .5;
            double left = map.Items.Select(i => i.Box.X).DefaultIfEmpty().Min() - 80;
            double top = map.Items.Select(i => i.Box.Y).DefaultIfEmpty().Min() - 100;
            MapCanvas.Width = (map.Items.Select(i => i.Right).DefaultIfEmpty().Max() - left + 80) * scale;
            MapCanvas.Height = (map.Items.Select(i => i.Bottom).DefaultIfEmpty().Max() - top + 100) * scale;
            void Position(FrameworkElement element, CanvasBox box) {
                element.Width = Math.Max(8, box.Width * scale);
                element.Height = Math.Max(8, box.Height * scale);
                Canvas.SetLeft(element, (box.X - left) * scale);
                Canvas.SetTop(element, (box.Y - top) * scale);
            }
            MapButton? restore = null;
            foreach (var item in map.Items) {
                bool area = item.Kind == "sections";
                var section = sections.FirstOrDefault(s => s!["id"]!.ToString() == (area ? item.Id : item.Section));
                var note = item.Kind == "notes" ? section!["notes"]!.AsArray().Single(n => n!["id"]!.ToString() == item.Id) : null;
                var row = item.Kind == "screens" ? screens.Single(s => s.Id == item.Id) : null;
                var title = row?.Label ?? note?["text"]?.ToString() ?? $"{section!["name"]} · Arrange";
                var label = new TextBlock { Text = title, FontSize = 20, TextWrapping = TextWrapping.Wrap };
                var tile = new MapButton { Content = label, Padding = new Thickness(4),
                    VerticalContentAlignment = VerticalAlignment.Top, HorizontalContentAlignment = HorizontalAlignment.Left };
                Position(tile, item.Box);
                if (row != null) {
                    var image = new Image { Width = tile.Width - 8, Height = Math.Max(1, tile.Height - 48) };
                    tile.Content = Panel(label, image);
                    previews.Add((image, item));
                }
                AutomationProperties.SetName(tile, title);
                AutomationProperties.SetAutomationId(tile, item.Key);
                AutomationProperties.SetHelpText(tile, "Enter to open. Ctrl+M to arrange.");
                ToolTipService.SetToolTip(tile, title + " · Ctrl+M to arrange");
                void Open() => RunAction(() => row != null ? Jump(row.Id) :
                    note != null ? EditNote(section!, note) : SectionActions(section!));
                tile.ArrangeItem = () => {
                    if (row == null) Open();
                    else RunAction(() => MoveScreen(row, stay: true, alone: true));
                };
                var menu = new MenuFlyout();
                menu.Items.Add(MenuItem("Arrange…", tile.ArrangeItem));
                tile.ContextFlyout = menu;
                tile.Click += (_, _) => Open();
                tile.GotFocus += (_, _) => {
                    mapFocus = item.Key;
                    if (tile.FocusState == FocusState.Keyboard) tile.StartBringIntoView();
                };
                if (mapFocus == item.Key) restore = tile;
                MapCanvas.Children.Add(tile);

                Point start = default;
                uint pointer = 0;
                bool moved = false;
                tile.Begin = e => {
                    if (busy || capturedTile != null || !tile.CapturePointer(e.Pointer)) return;
                    capturedTile = tile;
                    pointer = e.Pointer.PointerId;
                    start = e.GetCurrentPoint(MapCanvas).Position;
                    moved = false;
                };
                bool Owns(PointerRoutedEventArgs e) => capturedTile == tile && pointer == e.Pointer.PointerId;
                MapDrop? Target(PointerRoutedEventArgs e) {
                    var p = e.GetCurrentPoint(MapCanvas).Position;
                    moved |= Math.Max(Math.Abs(p.X - start.X), Math.Abs(p.Y - start.Y)) * MapScroll.ZoomFactor >= 4;
                    return moved ? map.Drop(item, left + p.X / scale, top + p.Y / scale,
                        (p.Y - start.Y) / scale, note?["text"]?.ToString()) : null;
                }
                tile.PointerMoved += (_, e) => {
                    if (!Owns(e)) return;
                    var drop = Target(e);
                    MapLine.Visibility = drop == null ? Visibility.Collapsed : Visibility.Visible;
                    if (drop != null) Position(MapLine, drop.Line);
                };
                tile.PointerCaptureLost += (_, e) => { if (Owns(e)) CancelMapDrag(); };
                tile.PointerCanceled += (_, e) => { if (Owns(e)) CancelMapDrag(); };
                tile.PointerReleased += (_, e) => {
                    if (!Owns(e)) return;
                    var drop = Target(e);
                    CancelMapDrag();
                    if (drop != null) RunAction(() => WriteAsync(drop.Command));
                    else if (!moved) Open();
                };
            }
            MapCanvas.UpdateLayout();
            if (fitMap) FitOverview(this, new RoutedEventArgs());
            restore?.Focus(FocusState.Keyboard);
            foreach (var (image, item) in previews) {
                if (closed || version != mapVersion) break;
                image.Source = (await Thumbnail(item.Id, Math.Min(scale, 512 / Math.Max(item.Box.Width, item.Box.Height)))).Source;
            }
        } catch (Exception error) {
            if (!closed && version == mapVersion) Status.Text = error.Message;
        }
    }
}
