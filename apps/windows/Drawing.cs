using System.Text.Json.Nodes;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Shapes;
using Screens.Models;
using Windows.Foundation;
using Windows.System;
using static Screens.Models.CanvasDocument;

namespace Screens;

public partial class MainWindow {
    readonly List<Point> stroke = [];
    PathPoint[] pathPoints = [];
    uint? drawingPointer;
    int activePoint;
    string? activeHandle;
    Point? pointerPosition, penCursor;
    bool Drawing => PenTool.IsChecked == true || PencilTool.IsChecked == true || pathPoints.Length > 0;

    void ResetDrawing() {
        drawingPointer = null;
        pointerPosition = null;
        activeHandle = null;
        penCursor = null;
        pathPoints = [];
        stroke.Clear();
        PathMarks.Children.Clear();
    }

    async Task OpenPoints(string node, int index = 0) {
        SelectTool.IsChecked = true;
        int pending = revision;
        var reply = await SessionAsync(new { cmd = "path", screen = document!.Screen, node, breakpoint, state, modes, locale, asShown = true });
        if (pending != revision || layerId != node) return;
        pathPoints = PathPoint.Read(reply).ToArray();
        if (pathPoints.Length == 0) return;
        activePoint = Math.Clamp(index, 0, pathPoints.Length - 1);
        DrawPoints();
        AnnouncePoint();
    }

    void AnnouncePoint() => Status.Text = $"{pathPoints[activePoint]} · Page Up/Down selects, arrows move, S smooths, K corners, Delete removes, Escape exits.";

    static Point Position(JsonNode node) => new(Number(node, "x"), Number(node, "y"));
    Point DisplayPoint(Point point) {
        var at = view.CanvasPoint(point.X, point.Y);
        return new(at.X, at.Y);
    }

    void DrawPoints() {
        PathMarks.Children.Clear();
        if (!Drawing) return;
        void Dot(Point p, bool selected, int size) {
            var dot = new Border { Width = size, Height = size, BorderThickness = new Thickness(2),
                Background = selected ? Handle.Background : Handle.BorderBrush,
                BorderBrush = selected ? Handle.BorderBrush : Handle.Background };
            Canvas.SetLeft(dot, p.X - size / 2);
            Canvas.SetTop(dot, p.Y - size / 2);
            PathMarks.Children.Add(dot);
        }
        if (penCursor is Point cursor) Dot(DisplayPoint(cursor), false, 14);
        if (stroke.Count > 0) {
            var line = new Polyline { Stroke = Handle.Background, StrokeThickness = 2 };
            PathMarks.Children.Add(line);
            foreach (var sample in stroke) {
                var p = DisplayPoint(sample);
                line.Points.Add(p);
                if (PenTool.IsChecked == true) Dot(p, true, 8);
            }
        }
        for (int i = 0; i < pathPoints.Length; ++i) {
            var anchor = pathPoints[i].Anchor;
            Point At(string? part, JsonNode value) => DisplayPoint(i == activePoint && activeHandle == part && pointerPosition is Point here ? here : Position(value));
            var a = At(null, anchor);
            if (i == activePoint) foreach (var part in new[] { "in", "out" }) {
                if (anchor[part] is not JsonNode handle) continue;
                var h = At(part, handle);
                PathMarks.Children.Add(new Line { X1 = a.X, Y1 = a.Y, X2 = h.X, Y2 = h.Y,
                    Stroke = Handle.Background, StrokeThickness = 2 });
                Dot(h, false, 10);
            }
            Dot(a, i == activePoint, 12);
        }
    }

    void StartDrawing(PointerRoutedEventArgs e, Point at) {
        if (drawingPointer != null) return;
        if (pathPoints.Length > 0) {
            double best = 12 / view.Zoom;
            int found = -1;
            activeHandle = null;
            for (int i = 0; i < pathPoints.Length; ++i) {
                var anchor = pathPoints[i].Anchor;
                foreach (var part in new string?[] { null, "in", "out" }) {
                    if (part != null && i != activePoint) continue;
                    var value = part == null ? anchor : anchor[part];
                    if (value == null) continue;
                    var p = Position(value);
                    double d = Math.Sqrt(Math.Pow(p.X - at.X, 2) + Math.Pow(p.Y - at.Y, 2));
                    if (d >= best) continue;
                    (found, activeHandle, best) = (i, part, d);
                }
            }
            if (found < 0) return;
            activePoint = found;
            AnnouncePoint();
        } else {
            if (state != null) { Status.Text = "Choose Default to draw."; return; }
            if (PenTool.IsChecked == true) { penCursor = null; stroke.Add(at); DrawPoints(); return; }
        }
        if (CanvasArea.CapturePointer(e.Pointer)) {
            drawingPointer = e.Pointer.PointerId;
            if (pathPoints.Length == 0) stroke.Add(at);
            DrawPoints();
        }
    }

    void ContinueDrawing(PointerRoutedEventArgs e, bool finish) {
        var at = ToDocument(e.GetCurrentPoint(CanvasArea).Position);
        if (pathPoints.Length == 0) stroke.Add(at);
        else if (!finish) pointerPosition = at;
        if (!finish) { DrawPoints(); return; }
        drawingPointer = null;
        CanvasArea.ReleasePointerCapture(e.Pointer);
        if (pathPoints.Length == 0) {
            if (stroke.Distinct().Take(2).Count() == 2) FinishStroke(false);
            else { stroke.Clear(); DrawPoints(); }
        }
        else if (pointerPosition != null) {
            pointerPosition = null;
            ChangePoint(activeHandle == null ? "move" : "handle", at);
        }
    }

    void FinishStroke(bool closed) {
        if (document == null || stroke.Count < (closed ? 3 : 2)) { Status.Text = "Add more points first."; return; }
        string screen = document.Screen, id = document.Fresh("path");
        var samples = stroke.Select(p => new { x = p.X, y = p.Y }).ToArray();
        bool pencil = PencilTool.IsChecked == true;
        SelectTool.IsChecked = true;
        int pending = revision;
        RunAction(async () => {
            var tokens = (await SessionAsync(new { cmd = "tokens", modes }))["tokens"]!.AsArray();
            if (pending != revision) return;
            var color = tokens.FirstOrDefault(t => t!["type"]?.ToString() == "color" && t["path"]!.ToString().Contains("text.primary"))
                ?? tokens.FirstOrDefault(t => t!["type"]?.ToString() == "color");
            var node = new { id, stroke = color == null ? "#000000" : "{" + color["path"] + "}", strokeWidth = 2 };
            object request = pencil ? new { cmd = "add_path", screen, breakpoint, node, points = samples }
                : new { cmd = "add_path", screen, breakpoint, node, subpaths = new[] { new { anchors = samples, closed } } };
            await WriteAsync(request, id);
        });
    }

    void ChangePoint(string op, Point at) {
        var edit = pathPoints[activePoint].Edit(op, activeHandle ?? "out", at.X, at.Y, Down(VirtualKey.Menu));
        string node = layerId!;
        int index = activePoint;
        DrawPoints();
        RunAction(() => WriteAsync(new { cmd = "edit_path", screen = document!.Screen, node, breakpoint, state, locale,
            asShown = true, edits = new[] { edit } }, node, pointIndex: index));
    }

    (string Node, int Index)? resumePoints;

    bool DrawingKey(VirtualKey key, bool shift) {
        if (key == VirtualKey.Escape) { CancelGesture(); SelectTool.IsChecked = true; return true; }
        if (drawingPointer != null) return true;
        if (pathPoints.Length == 0) {
            if (PenTool.IsChecked != true) return false;
            if (key is VirtualKey.Left or VirtualKey.Up or VirtualKey.Right or VirtualKey.Down or VirtualKey.Space) {
                if (state != null) { Status.Text = "Choose Default to draw."; return true; }
                var cursor = penCursor ?? (stroke.Count > 0 ? stroke[^1] : ToDocument(Center));
                int distance = shift ? 10 : 1;
                switch (key) {
                    case VirtualKey.Left: cursor.X -= distance; break;
                    case VirtualKey.Right: cursor.X += distance; break;
                    case VirtualKey.Up: cursor.Y -= distance; break;
                    case VirtualKey.Down: cursor.Y += distance; break;
                    case VirtualKey.Space: stroke.Add(cursor); break;
                }
                penCursor = cursor;
                Status.Text = $"Pen · {cursor.X:0.##}, {cursor.Y:0.##} · {stroke.Count} anchors. Space adds a point. Enter finishes.";
                DrawPoints();
            }
            else if (key is VirtualKey.Enter or VirtualKey.C) FinishStroke(key == VirtualKey.C);
            else if (key == VirtualKey.Back && stroke.Count > 0) { stroke.RemoveAt(stroke.Count - 1); DrawPoints(); }
            else return false;
            return true;
        }
        activeHandle = null;
        var p = Position(pathPoints[activePoint].Anchor);
        int step = shift ? 10 : 1;
        switch (key) {
            case VirtualKey.PageUp: case VirtualKey.PageDown:
                activePoint = (activePoint + pathPoints.Length + (key == VirtualKey.PageUp ? -1 : 1)) % pathPoints.Length;
                DrawPoints();
                AnnouncePoint();
                break;
            case VirtualKey.Left: ChangePoint("move", new(p.X - step, p.Y)); break;
            case VirtualKey.Right: ChangePoint("move", new(p.X + step, p.Y)); break;
            case VirtualKey.Up: ChangePoint("move", new(p.X, p.Y - step)); break;
            case VirtualKey.Down: ChangePoint("move", new(p.X, p.Y + step)); break;
            case VirtualKey.S: ChangePoint("smooth", p); break;
            case VirtualKey.K: ChangePoint("corner", p); break;
            case VirtualKey.Delete: ChangePoint("delete", p); break;
            case VirtualKey.C: ChangePoint("close", p); break;
            default: return false;
        }
        return true;
    }

    async Task CombineShapes(JsonNode source) {
        int pending = revision;
        string screen = document!.Screen, node = source["id"]!.ToString();
        var siblings = source.Parent!.AsArray().Where(n => n != source && n!["type"]?.ToString() is "rect" or "ellipse" or "path")
            .Select(n => n!["id"]!.ToString()).ToArray();
        if (siblings.Length == 0) throw new CoreException("Select a shape with another shape in the same parent.");
        var other = Options("Sibling shape", siblings);
        var operation = Options("Operation", "Union", "Subtract", "Intersect", "Exclude");
        if (!await ConfirmAsync("Combine shapes", Panel(other, operation, Note("The bottom shape keeps its appearance. Subtract cuts the upper shape from it. All layouts change.")), "Preview") || pending != revision) return;
        var nodes = new[] { node, siblings[other.SelectedIndex] };
        var op = operation.SelectedItem.ToString()!.ToLowerInvariant();
        var current = core!;
        bool apply;
        try {
            var result = await CallAsync(current, new { cmd = "preview", screen, node, nodes, op, breakpoint, state, modes, locale });
            if (pending != revision) return;
            DrawCanvas(false);
            bool valid = result["rejected"]!.AsArray().Count == 0;
            var png = await CallAsync(current, new { cmd = "render", screen, breakpoint, state, modes, locale });
            var preview = await PngImage(png["png"]!.ToString(), "Result of " + op);
            apply = await ConfirmAsync("Preview " + op, Panel(preview, Note(valid ? "Apply this combination to every layout?" : result["rejected"]!.ToString())), valid ? "Apply" : null);
        } finally {
            await CallAsync(current, new { cmd = "end_preview" });
            DrawCanvas(false);
        }
        if (apply && pending == revision) await WriteAsync(new { cmd = "combine", screen, nodes, op }, selectAdded: true);
    }
}
