using System.Text.Json.Nodes;

namespace Screens.Models;

public sealed record Choice(string? Id, string Label) {
    public override string ToString() => Label;
}

public sealed class ScreenRow(JsonNode row) {
    public string Id => row["id"]!.ToString();
    public string Name => row["name"]?.ToString() ?? Id;
    public bool IsExploration => row["area"]?.ToString() == "exploration";
    public string? Section => row["section"]?.ToString();
    public string? Production => row["explores"]?.ToString();
    public string? View => row["view"]?.ToString();
    public string? Platform => row["platform"]?.ToString();
    public string PlatformName => Platform?.ToLowerInvariant() switch {
        "ios" => "iPhone", "ipados" => "iPad", "macos" => "Mac", "watchos" => "Apple Watch",
        "tvos" => "Apple TV", "visionos" => "Apple Vision Pro", _ => Words(Platform ?? ""),
    };
    internal static string Words(string id) => string.Join(" ", id.Split(['-', '_'], StringSplitOptions.RemoveEmptyEntries)
        .Select(word => char.ToUpperInvariant(word[0]) + word[1..]));
    public string? StateFor(string? name) =>
        name != null && row["states"]?[name]?.ToString() is "designed" or "described" ? name : null;
    public double Width => CanvasDocument.Number(row, "width");
    public double Height => CanvasDocument.Number(row, "height");
    public bool Outside { get; init; }
    public string Label => Name + (IsExploration ? $" · Exploration of {Production ?? "no production screen"}"
        : row["explorations"] is JsonArray { Count: > 0 } ? " · Production" : "") + (Outside ? " · Changed outside" : "");
    public override string ToString() => Name;

    public IEnumerable<Choice> Breakpoints() {
        yield return new(null, $"Base · {row["width"]!.GetValue<double>():0.##}");
        foreach (var point in row["breakpoints"]?.AsArray() ?? []) {
            yield return new(point!["name"]!.ToString(), $"{point["name"]} · {point["width"]!.GetValue<double>():0.##}");
        }
    }

    public static IEnumerable<Choice> States(JsonNode reply) {
        yield return new(null, "Default");
        foreach (var (name, progress) in reply["states"]?.AsObject() ?? new JsonObject()) {
            var status = progress?.ToString() switch {
                "notMentioned" => "unspecified",
                "notNeeded" => "not needed",
                var other => other,
            };
            yield return new(name, $"{name} · {status}");
        }
    }
}

public sealed class LayerRow(JsonNode node, int depth) {
    public JsonNode Node => node;
    public string Id => node["id"]!.ToString();
    public string Kind => node["kind"]?.ToString() ?? "screen";
    public string Name => node["slot"] is JsonObject slot ? $"{slot["name"]} slot · {node["name"] ?? node["id"]}"
        : node["name"]?.ToString() ?? Id;
    public string Title => Kind == "text" && node["name"] == null && node["text"]?["content"]?.ToString() is { Length: > 0 } content
        ? $"“{content.ReplaceLineEndings(" ")}”" : Name;
    public string Spoken => ToString();
    public double Indent => Math.Clamp(depth - 1, 0, 6) * 14;
    public string Glyph => Kind switch {
        "text" => "\uE8D2", "image" => "\uEB9F", "instance" => "\uE8C8",
        "path" => "\uED63", "screen" => "\uE8EA", _ => "\uE739",
    };
    public override string ToString() => $"{Name}, {Kind}, level {depth + 1}";

    // Keep the resolved order, including children of component instances.
    public static IEnumerable<LayerRow> Flatten(JsonNode node, int depth = 0) {
        yield return new(node, depth);
        foreach (var child in node["children"]?.AsArray() ?? []) {
            foreach (var layer in Flatten(child!, depth + 1)) yield return layer;
        }
    }
}
