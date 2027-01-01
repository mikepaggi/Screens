using System.Globalization;
using System.Text.Json.Nodes;

namespace Screens.Models;

// Keep the displayed breakpoint even when editing a state. Rust decides
// where to store the change, just as it does for the preview.
sealed record InspectorScope(string Screen, string? Breakpoint, string? State) {
    public string Label => State != null ? $"{State} at all widths" :
        Breakpoint != null ? $"{Breakpoint} and wider" : "Base design";

    // Behavior is shared by every view. Omitted siblings survive a clear.
    public JsonObject Behavior(string? node, string field, string input) {
        var request = new JsonObject { ["cmd"] = "set_behavior", ["screen"] = Screen };
        if (node != null) request["node"] = node;
        var value = input.Trim();
        if (field is "rules" or "screenNotes") {
            var lines = value.ReplaceLineEndings("\n").Split('\n', StringSplitOptions.TrimEntries | StringSplitOptions.RemoveEmptyEntries);
            request[field] = lines.Length == 0 ? null : System.Text.Json.JsonSerializer.SerializeToNode(lines);
        } else request[field] = value.Length == 0 ? null : value;
        return request;
    }

    public object Edit(string node, string field, object? value, bool preview = false,
                       Dictionary<string, string>? modes = null) => new {
        cmd = preview ? "preview" : "set", screen = Screen, node, field, value, modes,
        breakpoint = Breakpoint, state = State, asShown = true, keepStrings = true,
    };

    public object Layout(string node, string cmd, int? index = null, Dictionary<string, string>? modes = null) => new {
        cmd, screen = Screen, node, index, modes, breakpoint = Breakpoint, state = State, asShown = true,
    };

    public static object? Parse(string field, string input) {
        if (field == "text") return input;
        var value = input.Trim();
        if (value.Length == 0) return null;
        if (field is "a11y.label" or "a11y.hint" or "a11y.role" or "src" or "fill" or "stroke"
            or "style.color" or "style.fontFamily" or "style.fontStyle" or "layout.direction"
            || value.StartsWith('{')) return value;
        if (field is "width" or "height" && value is "hug" or "fill") return value;
        if (field is "absolute" or "layout.wrap" or "a11y.hidden" or "style.underline")
            return bool.Parse(value);
        if (double.TryParse(value, NumberStyles.Float, CultureInfo.InvariantCulture, out double n) && double.IsFinite(n))
            return n;
        throw new FormatException("Enter a number in points or a {token}.");
    }

    public static string? Owner(JsonNode issue) => issue["node"]?.ToString().Split('/')[0];

    public static (double Points, object Value) Snap(Core core, string field, double value, bool strict = true, Dictionary<string, string>? modes = null) {
        var request = System.Text.Json.JsonSerializer.Serialize(new {
            cmd = "snap", modes, field, value, none = true, reach = strict ? (double?)null : 4,
        });
        var reply = core.Call(request);
        if (reply["tokens"]?.GetValue<bool>() != true) return (value, value);
        var snap = reply["snap"];
        double points = snap?["value"]?.GetValue<double>() ?? value;
        return (points, snap?["reference"] is JsonNode token ? token.ToString() : points);
    }
}
