using System.Text.Json.Nodes;

namespace Screens.Models;

// The authored tree supplies clipboard values and sibling indices. The rendered
// tree supplies bounds, including children positioned by auto layout.
sealed class CanvasDocument(JsonNode document, JsonNode resolved) {
    public string Screen => document["id"]!.ToString();
    public IEnumerable<JsonNode> Nodes => LayerRow.Flatten(document).Skip(1).Select(r => r.Node);
    public JsonNode? Source(string? id) => Nodes.FirstOrDefault(n => n["id"]!.ToString() == id);
    public static string? Parent(JsonNode? node) =>
        node?.Parent?.Parent is JsonNode parent && parent["type"] != null ? parent["id"]!.ToString() : null;

    public string Fresh(string prefix) {
        var taken = Nodes.Select(n => n["id"]!.ToString()).ToHashSet();
        string id = prefix;
        for (int i = 2; taken.Contains(id); i++) id = $"{prefix}-{i}";
        return id;
    }

    public IEnumerable<JsonNode> Frames(string? except) =>
        Nodes.Where(n => n["type"]!.ToString() == "frame" && !Inside(n, except));

    static bool Inside(JsonNode? node, string? except) {
        if (except == null) return false;
        for (; node != null; node = node.Parent?.Parent)
            if (node["id"]?.ToString() == except) return true;
        return false;
    }

    public string? FrameAt(double x, double y, string? except = null) {
        var frames = Frames(except).Select(n => n["id"]!.ToString()).ToHashSet();
        return LayerRow.Flatten(resolved).Reverse().FirstOrDefault(row => (frames.Contains(row.Id) || row.Node["slot"] is JsonObject && !Inside(Source(row.Id.Split('/')[0]), except))
            && row.Node["rect"] is JsonNode r && x >= Number(r, "x") && y >= Number(r, "y")
            && x < Number(r, "x") + Number(r, "w") && y < Number(r, "y") + Number(r, "h"))?.Id;
    }

    public static double Number(JsonNode rect, string key) => rect[key]!.GetValue<double>();

    public object Add(JsonArray tokens, string id, string? parent, double x, double y,
                      double width, double height, string? text, bool heading) {
        string? Token(string type, string part, string preferred) => tokens
            .Where(t => t!["type"]?.ToString() == type && t["path"]!.ToString().Contains(part))
            .OrderByDescending(t => t!["path"]!.ToString().Contains(preferred))
            .FirstOrDefault()?["path"] is JsonNode path ? "{" + path + "}" : null;
        var target = parent == null ? null : LayerRow.Flatten(resolved).First(r => r.Id == parent).Node;
        var frame = target?["rect"];
        var slot = target?["slot"]?["name"]?.ToString();
        if (slot != null) parent = parent!.Split('/')[0];
        var node = new JsonObject {
            ["id"] = id, ["type"] = text == null ? "frame" : "text",
            ["x"] = Math.Round(x - (frame == null ? 0 : Number(frame, "x"))),
            ["y"] = Math.Round(y - (frame == null ? 0 : Number(frame, "y"))),
        };
        if (Source(parent)?["layout"] != null) node["absolute"] = true;
        if (text == null) {
            node["name"] = "Frame";
            node["width"] = width;
            node["height"] = height;
            node["fill"] = Token("color", "surface", "subtle") ?? "#E8EDF4";
        } else {
            node["text"] = text;
            if (width > 0) node["width"] = width;
            var style = new JsonObject();
            if (Token("typography", "", heading ? "title" : "body") is string font) style["typography"] = font;
            if (Token("color", "text", "primary") is string ink) style["color"] = ink;
            node["style"] = style;
            if (heading) node["a11y"] = new JsonObject { ["role"] = "heading", ["level"] = 1 };
        }
        return new { cmd = "add_node", screen = Screen, parent, slot, node };
    }
}
