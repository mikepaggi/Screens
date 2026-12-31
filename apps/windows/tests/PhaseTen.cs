using System.Text.Json;
using System.Text.Json.Nodes;
using Screens.Models;

namespace Screens;

static class PhaseTen {
    static void Check(bool ok, string why) {
        if (!ok) throw new Exception(why);
    }

    public static void Run(string folder, Core core, string root) {
        CheckDiscoveryAndHistory(root);
        JsonNode Call(object command) => core.Call(JsonSerializer.Serialize(command));
        const string screen = "home";
        void Undo() => Call(new { cmd = "undo" });
        JsonNode Read(string? locale = null) => Call(new { cmd = "screen", screen, locale });
        var original = Read()["document"]!.ToJsonString();
        var points = new[] { new { x = 290, y = 20 }, new { x = 340, y = 50 }, new { x = 300, y = 90 } };
        var pen = new { id = "pen", stroke = "{color.text.primary}", strokeWidth = 2 };
        Call(new { cmd = "add_path", screen, node = pen, subpaths = new[] { new { anchors = points, closed = true } } });
        Call(new { cmd = "add_path", screen, node = new { id = "pencil", stroke = pen.stroke, strokeWidth = 2 }, points });
        Check(PathPoint.Read(Call(new { cmd = "path", screen, node = "pencil" })).Count() >= 2, "freehand");
        Undo();
        Undo();
        foreach (var (id, x) in new[] { ("a", 300), ("b", 320) })
            Call(new { cmd = "add_node", screen, node = new { id, type = "rect", x, y = 40, width = 40, height = 40, fill = "{color.accent.default}" } });
        var nodes = new[] { "a", "b" };
        var saved = Read()["document"]!.ToJsonString();
        foreach (string op in new[] { "union", "subtract", "intersect", "exclude" }) {
            var preview = Call(new { cmd = "preview", screen, node = "a", nodes, op });
            Check(preview["document"]!.ToJsonString() != saved, "preview " + op);
            Call(new { cmd = "end_preview" });
            Check(Read()["document"]!.ToJsonString() == saved, "cancel");
            Call(new { cmd = "combine", screen, nodes, op });
            Check(JsonNode.DeepEquals(Read()["document"], preview["document"]), "apply " + op);
            Undo();
            Check(Read()["document"]!.ToJsonString() == saved, "undo " + op);
        }
        Undo();
        Undo();
        Call(new { cmd = "add_span", screen, node = "title", words = "Welcome", span = new { style = new { fontWeight = 700 } } });
        Call(new { cmd = "add_span", screen, node = "title", words = "back", span = new { link = true, style = new { underline = true } } });
        Check(Read()["readingOrder"]!.AsArray().Any(n => n!["role"]?.ToString() == "link" && n["name"]?.ToString() == "back"), "link");
        Undo();
        Undo();
        Call(new { cmd = "extract_strings", screen, strings = new[] { new { node = "title", field = "text", id = "welcome" } } });
        var source = File.ReadAllBytes(Path.Combine(folder, "strings", "en.arb"));
        Call(new { cmd = "set_strings", locale = "ar", strings = new { welcome = new string('م', 120) } });
        Check(Read("ar")["textProblems"]!.AsArray().Any(p => p!["node"]!.ToString() == "title"), "translated overflow");
        Check(Read("ar-XB")["screen"] != null && Read("en-XA")["screen"] != null, "test locales");
        try {
            Call(new { cmd = "set_strings", locale = "ar-XB", strings = new { welcome = "invalid" } });
            throw new Exception("wrote a test locale");
        } catch (CoreException) { }
        using (var reopened = Core.Open(folder))
            Check(reopened.Call("""{"cmd":"strings","locale":"ar"}""")["strings"]!.AsArray().Any(s => s!["id"]!.ToString() == "welcome"), "reload");
        Check(source.SequenceEqual(File.ReadAllBytes(Path.Combine(folder, "strings", "en.arb"))), "source unchanged");
        Undo();
        Undo();
        Check(Read()["document"]!.ToJsonString() == original, "undo to original");

        var clock = new PlaybackClock();
        clock.Reset(false);
        Check(clock.Time < 0 && !clock.Running, "reduced motion starts still");
        clock.Play();
        clock.FollowSettings(false);
        Check(clock.Running && clock.Time >= 0, "explicit play under reduced motion");
        clock.Pause();
        double paused = clock.Time;
        Check(clock.Paused && clock.Time == paused, "paused");
        clock.Resume();
        Check(clock.Running && clock.Time >= paused, "resume at paused time");
        clock.FollowSettings(true);
        clock.FollowSettings(false);
        Check(clock.Time < 0, "system setting stops motion");

        var assets = Directory.CreateDirectory(Path.Combine(folder, "assets"));
        const string src = "assets/motion.json";
        File.WriteAllText(Path.Combine(assets.FullName, "motion.json"), """
            {"v":"5.5.7","fr":30,"ip":0,"op":60,"w":40,"h":40,"assets":[],"layers":[
            {"ty":1,"nm":"red","ip":0,"op":30,"st":0,"sr":1,"ks":{},"sw":40,"sh":40,"sc":"#ff0000"}]}
            """);
        Check(Call(new { cmd = "motion", src })["motion"]!["duration"]!.GetValue<double>() == 2, "duration");
        Call(new { cmd = "add_node", screen, node = new { id = "movie", type = "image", src, x = 0, y = 0, width = 40, height = 40, a11y = new { hidden = true } } });
        var scope = new InspectorScope(screen, null, null);
        Call(scope.Edit("movie", "playback.loop", false));
        byte[] Export() {
            var path = Path.Combine(root, "still.png");
            Call(new { cmd = "export_png", screen, path });
            return File.ReadAllBytes(path);
        }
        Call(scope.Edit("movie", "playback.still", .25));
        var first = Export();
        Call(scope.Edit("movie", "playback.still", 1.25));
        Check(!Export().SequenceEqual(first), "different exported stills");
        Undo();
        Check(Export().SequenceEqual(first), "undo exported still");
        Undo();
        Undo();
        Undo();
        File.Delete(Path.Combine(assets.FullName, "motion.json"));
    }

    static void CheckDiscoveryAndHistory(string root) {
        var app = Directory.CreateDirectory(Path.Combine(root, "web"));
        File.WriteAllText(Path.Combine(app.FullName, "package.json"), """{"name":"shop","dependencies":{"next":"16"}}""");
        foreach (string route in new[] { "cart", "account", "skipped" }) {
            var page = Directory.CreateDirectory(Path.Combine(app.FullName, "app", route));
            File.WriteAllText(Path.Combine(page.FullName, "page.tsx"), "");
        }
        var local = Directory.CreateDirectory(Path.Combine(root, "Web.screens"));
        File.WriteAllText(Path.Combine(local.FullName, "screens.json"), """{"format":"screens/0","name":"Shop","codeRoot":".."}""");
        using (var session = Core.Open(local.FullName))
            session.Call("""{"cmd":"git_prepare"}""");
        var init = new System.Diagnostics.ProcessStartInfo("git") { WorkingDirectory = app.FullName, UseShellExecute = false };
        init.ArgumentList.Add("init");
        init.ArgumentList.Add("-q");
        using var git = System.Diagnostics.Process.Start(init)!;
        git.WaitForExit();
        Check(git.ExitCode == 0, "create outer repository");
        string moved = Path.Combine(app.FullName, "Web.screens");
        Directory.Move(local.FullName, moved);
        using var review = Core.Open(moved);
        JsonNode Request(object request) => review.Call(JsonSerializer.Serialize(request));
        var pages = Request(new { cmd = "app_screens" })["apps"]![0]!["screens"]!.AsArray();
        var screens = pages.Where(p => p!["route"]!.ToString() != "/skipped")
            .Select(p => new { route = p!["route"], source = p["source"] }).ToArray();
        var text = Request(new { cmd = "import_request", screens })["text"]!.ToString();
        Check(text.Contains("app/cart/page.tsx") && text.Contains("app/account/page.tsx") && !text.Contains("skipped"), "selected routes only");
        JsonNode History() => Request(new { cmd = "git_status" })["history"]!;
        Check(History()["surrounding"]!["name"]!.ToString() == "web", "surrounding repo");
        var backup = Request(new { cmd = "git_choose", choice = "switch" })["backup"]!["folder"]!.ToString();
        Check(Directory.Exists(backup) && !History()["local"]!.GetValue<bool>(), "saved local history");
        Request(new { cmd = "git_choose", choice = "restore" });
        Check(History()["local"]!.GetValue<bool>() && Directory.Exists(Path.Combine(moved, ".git")), "restored local history");
    }
}
