using System.Text.Json;
using System.Text.Json.Nodes;
using Screens.Models;

namespace Screens;

static class OrganizationTests {
    static void Check(bool ok, string step) {
        if (!ok) throw new Exception("Project review failed at " + step);
    }

    public static void Run(string root, Func<object, JsonNode> remote) {
        var source = Directory.CreateDirectory(Path.Combine(root, "ExampleApp")).FullName;
        File.WriteAllText(Path.Combine(source, "package.json"), """{"name":"fixture","dependencies":{"next":"14"}}""");
        File.WriteAllText(Path.Combine(source, "chosen.css"), ":root { --chosen: #012345; }");
        File.WriteAllText(Path.Combine(source, "other.css"), ":root { --other: #abcdef; }");
        JsonNode Scan(object request) => Core.RemoteCall(source, JsonSerializer.Serialize(request));
        var imported = Path.Combine(root, "Imported.screens");
        var planned = Scan(new { cmd = "setup_suggest", answers = new { folder = imported,
            apps = new[] { "package.json" }, platforms = new[] { "web", "ios" }, tokenFiles = new[] { "chosen.css" },
            start = "blank", linkCode = false } })["suggestion"]!["setup"]!;
        Scan(new { cmd = "setup_create", setup = planned });
        using (var importedProject = Core.Open(imported)) {
            var tokens = importedProject.Call("""{"cmd":"tokens"}""")["tokens"]!.ToJsonString();
            Check(tokens.Contains("chosen") && !tokens.Contains("other"), "selected token files");
        }

        var folder = Path.Combine(root, "Review.screens");
        var answers = new { folder, name = "Review", platforms = new[] { "ios", "web" },
            start = "starter", tokens = "starter", linkCode = false };
        var setup = remote(new { cmd = "setup_suggest", answers })["suggestion"]!["setup"]!;
        Check(setup["platforms"]![0]!.ToString() == "ios" && !Directory.Exists(folder), "setup preview");
        remote(new { cmd = "setup_create", setup });
        const string screen = "home", section = "flow";
        using (var core = Core.Open(folder)) {
            JsonNode Call(object request) => core.Call(JsonSerializer.Serialize(request));
            JsonNode Plan() => Call(new { cmd = "plan_platform", platform = "android" })["changes"]!;
            var before = Plan();
            Check(JsonNode.DeepEquals(before, Plan()) && before.AsArray().Count > 0, "cancel");
            var changes = new[] { before[0]!["id"]!.ToString() };
            Call(new { cmd = "add_platform", platform = "android", changes });
            Check(Plan().AsArray().Count == before.AsArray().Count - 1, "exclusions");
            Call(new { cmd = "undo" });
            Check(JsonNode.DeepEquals(before, Plan()), "undo platform");
            Call(new { cmd = "new_section", name = "Flow", columns = 1, screens = new[] { screen } });
            Call(new { cmd = "set_section", section, name = "Journey", addNote = new { text = "Before" } });
            var note = Call(new { cmd = "all_screens" })["notes"]![0]!["id"]!.ToString();
            OverviewMap Map() => new(Call(new { cmd = "all_screens" }),
                Call(new { cmd = "project" })["screens"]!.AsArray().Select(s => new ScreenRow(s!)).ToList());
            var map = Map();
            var placedHome = map.Items.Single(i => i.Key == "Open.home");
            var card = map.Items.Single(i => i.Key == $"Read.flow.{note}");
            Check(map.Drop(card, -500, -500, 0, "After") == null, "notes stay in section");
            Call(map.Drop(card, placedHome.Right - 1, placedHome.Box.Y + 2, 0, "After")!.Command);
            map = Map();
            placedHome = map.Items.Single(i => i.Key == "Open.home");
            Call(map.Drop(map.Items.Single(i => i.Key == "Open.settings"), placedHome.Box.X, placedHome.Box.Y, 0)!.Command);
            Check(Call(new { cmd = "all_screens" })["notes"]![0]!["screensBefore"]!.GetValue<int>() == 2, "note order");
            Call(new { cmd = "new_section", name = "Other" });
            Call(new { cmd = "place_screen", screen = "settings", section = "other", index = 0 });
            map = Map();
            var other = map.Items.Single(i => i.Key == "Arrange.other");
            var flow = map.Items.Single(i => i.Key == "Arrange.flow");
            Call(map.Drop(other, 0, flow.Bottom, flow.Bottom - other.Box.Y)!.Command);
            Check(Map().Items.First(i => i.Kind == "sections").Id == section, "move section below another");
            Call(new { cmd = "undo" });
            Check(Map().Items.First(i => i.Kind == "sections").Id == "other", "undo section drag");
            Call(new { cmd = "redo" });
            Call(new { cmd = "place_screen", screen = "settings", section = (string?)null, index = 0 });
            var unfiled = Call(new { cmd = "project" })["screens"]![0]!;
            Check(unfiled["id"]!.ToString() == "settings" && unfiled["section"] == null, "move out of a section");
            Call(new { cmd = "place_screen", screen = "settings", section, index = 0 });
            var saved = Call(new { cmd = "project" });
            Call(new { cmd = "set_section", section, notes = new Dictionary<string, object?> { [note] = null } });
            Check(Call(new { cmd = "all_screens" })["notes"]!.AsArray().Count == 0, "remove note");
            Call(new { cmd = "undo" });
            Call(new { cmd = "remove_section", section });
            var remaining = Call(new { cmd = "project" });
            Check(remaining["sections"]!.AsArray().All(s => s!["id"]!.ToString() != section) &&
                remaining["screens"]!.AsArray().Where(s => s!["id"]!.ToString() is "home" or "settings")
                    .Count(s => s!["section"] == null) == 2, "removal keeps both screens unsectioned");
            Call(new { cmd = "undo" });
            Check(JsonNode.DeepEquals(saved["sections"], Call(new { cmd = "project" })["sections"]), "restore section and notes");

            var copy = Call(new { cmd = "new_screen", from = screen, area = "exploration" })["id"]!.ToString();
            Call(new { cmd = "set_state", screen = copy, name = "empty", notNeeded = "Always has content" });
            Check(Call(new { cmd = "screen", screen = copy })["states"]!["empty"]!.ToString() == "notNeeded", "not needed");
            Call(new { cmd = "remove_state", screen = copy, name = "empty" });
            Call(new { cmd = "set_state", screen = copy, name = "review", when = "Reviewing the design" });
            Call(new { cmd = "set_behavior", screen = copy, node = "sign-in", shows = "review" });
            Call(new { cmd = "rename_state", screen = copy, name = "review", to = "reviewing" });
            var scope = new InspectorScope(copy, null, "reviewing");
            Call(scope.Edit("logo", "visible", false));
            Check(Call(new { cmd = "screen", screen = copy, state = "reviewing" })["overrides"]!["logo"]!["visible"]!.GetValue<bool>() == false, "hidden");
            Call(scope.Layout("logo", "reset_layer"));
            var target = Call(new { cmd = "screen", screen = copy })["document"]!["behavior"]!["layers"]!["sign-in"]!["shows"]!;
            Check(target.ToString() == "reviewing", "follow rename");
            Call(new { cmd = "screen", screen = copy, state = target, asShown = true });
            Check(Call(new { cmd = "promote", screen = copy, check = true })["ready"]!.GetValue<bool>(), "promotion preview");
            Call(new { cmd = "promote", screen = copy });
            var view = new ViewTransform { Zoom = 2, OffsetX = -20, OffsetY = 10, PixelScale = 1.5 };
            CanvasGesture Pin() => new(1, Operation.Comment, 128, 180, default, null, 0, 0);
            var gesture = Pin();
            Check(gesture.FinishPin(view, 28, 60) == new CanvasBox(24, 25, 50, 60), "reverse zoomed area");
            Check(gesture.FinishPin(view, 28, 60) == null, "single commit");
            gesture = Pin();
            gesture.Cancel();
            Check(gesture.FinishPin(view, 28, 60) == null, "cancelled pin");
            Check(Pin().FinishPin(view, 130, 182) == new CanvasBox(75, 86, 0, 0), "point with jitter");
            var comment = Call(new { cmd = "add_comment", screen, x = 24, y = 25, w = 50, h = 60, text = "Check spacing" })["comment"]!;
            Call(new { cmd = "reply_comment", screen, comment, text = "Done" });
            Call(new { cmd = "resolve_comment", screen, comment });
            Call(new { cmd = "add_comment", screen, node = "title", text = "Review title" });
            Call(new { cmd = "add_comment", screen, x = 75, y = 86, text = "Review point" });
            var open = ReviewText.OpenThreads(screen, Call(new { cmd = "screen", screen })["document"]!["comments"]!.AsArray());
            Check(open.Contains("Review title") && open.Contains("Review point") && !open.Contains("Check spacing"), "only open threads");
            Call(new { cmd = "undo" });
            Call(new { cmd = "undo" });
            Call(new { cmd = "reload_if_changed", track = true });
            using var editor = Core.Open(folder);
            void External() {
                foreach (var id in new[] { screen, "settings" })
                    editor.Call(JsonSerializer.Serialize(new { cmd = "set", screen = id, node = "page", field = "opacity", value = .99 }));
            }
            JsonNode Reload() {
                Call(new { cmd = "reload_if_changed", track = true });
                return Call(new { cmd = "outside_changes" });
            }
            External();
            try {
                Call(new { cmd = "remove_section", section, ifUnchanged = true });
                throw new Exception("Stale section removal accepted");
            } catch (CoreException e) when (e.Message.Contains("Project changed")) { }
            try {
                Call(new { cmd = "remove_comment", screen, comment, ifUnchanged = true });
                throw new Exception("Stale dialog accepted");
            } catch (CoreException e) when (e.Message.Contains("Project changed")) { }
            var summary = Reload();
            var group = summary["group"]!;
            Check(summary["screens"]!.AsArray().Count == 2, "two outside edits");
            foreach (var id in new[] { screen, "settings" })
                Check(Call(new { cmd = "outside_layers", screen = id, group = group["id"] })["layers"]!.AsArray().Count > 0, "outlines");
            Call(new { cmd = "undo_outside", group = group["id"], steps = group["steps"] });
            Check(Call(new { cmd = "screen", screen })["document"]!["children"]![0]!["opacity"] == null, "batch undo");
            External();
            Call(new { cmd = "close_outside", group = Reload()["group"]!["id"] });
        }
        using var reopened = Core.Open(folder);
        var project = reopened.Call("""{"cmd":"project"}""");
        var home = reopened.Call("""{"cmd":"screen","screen":"home"}""")["document"]!;
        Check(project["sections"]![0]!["screens"]![0]!.ToString() == "settings" &&
            home["states"]!["reviewing"] != null && project["explorations"]!.AsArray().Count == 0, "production and order");
        Check(home["children"]![0]!["opacity"]!.GetValue<double>() > .6, "dismiss");
        var thread = home["comments"]![0]!;
        var request = ReviewText.Agent(screen, thread);
        Check(thread["resolved"]!.GetValue<bool>() && request.Contains("Check spacing") && request.Contains("Done")
            && request.Contains("50") && request.Contains("home"), "resolved thread and agent request");
    }
}
