using System.Text.Json;
using System.Text.Json.Nodes;
using Screens.Models;

namespace Screens;

static class PhaseThirteen {
    public static void Run(Core core) {
        static void Check(bool ok, string step) {
            if (!ok) throw new Exception("Responsive canvas failed at " + step);
        }
        const string screen = "home";
        JsonNode Call(object command) => core.Call(JsonSerializer.Serialize(command));
        JsonNode Read(string? breakpoint) => Call(new { cmd = "screen", screen, breakpoint });
        CanvasDocument Tree(string? breakpoint) {
            var reply = Read(breakpoint);
            return new(reply["document"]!, reply["screen"]!);
        }
        void Undo() => Call(new { cmd = "undo" });
        var frames = Call(new { cmd = "board", screen })["frames"]!.AsArray();
        var board = new WidthBoard(frames, "md");
        Check(board.Hit(0, 0) == 1 && board.Hit(-board.Active.X, 0) == 0 &&
              board.Hit(board.Width - board.Active.X - 1, 1) == 2 && board.Hit(-1, 0) == -1, "frame hit and gap");
        var original = Read(null)["document"]!;
        var lg = original["breakpoints"]!["lg"]!.DeepClone();
        var tree = Tree("md");
        var rect = LayerRow.Flatten(Read("md")["screen"]!).Single(r => r.Id == "create-account").Node["rect"]!;
        double x = CanvasDocument.Number(rect, "x") + CanvasDocument.Number(rect, "w") - 1;
        double y = CanvasDocument.Number(rect, "y") + 1;
        var slot = tree.Insertion(x, y, "sign-in");
        Check(slot is { Parent: "actions", Index: 1, Line.Width: 0 }, "row insertion");
        var gesture = new CanvasGesture(1, Operation.Move, x - 200, y, default, "sign-in", 0, 0);
        Call(gesture.Finish(tree, new ViewTransform { Zoom = 1 }, x, y, "md")!);
        string First(string? bp) => Tree(bp).Source("actions")!["children"]![0]!["id"]!.ToString();
        Check(First(null) == "sign-in" && First("md") == "create-account", "scoped reorder");
        Undo();
        Check(First("md") == "sign-in", "undo reorder");
        Call(new { cmd = "redo" });
        Call(new { cmd = "remove_breakpoint", screen, name = "md" });
        Check(JsonNode.DeepEquals(lg, Read(null)["document"]!["breakpoints"]!["lg"]), "keep wider overrides");
        using (var reopened = Core.Open(core.Root)) {
            var saved = reopened.Call("""{"cmd":"screen","screen":"home"}""")["document"]!["breakpoints"]!;
            Check(saved["md"] == null && JsonNode.DeepEquals(lg, saved["lg"]), "reload removal");
        }
        Undo();
        Check(First("md") == "create-account", "restore order");
        Undo();
        Call(new { cmd = "add_node", screen, breakpoint = "md", parent = "actions", node = tree.Source("sign-in"), copy = true });
        Check(Tree(null).Source("sign-in-2")!["visible"]!.GetValue<bool>() == false, "hidden below breakpoint");
        Undo();
        Call(new { cmd = "remove_node", screen, breakpoint = "md", node = "title" });
        Check(Tree(null).Source("title") != null && Tree("md").Source("title")!["visible"]!.GetValue<bool>() == false, "hide only");
        Undo();
        Call(new { cmd = "move_into", screen, breakpoint = "md", node = "subtitle", parent = "card", index = 1 });
        Check(CanvasDocument.Parent(Tree(null).Source("subtitle")) == "card", "shared tree");
        Undo();
        Check(JsonNode.DeepEquals(original, Read(null)["document"]), "restore fixture");
    }
}
