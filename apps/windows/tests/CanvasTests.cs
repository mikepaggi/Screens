using System.Text.Json;
using System.Text.Json.Nodes;
using System.Xml.Linq;
using Screens.Models;

namespace Screens;

static class CanvasTests {
    public static void Run(Core core, string output) {
        const string screen = "draft";
        JsonNode Call(object command) => core.Call(JsonSerializer.Serialize(command));
        JsonNode Read() => Call(new { cmd = "screen", screen });
        CanvasDocument Tree() {
            var reply = Read();
            return new(reply["document"]!, reply["screen"]!);
        }
        static void Check(bool ok, string step) {
            if (!ok) throw new Exception("Canvas test failed at " + step);
        }
        Check(ViewTransform.Reveal(-100, 34, 490) == 108, "reveal heading above viewport");
        Check(ViewTransform.Reveal(480, 34, 490) == -32, "reveal clipped heading");
        Check(ViewTransform.Reveal(40, 34, 490) == 0, "keep visible heading still");
        Check(ViewTransform.Reveal(-50, 844, 490) == 0, "keep oversized page still");
        var create = new { cmd = "new_screen", template = "blank", screen, id = screen, name = "Draft" };
        Call(create);
        var tokens = Call(new { cmd = "tokens" })["tokens"]!.AsArray();
        Call(Tree().Add(tokens, "card", "page", 40, 60, 220, 120, null, false));
        Call(Tree().Add(tokens, "heading", "card", 50, 70, 0, 0, "Welcome", true));
        foreach (double zoom in new[] { 0.54, 1.0, 2.25 }) {
            var view = new ViewTransform { Zoom = zoom, PixelScale = 1.5, OffsetX = -13, OffsetY = 27 };
            var at = view.CanvasPoint(56, 78);
            var (x, y) = view.Document(at.X, at.Y);
            var hit = Call(new { cmd = "hit", screen, x, y });
            Check(hit["node"]!.ToString() == "heading", "zoomed hit");
        }
        var path = Path.Combine(core.Root, "screens", "draft.json");
        void Reject(object command) {
            var before = File.ReadAllBytes(path);
            try { Call(command); throw new Exception("Accepted " + command); }
            catch (CoreException) { Check(before.SequenceEqual(File.ReadAllBytes(path)), "rejection"); }
        }
        Reject(create);
        Reject(new { cmd = "new_screen", name = "Invalid", id = "../escape" });
        Reject(new { cmd = "set", screen, node = "card", field = "fill", value = "#123456" });
        Reject(new { cmd = "resize_node", screen, node = "card", width = 300, height = -1 });
        Reject(new { cmd = "move_into", screen, node = "card", parent = "card" });
        var viewport = new ViewTransform { Zoom = 0.5, OffsetX = 10, OffsetY = 20, PixelScale = 1.5 };
        var cardBox = new CanvasBox(30, 50, 110, 60);
        var original = File.ReadAllBytes(path);
        foreach (var operation in new[] { Operation.Move, Operation.Resize }) {
            var cancelled = new CanvasGesture(1, operation, 50, 80, cardBox, "card", 0, 0);
            Check(cancelled.Preview(90, 110) != cardBox, "gesture preview");
            cancelled.Cancel();
            if (cancelled.Finish(Tree(), viewport, 90, 110) is object late) Call(late);
            Check(original.SequenceEqual(File.ReadAllBytes(path)), "cancel and late release");
        }
        var move = new CanvasGesture(1, Operation.Move, 50, 80, cardBox, "card", 0, 0);
        Call(move.Finish(Tree(), viewport, 55, 80.5)!);
        Check(move.Finish(Tree(), viewport, 55, 80.5) == null, "ignore duplicate release");
        var moved = Read()["document"]!;
        var resize = new CanvasGesture(1, Operation.Resize, 145, 110.5, move.Preview(55, 80.5), "card", 0, 0);
        Call(resize.Finish(Tree(), viewport, 155, 120.5)!);
        Call(new { cmd = "undo" });
        Check(JsonNode.DeepEquals(moved, Read()["document"]), "atomic resize");
        Call(new { cmd = "redo" });
        Check(Tree().FrameAt(55, 65) == "card", "frame hit");
        var drop = new CanvasGesture(1, Operation.Move, 45, 60, new(40, 55.5, 60, 17), "heading", 0, 0);
        Call(drop.Finish(Tree(), viewport, 55, 135)!);
        var dropped = Tree().Source("heading")!;
        Check(CanvasDocument.Parent(dropped) == "page" && dropped["absolute"]!.GetValue<bool>() &&
            dropped["y"]!.GetValue<double>() == 221, "drop onto auto layout preserves preview");
        Call(new { cmd = "undo" });
        Check(CanvasDocument.Parent(Tree().Source("heading")) == "card", "undo auto layout drop");
        Call(new { cmd = "add_node", screen, parent = "page", node = Tree().Source("card"), copy = true });
        Check(CanvasDocument.Parent(Tree().Source("heading-2")) == "card-2", "copy subtree");
        Call(new { cmd = "reorder_node", screen, node = "card-2", index = 0 });
        Call(new { cmd = "undo" });
        Call(new { cmd = "redo" });
        using (var reopened = Core.Open(core.Root)) {
            var page = reopened.Call("""{"cmd":"screen","screen":"draft"}""")["document"]!["children"]![0]!;
            var card = page["children"]![1]!;
            Check(card["id"]!.ToString() == "card" && card["x"]!.GetValue<double>() == 50 &&
                card["width"]!.GetValue<double>() == 240 && card["children"]![0]!["text"]!.ToString() == "Welcome", "reload");
        }
        Call(new { cmd = "move_into", screen, node = "heading", parent = "card-2", dx = 21, dy = 16 });
        Check(Tree().Source("heading")!["x"]!.GetValue<double>() == 15, "drop");
        Call(new { cmd = "undo" });
        Check(CanvasDocument.Parent(Tree().Source("heading")) == "card", "undo drop");
        Call(new { cmd = "group", screen, nodes = new[] { "heading" }, id = "group" });
        Check(CanvasDocument.Parent(Tree().Source("heading")) == "group", "group");
        Call(new { cmd = "ungroup", screen, node = "group" });
        Check(CanvasDocument.Parent(Tree().Source("heading")) == "card", "ungroup");
        Call(new { cmd = "set", screen, node = "heading-2", field = "text", value = "Sibling" });
        Call(new { cmd = "set", screen, node = "card", field = "name", value = "My card" });
        Check(Tree().Source("card")!["name"]!.ToString() == "My card", "rename");
        Call(new { cmd = "remove_node", screen, node = "card-2" });
        Check(Tree().Source("heading-2") == null, "delete subtree");
        Call(new { cmd = "undo" });
        var png = Path.Combine(output, "screen.png");
        Call(new { cmd = "export_png", screen, path = png });
        Check(File.ReadAllBytes(png).Take(8).SequenceEqual(new byte[] {137,80,78,71,13,10,26,10}), "PNG");
        XDocument Svg(string? node) {
            var path = Path.Combine(output, (node ?? "screen") + ".svg");
            Call(new { cmd = "export_svg", screen, node, path });
            return XDocument.Load(path);
        }
        var full = Svg(null).Root!.Value;
        var selected = Svg("card").Root!.Value;
        Check(full.Contains("Sibling") && selected.Contains("Welcome") && !selected.Contains("Sibling"), "isolated SVG");
        // Windows rejects writes while another program has the export open exclusively.
        foreach (var (cmd, file) in new[] { ("export_png", png), ("export_svg", Path.Combine(output, "screen.svg")) }) {
            var exported = File.ReadAllBytes(file);
            var design = File.ReadAllBytes(path);
            using (File.Open(file, FileMode.Open, FileAccess.Read, FileShare.None)) {
                try {
                    Call(new { cmd, screen, path = file });
                    throw new Exception("Overwrote locked export");
                } catch (CoreException error) {
                    Check(error.Message.Contains(file), $"{cmd} error omitted the destination: {error.Message}");
                }
            }
            Check(exported.SequenceEqual(File.ReadAllBytes(file)), "failed export preserved original");
            Check(design.SequenceEqual(File.ReadAllBytes(path)), "failed export preserved design");
        }
        var beforeImport = Read()["document"];
        Call(new { cmd = "import_svg", screen, id = "icon", label = "Icon", ink = "{color.accent.default}",
            svg = """<svg width="20" height="20" xmlns="http://www.w3.org/2000/svg"><path d="M0 0H20V20Z"/></svg>""" });
        Check(Tree().Source("icon") != null, "import");
        Call(new { cmd = "undo" });
        Check(JsonNode.DeepEquals(beforeImport, Read()["document"]), "undo import");
    }
}
