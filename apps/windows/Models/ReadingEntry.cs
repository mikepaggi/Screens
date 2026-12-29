using System.Text.Json.Nodes;

namespace Screens.Models;

// Rust has already folded children, removed hidden nodes and sorted the entries.
public sealed class ReadingEntry(JsonNode entry, LayerRow layer) {
    public string Id => entry["node"]!.ToString();
    public LayerRow Layer => layer;
    public string Role => entry["role"]!.ToString();
    public string Name => string.IsNullOrWhiteSpace(entry["name"]?.ToString()) ? "Unnamed" : entry["name"]!.ToString();
    public int Level => entry["level"]?.GetValue<int>() ?? 0;
    public string? Language => entry["lang"]?.ToString();
    public string Help => entry["hint"]?.ToString() ?? "";
    public string Status => string.Join(", ", (entry["states"]?.AsArray() ?? [])
        .Select(s => s!.ToString()).Append(entry["announce"]?.ToString()).Where(s => !string.IsNullOrWhiteSpace(s)));

    public static IEnumerable<ReadingEntry> From(JsonNode reply, IEnumerable<LayerRow> rows) {
        var layers = rows.Where(r => r.Kind != "screen").ToDictionary(r => r.Id);
        foreach (var item in reply["readingOrder"]!.AsArray()) {
            string id = item!["node"]!.ToString();
            // Inline links have a synthetic layer/span id, even inside an instance.
            if (!layers.TryGetValue(id, out var owner)) {
                int slash = id.LastIndexOf('/');
                if (slash < 0 || !layers.TryGetValue(id[..slash], out owner)) continue;
            }
            yield return new(item, owner);
        }
    }

    // UIA needs one bounding rectangle even when a link wraps over several lines.
    public (double X, double Y, double Width, double Height) Bounds() {
        var rects = entry["rects"] as JsonArray;
        if (rects is not { Count: > 0 }) return Rect(layer.Node["rect"]!);
        var first = Rect(rects[0]!);
        double x = first.X, y = first.Y, right = x + first.Width, bottom = y + first.Height;
        foreach (var rect in rects.Skip(1)) {
            var next = Rect(rect!);
            x = Math.Min(x, next.X);
            y = Math.Min(y, next.Y);
            right = Math.Max(right, next.X + next.Width);
            bottom = Math.Max(bottom, next.Y + next.Height);
        }
        return (x, y, right - x, bottom - y);
    }

    static (double X, double Y, double Width, double Height) Rect(JsonNode rect) =>
        (rect["x"]!.GetValue<double>(), rect["y"]!.GetValue<double>(),
         rect["w"]!.GetValue<double>(), rect["h"]!.GetValue<double>());
}
