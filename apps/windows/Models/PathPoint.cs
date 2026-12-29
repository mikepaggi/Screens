using System.Text.Json.Nodes;

namespace Screens.Models;

record PathPoint(int Subpath, int Index, bool Closed, JsonNode Anchor) {
    public static IEnumerable<PathPoint> Read(JsonNode reply) {
        var paths = reply["path"]!["subpaths"]!.AsArray();
        for (int p = 0; p < paths.Count; p++) {
            var anchors = paths[p]!["anchors"]!.AsArray();
            for (int i = 0; i < anchors.Count; i++)
                yield return new(p, i, paths[p]!["closed"]?.GetValue<bool>() == true, anchors[i]!);
        }
    }

    public override string ToString() =>
        $"Path {Subpath + 1} · Point {Index + 1} ({Anchor["x"]}, {Anchor["y"]}) · {(Closed ? "closed" : "open")}";

    public object Edit(string op, string handle, double x, double y, bool split) {
        int[] point = [Subpath, Index];
        var points = new[] { point };
        if (op is "move" or "handle" or "insert" && (!double.IsFinite(x) || !double.IsFinite(y)))
            throw new ArgumentException("Enter both coordinates.");
        return op switch {
            "move" => new { op, points, dx = x - Anchor["x"]!.GetValue<double>(), dy = y - Anchor["y"]!.GetValue<double>() },
            "handle" => new { op, point, handle, x, y, split },
            "removeHandle" => new { op, point, handle },
            "insert" => new { op, x, y },
            "close" => new { op, subpath = Subpath, closed = !Closed },
            _ => new { op, points },
        };
    }
}
