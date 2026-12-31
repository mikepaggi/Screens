using System.Text.Json;
using System.Text.Json.Nodes;
using Screens.Models;

namespace Screens;

static class InspectorTests {
    public static void Run(Core core) {
        const string screen = "responsive";
        var mobile = new InspectorScope(screen, null, null);
        var wide = mobile with { Breakpoint = "md" };
        var empty = wide with { State = "empty" };
        JsonNode Call(object command) => core.Call(JsonSerializer.Serialize(command));
        JsonNode Read(InspectorScope scope) => Call(scope.Layout("cards", "screen"));
        JsonNode Cards(InspectorScope scope) => Read(scope)["document"]!["children"]![0]!["children"]![0]!;
        void Check(bool ok, string step) {
            if (!ok) throw new Exception("Inspector test failed at " + step);
        }
        Call(new { cmd = "new_screen", template = "blank", id = screen, name = "Responsive" });
        Call(new { cmd = "add_breakpoint", screen, name = "md" });
        Call(new { cmd = "add_node", screen, parent = "page", node = new {
            id = "cards", type = "frame", width = 320, height = 600,
            children = new[] { "one", "two", "three" }.Select(id => new { id, type = "frame", width = 180, height = 90 }),
        } });
        Call(mobile.Layout("cards", "add_auto_layout"));
        Call(mobile.Edit("cards", "width", InspectorScope.Parse("width", "320")));
        var baseCards = Cards(mobile);
        (double X, double Y) Position(InspectorScope scope, string id) {
            var rect = LayerRow.Flatten(Read(scope)["screen"]!).Single(row => row.Id == id).Node["rect"]!;
            return (CanvasDocument.Number(rect, "x"), CanvasDocument.Number(rect, "y"));
        }
        var top = Position(mobile, "one");
        var second = Position(mobile, "two");
        Check(top.X == second.X && top.Y < second.Y, "mobile column");
        Call(wide.Edit("cards", "width", 410));
        Call(wide.Edit("cards", "layout.direction", "row"));
        Call(wide.Edit("cards", "layout.wrap", true));
        Call(wide.Edit("cards", "layout.padding", "{space.md}"));
        Call(wide.Layout("three", "reorder_node", 0));
        var before = Cards(wide);
        Check(before["children"]![0]!["id"]!.ToString() == "three", "wide order");
        var firstWide = Position(wide, "three");
        var nextWide = Position(wide, "one");
        Check(firstWide.Y == nextWide.Y && firstWide.X < nextWide.X && Position(wide, "two").Y > nextWide.Y,
            "wide row wraps");
        Check(Position(mobile, "one") == top && Position(mobile, "two") == second, "mobile positions");
        Check(JsonNode.DeepEquals(baseCards, Cards(mobile)), "mobile unchanged");
        var gaps = Call(wide.Layout("cards", "spacing"))["spacing"]!;
        Check(gaps["padding"]!["left"]!.GetValue<double>() == 16, "wide padding");
        var path = Path.Combine(core.Root, "screens", screen + ".json");
        byte[] saved = File.ReadAllBytes(path);
        Call(wide.Edit("cards", "layout.gap", "{space.md}", true));
        var snap = InspectorScope.Snap(core, "layout.gap", 9);
        Call(wide.Edit("cards", "layout.gap", snap.Value, true));
        Call(new { cmd = "end_preview" });
        Check(saved.SequenceEqual(File.ReadAllBytes(path)), "cancel preview");
        Call(wide.Edit("cards", "layout.gap", snap.Value));
        Check(Call(wide.Layout("cards", "spacing"))["spacing"]!["gap"]!.GetValue<double>() == 8, "spacing");
        Call(new { cmd = "undo" });
        Check(JsonNode.DeepEquals(before, Cards(wide)), "one spacing undo");
        Call(wide.Layout("three", "reorder_node"));
        Check(Cards(wide)["children"]![0]!["id"]!.ToString() == "one", "reset order");
        Call(wide.Layout("cards", "reset_layer"));
        Check(JsonNode.DeepEquals(baseCards, Cards(wide)), "reset overrides");
        Call(new { cmd = "undo" });
        Check(Cards(wide)["layout"]!["wrap"]!.GetValue<bool>(), "atomic reset undo");
        Call(new { cmd = "redo" });
        Call(empty.Edit("one", "visible", false));
        Check(Cards(empty)["children"]![0]!["visible"]!.GetValue<bool>() == false, "hidden");
        Check(!LayerRow.Flatten(Read(empty)["screen"]!).Any(r => r.Id == "one"), "hidden from canvas");
        Call(empty.Edit("one", "visible", true));
        Call(empty.Edit("one", "a11y.role", "group"));
        Call(empty.Edit("one", "a11y.label", "First card"));
        Call(empty.Edit("one", "a11y.hint", "Open"));
        Check(Read(empty with { Breakpoint = null })["readingOrder"]!.AsArray()
            .Any(e => e!["name"]!.ToString() == "First card" && e["hint"]!.ToString() == "Open"), "state at all widths");
        Call(empty.Layout("one", "reset_layer"));
        Check(JsonNode.DeepEquals(baseCards, Cards(empty)), "state reset");
        saved = File.ReadAllBytes(path);
        foreach (var command in new[] { mobile.Edit("cards", "opacity", 2), mobile.Layout("cards", "reset_layer") }) {
            try { Call(command); throw new Exception("Invalid write accepted"); }
            catch (CoreException) { Check(saved.SequenceEqual(File.ReadAllBytes(path)), "rejected write"); }
        }
        using var reopened = Core.Open(core.Root);
        Check(JsonNode.DeepEquals(Read(wide)["document"], reopened.Call(JsonSerializer.Serialize(wide.Layout("cards", "screen")))["document"]), "reopen");
        Check(InspectorScope.Owner(JsonNode.Parse("""{"node":"instance/label/span"}""")!) == "instance", "diagnostic owner");

        // Free-form appearance changes on a non-strict disposable design.
        Call(new { cmd = "set_strict_tokens", on = false });
        Call(mobile.Edit("one", "fill", "#ffffff"));
        Call(new { cmd = "add_node", screen, parent = "one", node = new {
            id = "caption", type = "text", text = "Card", x = 8, y = 8,
        } });
        Call(new { cmd = "add_node", screen, parent = "two", node = new {
            id = "photo", type = "image", src = "assets/old.png", width = 60, height = 60, a11y = new { hidden = true },
        } });
        foreach (var (node, field, input) in new[] {
            ("photo", "src", "assets/new.png"), ("caption", "style.fontFamily", "Segoe UI"),
            ("caption", "style.fontSize", "18"), ("caption", "style.fontWeight", "600"),
            ("caption", "style.fontStyle", "italic"), ("caption", "style.underline", "true"),
            ("caption", "style.color", "#111111"),
            ("two", "stroke", "#123456"), ("two", "strokeWidth", "2"), ("two", "radius", "8"),
            ("photo", "opacity", "0.75"), ("photo", "x", "10"), ("photo", "y", "20"),
        }) Call(mobile.Edit(node, field, InspectorScope.Parse(field, input)));
        var rows = LayerRow.Flatten(Read(mobile)["screen"]!).ToDictionary(r => r.Id, r => r.Node);
        var caption = rows["caption"]["text"]!;
        Check(caption["fontSize"]!.GetValue<double>() == 18 && caption["underline"]!.GetValue<bool>()
            && caption["fontStyle"]!.ToString() == "italic", "type");
        Check(rows["photo"]["src"]!.ToString().EndsWith("new.png") && rows["two"]["radius"]!.GetValue<double>() == 8,
            "image and appearance");
    }
}
