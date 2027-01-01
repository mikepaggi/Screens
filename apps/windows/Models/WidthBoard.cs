using System.Text.Json.Nodes;
using static Screens.Models.CanvasDocument;

namespace Screens.Models;

// Keep hit testing and inspector coordinates local to the active frame.
sealed class WidthBoard(JsonArray frames, string? selected, bool platforms = false) {
    static CanvasBox Box(JsonNode f) => new(Number(f, "x"), Number(f, "y"), Number(f, "width"), Number(f, "height"));
    public bool Platforms => platforms;
    public string RenderKey => platforms ? "**" : "*";
    public string Screen(int index) => frames[index]!["screen"]!.ToString();
    public CanvasBox Active { get; } = Box(frames.First(f => f![platforms ? "screen" : "breakpoint"]?.ToString() == selected)!);
    public double Width { get; } = frames.Max(f => Number(f!, "x") + Number(f!, "width"));
    public double Height { get; } = frames.Max(f => Number(f!, "height"));
    public int Hit(double x, double y) {
        x += Active.X;
        for (int i = 0; i < frames.Count; i++) {
            var b = Box(frames[i]!);
            if (x >= b.X && x < b.X + b.Width && y >= b.Y && y < b.Y + b.Height) return i;
        }
        return -1;
    }
}
