namespace Screens.Models;

enum Operation { Pan, Move, Resize, Frame, Text, Spacing }

readonly record struct CanvasBox(double X, double Y, double Width, double Height);

// Capture and release can arrive on different event routes. Only the pointer
// that began a gesture can finish it, and a cancelled preview never commits.
sealed class CanvasGesture(uint pointer, Operation mode, double startX, double startY,
                           CanvasBox box, string? id, double panX, double panY) {
    public uint Pointer => pointer;
    public Operation Mode => mode;
    public double StartX => startX;
    public double StartY => startY;
    public double PanX => panX;
    public double PanY => panY;
    public string? Id => id;
    bool ended;

    public CanvasBox Preview(double x, double y) {
        double dx = x - startX, dy = y - startY;
        return mode switch {
            Operation.Move => box with { X = box.X + dx, Y = box.Y + dy },
            Operation.Resize => box with { Width = Math.Max(1, box.Width + dx), Height = Math.Max(1, box.Height + dy) },
            _ => new(Math.Min(startX, x), Math.Min(startY, y), Math.Abs(dx), Math.Abs(dy)),
        };
    }

    public void Cancel() => ended = true;

    public object? Finish(CanvasDocument doc, ViewTransform view, double x, double y,
                          string? breakpoint = null, string? state = null) {
        if (ended || mode is not (Operation.Move or Operation.Resize) || id == null) return null;
        ended = true;
        if (Math.Abs(x - startX) < 3 && Math.Abs(y - startY) < 3) return null;
        string screen = doc.Screen;
        if (mode == Operation.Resize) {
            var bounds = Preview(x, y);
            double width = Math.Max(1, Math.Round(bounds.Width / view.Zoom));
            double height = Math.Max(1, Math.Round(bounds.Height / view.Zoom));
            return new { cmd = "resize_node", screen, node = id, width, height };
        }
        double dx = Math.Round((x - startX) / view.Zoom), dy = Math.Round((y - startY) / view.Zoom);
        var point = view.Document(x, y);
        var parent = doc.FrameAt(point.X, point.Y, id);
        // Moving over the same background page shouldn't reparent a top-level card.
        var start = view.Document(startX, startY);
        var old = CanvasDocument.Parent(doc.Source(id));
        if (state == null && doc.Insertion(point.X, point.Y, id) is { } drop)
            return new { cmd = "move_into", screen, breakpoint, node = id, parent = drop.Parent, index = drop.Index };
        if (state == null && parent != old &&
            (old != null || parent != doc.FrameAt(start.X, start.Y, id)))
            return new { cmd = "move_into", screen, breakpoint, node = id, parent, dx, dy };
        return new { cmd = "move", screen, node = id, dx, dy, breakpoint, state, asShown = true };
    }
}
