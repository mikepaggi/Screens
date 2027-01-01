using System.Text.Json.Nodes;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Screens.Models;
using Windows.Foundation;
using Windows.System;
using static Screens.Models.CanvasDocument;

namespace Screens;

public partial class MainWindow {
    CanvasDocument? document;
    WidthBoard? board;
    bool Editable => layerId != null && document?.Source(layerId) != null;
    bool BaseDesign => breakpoint == null && state == null;
    double? manualZoom;
    double panX, panY;
    bool revealSelection, selectingAtPoint;

    // Keep a new keyboard or sidebar selection in view. A pointer press must
    // leave the transform alone until the gesture ends.
    void RevealLayer() {
        revealSelection = false;
        if ((Layers.SelectedItem as LayerRow)?.Node["rect"] is not JsonNode rect) return;
        var at = view.CanvasPoint(Number(rect, "x"), Number(rect, "y"));
        double dx = ViewTransform.Reveal(at.X, Number(rect, "w") * view.Zoom, CanvasArea.ActualWidth);
        double dy = ViewTransform.Reveal(at.Y, Number(rect, "h") * view.Zoom, CanvasArea.ActualHeight);
        view.OffsetX += dx;
        view.OffsetY += dy;
        panX += dx;
        panY += dy;
    }
    Point Center => new(CanvasArea.ActualWidth / 2, CanvasArea.ActualHeight / 2);
    Point ToDocument(Point point) {
        var (x, y) = view.Document(point.X, point.Y);
        return new Point(x, y);
    }
    void ResetView() { manualZoom = null; panX = panY = 0; }
    void FitCanvas(object sender, RoutedEventArgs e) { if (InOverview) { FitOverview(sender, e); return; } ResetView(); DrawCanvas(true); }
    Point ZoomAnchor => Outline.Visibility == Visibility.Visible
        ? new Point(Canvas.GetLeft(Outline) + Outline.Width / 2, Canvas.GetTop(Outline) + Outline.Height / 2)
        : Center;
    void ActualSize(object sender, RoutedEventArgs e) => Zoom(1, ZoomAnchor);

    void Zoom(double zoom, Point anchor) {
        if (!HasCanvas || drag != null || drawingPointer != null) return;
        manualZoom = Math.Clamp(zoom, 0.02, 32);
        double factor = manualZoom.Value / view.Zoom;
        panX = (anchor.X - Center.X) * (1 - factor) + panX * factor;
        panY = (anchor.Y - Center.Y) * (1 - factor) + panY * factor;
        DrawCanvas(true);
    }

    void CanvasWheel(object sender, PointerRoutedEventArgs e) {
        if (InlinePanel.Visibility == Visibility.Visible) return;
        var point = e.GetCurrentPoint(CanvasArea);
        Zoom(view.Zoom * Math.Pow(1.2, point.Properties.MouseWheelDelta / 120.0), point.Position);
        e.Handled = true;
    }

    CanvasGesture? drag;
    void CancelGesture() {
        ResetDrawing();
        activeGrip = null;
        if (drag is { Mode: Operation.Pan } g) {
            panX = g.PanX;
            panY = g.PanY;
            RequestCanvasDraw();
        }
        drag?.Cancel();
        drag = null;
        Preview.Visibility = InsertLine.Visibility = Visibility.Collapsed;
        CanvasArea.ReleasePointerCaptures();
    }

    void CaptureLost(object sender, PointerRoutedEventArgs e) {
        if (drag?.Pointer == e.Pointer.PointerId || drawingPointer == e.Pointer.PointerId) CancelGesture();
    }

    void CanvasPress(object sender, PointerRoutedEventArgs e) {
        if (busy || drag != null || !HasCanvas || document == null || InlinePanel.Visibility == Visibility.Visible) return;
        var current = e.GetCurrentPoint(CanvasArea);
        var buttons = current.Properties;
        if (!buttons.IsLeftButtonPressed && !buttons.IsMiddleButtonPressed) return;
        var start = current.Position;
        if (board != null && buttons.IsLeftButtonPressed && !Down(VirtualKey.Space)) {
            var local = ToDocument(start);
            int index = board.Hit(local.X, local.Y);
            if (index >= 0 && board.Platforms && board.Screen(index) != document.Screen) {
                SwitchPlatform(board.Screen(index));
                return;
            }
            if (index >= 0 && !board.Platforms && index != Breakpoints.SelectedIndex) {
                Breakpoints.SelectedIndex = index;
                return;
            }
        }
        if (Drawing && buttons.IsLeftButtonPressed) { StartDrawing(e, ToDocument(start)); return; }
        CanvasBox box = default;
        Operation mode;
        if (buttons.IsMiddleButtonPressed || Down(VirtualKey.Space)) mode = Operation.Pan;
        else if (CommentTool.IsChecked == true) {
            var at = ToDocument(start);
            if (at.X < 0 || at.Y < 0 || at.X > Number(design!, "width") || at.Y > Number(design!, "height")) return;
            mode = Operation.Comment;
        }
        else if (SelectTool.IsChecked != true) mode = FrameTool.IsChecked == true ? Operation.Frame : Operation.Text;
        else if (e.OriginalSource is Border { Tag: Grip grip }) {
            if (CanvasArea.CapturePointer(e.Pointer)) {
                activeGrip = grip;
                drag = new(e.Pointer.PointerId, Operation.Spacing, start.X, start.Y, box, layerId, panX, panY);
            }
            return;
        }
        else {
            bool resize = Handle.Visibility == Visibility.Visible &&
                Math.Abs(start.X - Canvas.GetLeft(Handle) - 5) <= 9 && Math.Abs(start.Y - Canvas.GetTop(Handle) - 5) <= 9;
            if (!resize) SelectAt(start);
            if (!Editable || Outline.Visibility != Visibility.Visible) return;
            mode = resize ? Operation.Resize : Operation.Move;
            box = new(Canvas.GetLeft(Outline), Canvas.GetTop(Outline), Outline.Width, Outline.Height);
        }
        if (CanvasArea.CapturePointer(e.Pointer))
            drag = new(e.Pointer.PointerId, mode, start.X, start.Y, box, layerId, panX, panY);
    }

    void CanvasMove(object sender, PointerRoutedEventArgs e) {
        if (drawingPointer == e.Pointer.PointerId) { ContinueDrawing(e, false); return; }
        if (drag is not CanvasGesture g || g.Pointer != e.Pointer.PointerId) return;
        var end = e.GetCurrentPoint(CanvasArea).Position;
        if (activeGrip is Grip grip) {
            try {
                var snap = InspectorScope.Snap(core!, grip.Field, SpacingValue(grip, g, end), strictTokens, modes);
                Status.Text = $"{grip.Field} · {snap.Value} · {snap.Points} pt · Escape cancels";
            } catch (CoreException error) {
                CancelGesture();
                Status.Text = error.Message;
            }
            return;
        }
        if (g.Mode == Operation.Pan) {
            panX = g.PanX + end.X - g.StartX;
            panY = g.PanY + end.Y - g.StartY;
            DrawCanvas(true);
            return;
        }
        var box = g.Preview(end.X, end.Y);
        Canvas.SetLeft(Preview, box.X);
        Canvas.SetTop(Preview, box.Y);
        Preview.Width = box.Width;
        Preview.Height = box.Height;
        Preview.Visibility = Visibility.Visible;
        InsertLine.Visibility = Visibility.Collapsed;
        if (g.Mode == Operation.Comment) return;
        var p = g.Mode == Operation.Move ? end : new Point(box.X, box.Y);
        var local = ToDocument(p);
        if (state == null && g.Mode != Operation.Resize &&
            document?.Insertion(local.X, local.Y, g.Mode == Operation.Move ? g.Id : null) is { } drop) {
            var line = drop.Line;
            var a = view.CanvasPoint(line.X, line.Y);
            Canvas.SetLeft(InsertLine, a.X - 2);
            Canvas.SetTop(InsertLine, a.Y - 2);
            InsertLine.Width = Math.Max(5, line.Width * view.Zoom);
            InsertLine.Height = Math.Max(5, line.Height * view.Zoom);
            InsertLine.Visibility = Visibility.Visible;
        }
    }

    void CanvasRelease(object sender, PointerRoutedEventArgs e) {
        if (drawingPointer == e.Pointer.PointerId) { ContinueDrawing(e, true); return; }
        if (drag is not CanvasGesture g || g.Pointer != e.Pointer.PointerId || document == null) return;
        var end = e.GetCurrentPoint(CanvasArea).Position;
        drag = null;
        CanvasArea.ReleasePointerCapture(e.Pointer);
        Preview.Visibility = InsertLine.Visibility = Visibility.Collapsed;
        if (g.FinishPin(view, end.X, end.Y) is { } pin) {
            SelectTool.IsChecked = true;
            RunAction(() => AddComment(document.Screen, null, pin));
            return;
        }
        if (activeGrip is Grip grip) {
            activeGrip = null;
            double value = SpacingValue(grip, g, end);
            if (g.Id == layerId && value != grip.Start) RunAction(async () => {
                var snap = InspectorScope.Snap(core!, grip.Field, value, strictTokens, modes);
                if (snap.Points != grip.Start) await WriteAsync(Scope.Edit(g.Id!, grip.Field, snap.Value));
            });
            ShowOutline();
            return;
        }
        if (g.Mode == Operation.Pan || g.Id != layerId) return;
        if (g.Mode is Operation.Frame or Operation.Text) {
            var box = g.Preview(end.X, end.Y);
            double w = Math.Round(box.Width / view.Zoom), h = Math.Round(box.Height / view.Zoom);
            Place(ToDocument(new Point(box.X, box.Y)), w, h);
            return;
        }
        if (g.Finish(document, view, end.X, end.Y, breakpoint, state) is object command)
            RunAction(() => WriteAsync(command));
    }

    void MoveLayer(double dx, double dy) => RunAction(() => WriteAsync(new {
        cmd = "move", screen = document!.Screen, node = layerId, dx, dy, state, breakpoint, asShown = true,
    }));

    void ToolChanged(object sender, RoutedEventArgs e) {
        if (document == null) return;
        ResetDrawing();
        if (ReferenceEquals(sender, CommentTool)) {
            Status.Text = "Click to pin a point or drag an area. Enter comments on the selection. Escape cancels.";
            return;
        }
        if (Drawing) {
            Status.Text = PenTool.IsChecked == true ? "Click anchors or use arrows and Space. Enter finishes, C closes, Escape cancels." : "Drag a stroke. Escape cancels.";
            return;
        }
        Status.Text = ReferenceEquals(sender, SelectTool) ? "Select a layer or drag to move it." :
            "Click or drag on the canvas, or press Enter to place in the selected frame. Escape cancels.";
    }

    void Place(Point? origin = null, double width = 0, double height = 0) {
        if (document == null) return;
        if (state != null) { Status.Text = "Choose Default to draw new layers."; return; }
        bool frame = FrameTool.IsChecked == true;
        SelectTool.IsChecked = true;
        string? parent;
        Point at;
        if (origin is Point p) {
            at = p;
            parent = document.FrameAt(p.X, p.Y);
        } else {
            var source = document.Source(layerId);
            parent = source?["type"]?.ToString() == "frame" || (Layers.SelectedItem as LayerRow)?.Node["slot"] != null
                ? layerId : Parent(source);
            var r = Layers.Items.Cast<LayerRow>().FirstOrDefault(l => l.Id == parent)?.Node["rect"];
            at = r == null ? new Point(24, 24) : new Point(Number(r, "x") + 16, Number(r, "y") + 16);
        }
        bool drawn = width >= 4 && height >= 4;
        if (frame) RunAction(() => AddLayer(parent, at, drawn ? width : 200, drawn ? height : 120, null));
        else BeginText(null, parent, at, drawn ? width : 0);
    }

    async Task AddLayer(string? parent, Point at, double w, double h, string? text) {
        var doc = document!;
        var current = core!;
        var tokens = (await CallAsync(current, new { cmd = "tokens", modes }))["tokens"]!.AsArray();
        if (doc != document) return;
        string id = doc.Fresh(text == null ? "frame" : "text");
        var drop = doc.Insertion(at.X, at.Y, null);
        await WriteAsync(doc.Add(tokens, id, parent, at.X, at.Y, w, h, text, Heading.IsChecked == true,
            breakpoint, drop?.Parent == parent ? drop?.Index : null), id);
    }

    record TextEdit(string? Id, string? Parent, Point At, double Width);
    TextEdit? editing;
    void CanvasDouble(object sender, DoubleTappedRoutedEventArgs e) {
        if (!Drawing && InlinePanel.Visibility != Visibility.Visible) EditSelectedText();
    }

    void EditSelectedText() {
        if (document?.Source(layerId) is JsonNode source && source["type"]?.ToString() == "text" && (StringId(source) != null || locale != null)) {
            if (locale is "ar-XB" or "en-XA") Status.Text = "Test languages are read-only. Choose a project language to edit.";
            else if (StringId(source) is string id) RunAction(() => EditTranslation(id, locale));
            else Status.Text = "Choose the source language to edit this text or create a string.";
            return;
        }
        if (Editable && Layers.SelectedItem is LayerRow { Kind: "text" } row && row.Node["rect"] is JsonNode r)
            BeginText(row.Id, null, new Point(Number(r, "x"), Number(r, "y")), 0);
    }

    void BeginText(string? id, string? parent, Point at, double width) {
        editing = new(id, parent, at, width);
        InlineText.Text = id == null ? "" : ((LayerRow)Layers.SelectedItem).Node["text"]?["content"]?.ToString() ?? "";
        Heading.Visibility = id == null ? Visibility.Visible : Visibility.Collapsed;
        Heading.IsChecked = false;
        var anchor = view.CanvasPoint(at.X, at.Y);
        Canvas.SetLeft(InlinePanel, Math.Clamp(anchor.X, 0, Math.Max(0, CanvasArea.ActualWidth - 280)));
        Canvas.SetTop(InlinePanel, Math.Clamp(anchor.Y, 0, Math.Max(0, CanvasArea.ActualHeight - 90)));
        InlinePanel.Visibility = Visibility.Visible;
        // The pointer release which placed the editor can still move focus.
        // Wait until WinUI has finished routing it before accepting typing.
        DispatcherQueue.TryEnqueue(() => {
            if (closed || InlinePanel.Visibility != Visibility.Visible) return;
            InlineText.Focus(FocusState.Keyboard);
            InlineText.SelectAll();
        });
    }

    void CancelText(object sender, RoutedEventArgs e) {
        InlinePanel.Visibility = Visibility.Collapsed;
        LayersTab.IsChecked = true;
        Layers.Focus(FocusState.Keyboard);
    }

    void CommitText(object sender, RoutedEventArgs e) => RunAction(async () => {
        if (editing is not TextEdit edit || document == null) return;
        if (edit.Id == null) await AddLayer(edit.Parent, edit.At, edit.Width, 0, InlineText.Text);
        else await WriteAsync(new { cmd = "set", screen = document.Screen, node = edit.Id, field = "text",
            value = InlineText.Text, breakpoint, state, asShown = true, keepStrings = true }, edit.Id);
        LayersTab.IsChecked = true;
        Layers.Focus(FocusState.Keyboard);
    });
}
