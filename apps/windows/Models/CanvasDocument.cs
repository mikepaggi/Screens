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

    // Pointer geometry only. Use the shown document's indices (including
    // hidden and absolute children). Rust applies the order and inheritance.
    public (string Parent, int Index, CanvasBox Line)? Insertion(double x, double y, string? moving) {
        var source = Source(moving);
        if (source?["absolute"]?.GetValue<bool>() == true) return null;
        var parent = FrameAt(x, y, moving);
        var old = Parent(source);
        if (Source(parent)?["layout"] == null && Source(old)?["layout"] != null) parent = old;
        if (parent == null || Source(parent)?["layout"] is not JsonNode layout) return null;
        var target = LayerRow.Flatten(resolved).First(r => r.Id == parent).Node;
        bool row = layout["direction"]?.ToString() == "row";
        bool rtl = row && resolved["rightToLeft"]?.GetValue<bool>() == true;
        var children = (Source(parent)!["children"]?.AsArray() ?? [])
            .Where(n => n!["id"]!.ToString() != moving).ToList();
        var rects = (target["children"]?.AsArray() ?? []).ToDictionary(n => n!["id"]!.ToString(), n => n!["rect"]);
        var flow = new List<(int Index, double Start, double End, double Cross, double Size)>();
        for (int i = 0; i < children.Count; i++) {
            var child = children[i]!;
            if (child["absolute"]?.GetValue<bool>() == true ||
                !rects.TryGetValue(child["id"]!.ToString(), out var r) || r == null) continue;
            var start = Number(r, row ? "x" : "y");
            var end = start + Number(r, row ? "w" : "h");
            flow.Add((i, rtl ? -end : start, rtl ? -start : end,
                Number(r, row ? "y" : "x"), Number(r, row ? "h" : "w")));
        }
        var bounds = target["rect"]!;
        if (flow.Count == 0) {
            if (parent == old) return null;
            double edge = Number(bounds, row ? "x" : "y") + (rtl ? Number(bounds, "w") - 4 : 4);
            flow.Add((0, rtl ? -edge : edge, rtl ? -edge : edge,
                Number(bounds, row ? "y" : "x") + 4, Math.Max(1, Number(bounds, row ? "h" : "w") - 8)));
        }
        double axis = row ? (rtl ? -x : x) : y, cross = row ? y : x;
        // Wrapped runs restart on the main axis. Pick the nearest run first.
        var runs = new List<(int Start, int End)>();
        int first = 0;
        for (int i = 1; i <= flow.Count; i++) {
            if (i < flow.Count && flow[i].Start >= flow[i-1].Start) continue;
            runs.Add((first, i));
            first = i;
        }
        double Distance(int i) => Math.Max(0, Math.Max(flow[i].Cross - cross, cross - flow[i].Cross - flow[i].Size));
        var run = runs.MinBy(r => Enumerable.Range(r.Start, r.End - r.Start).Min(Distance));
        int pos = run.Start;
        while (pos < run.End && axis >= (flow[pos].Start + flow[pos].End) / 2) pos++;
        var near = flow[Math.Min(pos, run.End - 1)];
        int index = near.Index + (pos == run.End && near.Start != near.End ? 1 : 0);
        double line = pos == run.Start ? near.Start : pos == run.End ? near.End : (flow[pos-1].End + near.Start) / 2;
        if (rtl) line = -line;
        return (parent, index, row ? new(line, near.Cross, 0, near.Size) : new(near.Cross, line, near.Size, 0));
    }

    public object Add(JsonArray tokens, string id, string? parent, double x, double y,
                      double width, double height, string? text, bool heading, string? breakpoint = null, int? index = null) {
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
        if (index != null) {
            node.Remove("x");
            node.Remove("y");
        } else if (Source(parent)?["layout"] != null) node["absolute"] = true;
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
        return new { cmd = "add_node", screen = Screen, breakpoint, parent, slot, index, node };
    }
}
