using System.Text.Json;
using System.Text.Json.Nodes;
using Screens.Models;

namespace Screens;

static class SystemTests {
    static void Check(bool ok, string step) {
        if (!ok) throw new Exception("Design system test failed at " + step);
    }

    static void Refused(Action edit, string reason) {
        try { edit(); }
        catch (CoreException e) when (e.Message.Contains(reason, StringComparison.OrdinalIgnoreCase)) { return; }
        throw new Exception("Expected refusal about " + reason);
    }

    static string Snapshot(string path) => string.Join("\n", Directory.EnumerateFiles(path, "*", SearchOption.AllDirectories)
        .Order().Select(file => file + Convert.ToHexString(System.Security.Cryptography.SHA256.HashData(File.ReadAllBytes(file)))));

    static void Components(Func<object, JsonNode> call) {
        const string screen = "home", component = "notice";
        var scope = new InspectorScope(screen, null, null);
        JsonNode Source(string id, string page = screen) =>
            LayerRow.Flatten(call(new { cmd = "screen", screen = page })["document"]!).Single(l => l.Id == id).Node;
        var created = call(new { cmd = "create_component", screen, node = "card", id = component, name = "Notice" });
        var prop = created["props"]!.AsObject().First().Key;
        call(new { cmd = "add_node", screen, parent = "content", node = new { type = "instance", id = "second", component } });
        Check(Usage.Read(call(new { cmd = "component_usages", component })).Count() == 2, "two instances");
        var other = Source("card").ToJsonString();
        call(scope.Edit("second", "props." + prop, "Updated"));
        Check(Source("second")["props"]![prop]!.ToString() == "Updated" && Source("card").ToJsonString() == other, "prop isolation");
        foreach (var id in new[] { "card", "second" }) call(scope.Edit(id, "states", new[] { "hover" }));
        var request = new { cmd = "set_component_look", component, name = "hover",
            node = call(new { cmd = "component", component })["document"]!["root"]!["id"]!.ToString(), field = "radius" };
        call(new { request.cmd, component, request.name, request.node, request.field, value = "{radius.sm}" });
        var preview = call(new { cmd = "component_preview", component, look = "hover" });
        Check(preview["png"]!.ToString().Length > 100 && preview["marks"]!.AsArray().Count >= 2, "state preview");
        var shown = call(new { cmd = "screen", screen })["screen"]!;
        Check(LayerRow.Flatten(shown).Count(l => (l.Id == "second" || l.Id == "card")
            && l.Node["radius"]?.GetValue<double>() == 6) == 2, "both instances refresh");
        call(request);
        Check(call(new { cmd = "component_look", component, request.name })["exists"]!.GetValue<bool>() == false,
            "last reset removes empty state");
        var combined = new { cmd = "set_component_look", component = "button", name = "hover+focus",
            prop = "variant", option = "secondary", node = "button", field = "radius", value = "{radius.md}" };
        call(combined);
        var look = call(new { cmd = "component_look", combined.component, combined.name, combined.prop, combined.option });
        Check(look["layers"]![0]!["changed"]!.AsArray().Any(f => f!.ToString() == "radius"), "combined variant");
        call(new { cmd = "undo" });
        var sibling = Source("app-section", "settings").ToJsonString();
        var settings = call(new { cmd = "screen", screen = "settings" });
        var tree = new CanvasDocument(settings["document"]!, settings["screen"]!);
        var slot = LayerRow.Flatten(settings["screen"]!).Single(r => r.Id == "account-section/rows");
        var rect = slot.Node["rect"]!;
        var x = CanvasDocument.Number(rect, "x") + 2;
        var y = CanvasDocument.Number(rect, "y") + 2;
        Check(tree.FrameAt(x, y) == slot.Id && slot.Spoken.Contains("rows slot"), "canvas and Layers slot");
        var tokens = call(new { cmd = "tokens" })["tokens"]!.AsArray();
        call(tree.Add(tokens, "caption", slot.Id, x, y, 0, 0, "Caption", false));
        Check(Source("caption", "settings")["slot"]!.ToString() == "rows", "canvas slot placement");
        call(new { cmd = "undo" });
        call(new { cmd = "add_node", screen = "settings", parent = "account-section", slot = "rows",
            node = new { type = "instance", component = "list-row", id = "extra" } });
        Check(Source("extra", "settings")["slot"]!.ToString() == "rows"
            && sibling == Source("app-section", "settings").ToJsonString(), "slot isolation");
        call(new { cmd = "move_into", screen = "settings", node = "extra", parent = "app-section", slot = "rows" });
        Check(Source("app-section", "settings")["children"]!.AsArray().Any(n => n!["id"]!.ToString() == "extra"), "move slot");
        call(new { cmd = "undo" });
        Check(sibling == Source("app-section", "settings").ToJsonString(), "undo slot move");
    }

    public static void Run(string root) {
        string Copy(string relative) {
            var source = Path.GetFullPath(Path.Combine(AppContext.BaseDirectory, "../../../../../../examples", relative));
            var dest = Path.Combine(root, Path.GetFileName(source));
            foreach (var file in Directory.EnumerateFiles(source, "*", SearchOption.AllDirectories)) {
                var target = Path.Combine(dest, Path.GetRelativePath(source, file));
                Directory.CreateDirectory(Path.GetDirectoryName(target)!);
                File.Copy(file, target);
            }
            return dest;
        }
        string folder = Copy("starter.screens");
        var cards = Copy("shared-library/cards");
        var shop = Copy("shared-library/shop.screens");
        string shared = Snapshot(cards);
        using (var consumer = Core.Open(shop)) {
            JsonNode Call(object command) => consumer.Call(JsonSerializer.Serialize(command));
            // Shop ships attached. Detaching temporarily leaves its Card instances unresolved.
            Call(new { cmd = "detach_library", force = true });
            var plan = Call(new { cmd = "plan_library", path = cards });
            Check(DesignSystem.List(plan["overrides"]).Contains("color.brand"), "project override");
            Call(new { cmd = "attach_library", path = cards });
            var token = Call(new { cmd = "token", token = "color.surface" });
            Check(DesignSystem.Describe(token["token"]).Contains("color.brand"), "alias");
            Check(Usage.Read(token).Any(u => u.Kind == "component" && u.Id == "card"), "library usage");
            var promoted = Call(new { cmd = "promote_to_token", screen = "shop", node = "page",
                field = "layout.gap", token = "space.special" });
            Check(promoted["reference"]!.ToString() == "{space.special}", "promote");
            Call(new { cmd = "undo" });
            var scope = new InspectorScope("shop", null, null);
            Call(scope.Edit("title", "style.color", "{color.surface}"));
            Check(Usage.Read(Call(new { cmd = "token", token = "color.surface" })).Any(u => u.Layer == "title"), "consumer usage");
            var before = Snapshot(shop);
            Refused(() => Call(scope.Edit("page", "layout.gap", "{color.surface}")), "color");
            Refused(() => Call(new { cmd = "set_component_look", component = "card", name = "hover",
                node = "surface", field = "radius", value = 8 }), "library");
            Check(before == Snapshot(shop) && shared == Snapshot(cards), "rejections leave files intact");
            Call(new { cmd = "undo" });
            Check(!Usage.Read(Call(new { cmd = "token", token = "color.surface" })).Any(u => u.Layer == "title"), "undo");
        }
        using (var core = Core.Open(folder)) {
            JsonNode Call(object command) => core.Call(JsonSerializer.Serialize(command));
            var before = Snapshot(folder);
            var modes = new Dictionary<string, string> { ["color-mode"] = "dark" };
            var light = Call(new { cmd = "screen", screen = "home" });
            var dark = Call(new { cmd = "screen", screen = "home", modes });
            Check(light["screen"]!["background"]!.ToString() != dark["screen"]!["background"]!.ToString(), "preview");
            Check(before == Snapshot(folder), "preview leaves files untouched");
            var tokens = Call(new { cmd = "tokens", field = "layout.gap", modes })["tokens"]!.AsArray();
            Check(tokens.Count > 0 && tokens.All(t => t!["type"]!.ToString() == "dimension"), "compatible picker");
            var wide = new InspectorScope("home", "md", null);
            Call(wide.Edit("card", "layout.gap", "{space.lg}"));
            Check(Usage.Read(Call(new { cmd = "token", token = "space.lg" }))
                .Any(u => u.Layer == "card" && u.Breakpoint == "md"), "breakpoint usage");
            Call(new { cmd = "undo" });
            var scope = new InspectorScope("home", null, null);
            Refused(() => Call(scope.Edit("card", "radius", 7)), "design token");
            Components(Call);
            foreach (var node in new string?[] { null, "actions", "sign-in" }) {
                object Mode(string? mode) => new { cmd = "set_mode", screen = "home", node, collection = "color-mode", mode };
                Call(Mode("dark"));
                Call(Mode(null));
                var doc = Call(new { cmd = "screen", screen = "home" })["document"]!;
                var target = node == null ? doc : LayerRow.Flatten(doc).Single(r => r.Id == node).Node;
                Check(target["modes"]?["color-mode"] == null, "inherit " + node);
                Call(Mode("dark"));
            }
        }
        using var reopened = Core.Open(folder);
        var home = reopened.Call("""{"cmd":"screen","screen":"home"}""")["document"]!;
        Check(LayerRow.Flatten(home).Count(r => r.Node["modes"]?["color-mode"]?.ToString() == "dark") == 3, "reopen");
    }
}
