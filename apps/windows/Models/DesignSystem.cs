using System.Text.Json.Nodes;

namespace Screens.Models;

sealed record Usage(string Kind, string Id, string? Layer, string? At, string Label) {
    public string? State => At?.StartsWith("state=") == true ? At[6..] : null;
    public string? Breakpoint => State == null ? At : null;

    public static IEnumerable<Usage> Read(JsonNode reply) {
        foreach (var place in reply["uses"]!.AsArray().OfType<JsonObject>()) {
            foreach (var layer in place["layers"]!.AsArray().OfType<JsonObject>()) {
                var locations = layer["at"] as JsonArray;
                foreach (var location in locations is { Count: > 0 } ? locations : new JsonArray((JsonNode?)null)) {
                    var label = string.Join(" · ", new[] { place["in"], place["name"], layer["name"] ?? layer["id"],
                        layer["field"], location }.OfType<JsonNode>());
                    yield return new(place["in"]!.ToString(), place["id"]!.ToString(),
                        layer["id"]?.ToString(), location?.ToString(), label);
                }
            }
        }
    }
}

static class DesignSystem {
    public static string Source(JsonNode row) => row["library"]?.GetValue<bool>() == true
        ? "Library (read-only)" : "Project";

    public static string Value(JsonNode? token) => token == null ? "Unavailable" :
        (token["problem"] ?? token["text"] ?? token["value"])?.ToString() ?? "Unresolved";

    public static string List(JsonNode? items) => string.Join(", ", items?.AsArray() ?? []);

    public static string Describe(JsonNode? token) {
        if (token == null) return "Unavailable";
        var alias = token["alias"] is JsonNode path ? $" via {{{path}}}" : "";
        return $"{Value(token)}{alias} · {Source(token)} · {token["file"]}";
    }
}
