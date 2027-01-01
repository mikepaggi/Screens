using System.Text.Json.Nodes;
using static Screens.Models.CanvasDocument;

namespace Screens.Models;

record MapItem(string Kind, string Id, string? Section, CanvasBox Box, JsonNode Data) {
    public string Key => Kind switch {
        "sections" => $"Arrange.{Id}", "notes" => $"Read.{Section}.{Id}", _ => $"Open.{Id}",
    };
    public double Right => Box.X + Box.Width;
    public double Bottom => Box.Y + Box.Height;
    public bool Contains(double x, double y) => x >= Box.X && x < Right && y >= Box.Y && y < Bottom;
}

record MapDrop(object Command, CanvasBox Line);

// The Rust all_screens reply determines placement. Convert a pointer position
// to the same destinations offered by the keyboard's Move dialogs.
sealed class OverviewMap(JsonNode reply, List<ScreenRow> screens) {
    public MapItem[] Items { get; } = new[] { "sections", "screens", "notes" }
        .SelectMany(kind => reply[kind]!.AsArray().OfType<JsonObject>().Select(n =>
            new MapItem(kind, n["id"]!.ToString(), n["section"]?.ToString(),
                new(Number(n, "x"), Number(n, "y"), Number(n, "width"), Number(n, "height")), n)))
        .OrderBy(i => i.Box.Y).ThenBy(i => i.Box.X).ToArray();

    public MapDrop? Drop(MapItem source, double x, double y, double dy, string? text = null) {
        bool section = source.Kind == "sections", note = source.Kind == "notes";
        var area = section ? null : Items.FirstOrDefault(i => i.Kind == "sections" && i.Contains(x, y));
        if (note && area?.Id != source.Section) return null;
        var production = screens.Where(s => !s.IsExploration).ToList();
        int Count(MapItem i) => production.Count(s => s.Section == i.Id && (source.Kind != "screens" || source.Id != s.Id));
        if (section && Count(source) == 0) return null;
        var slots = Items.Where(i => i != source && (i.Kind switch {
            "sections" => area == null && Count(i) > 0,
            "screens" => i.Section == area?.Id && (note || production.Any(s => s.Id == i.Id)),
            _ => false,
        })).ToArray();
        var lead = section ? (dy > 0 ? source.Bottom : source.Box.Y) + dy : y;
        int index = 0;
        foreach (var item in slots) {
            var r = item.Box;
            if (item.Kind == "sections" || section) {
                if (lead < r.Y + r.Height / 2) break;
            } else {
                var bottom = slots.Where(s => s.Box.Y == r.Y).Max(s => s.Bottom);
                if (y < r.Y - 60 || y <= bottom + 60 && x < r.X + r.Width / 2) break;
            }
            index++;
        }
        var next = slots.ElementAtOrDefault(index);
        var last = slots.ElementAtOrDefault(index - 1);
        var anchor = next ?? last ?? area ?? source;
        var box = anchor.Box;
        var line = anchor.Kind == "sections" && area == null
            ? new CanvasBox(box.X, next == null ? anchor.Bottom + 60 : box.Y - 60, box.Width, 0)
            : new CanvasBox(next == null && last != null ? anchor.Right + 30 : box.X - (anchor == area ? -30 : 30),
                            box.Y, 0, box.Height);
        if (section) {
            int position = slots.Take(index).Sum(i => i.Kind == "sections" ? Count(i) : 1);
            return new(new { cmd = "reorder_section", section = source.Id, index = position }, line);
        }
        if (note) {
            var notes = new Dictionary<string, object> { [source.Id] = new { text, after = last?.Id } };
            return new(new { cmd = "set_section", section = source.Section, notes }, line);
        }
        return new(new { cmd = "place_screen", screen = source.Id, section = area?.Id, index }, line);
    }
}
