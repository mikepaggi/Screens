using System.Text.Json;
using System.Text.Json.Nodes;
using Screens.Models;

namespace Screens;

static class PlatformTests {
    static void Check(bool ok, string step) {
        if (!ok) throw new Exception("Linked platforms failed at " + step);
    }

    public static void Run(string root, Func<object, JsonNode> remote) {
        var folder = Path.Combine(root, "Platforms.screens");
        var prefsFile = Path.Combine(root, "prefs.json");
        var setup = remote(new { cmd = "setup_suggest", answers = new { folder, name = "Platforms",
            start = "starter", tokens = "starter", linkCode = false } })["suggestion"]!["setup"]!;
        remote(new { cmd = "setup_create", setup });
        using (var core = Core.Open(folder)) {
            JsonNode Call(object command) => core.Call(JsonSerializer.Serialize(command));
            List<ScreenRow> Screens() {
                var project = Call(new { cmd = "project" });
                return project["screens"]!.AsArray().Concat(project["explorations"]!.AsArray())
                    .Select(s => new ScreenRow(s!)).ToList();
            }
            var screens = Screens();
            Check(new PlatformRows(screens, true).Versions(screens[0]).Length == 0, "standalone");
            foreach (var (screen, platform) in new[] { ("home", "macos"), ("settings", "ipados") }) {
                Call(new { cmd = "set_view", screen, view = "main-window", platform });
                Call(new { cmd = "set_state", screen, name = "review", when = "During review" });
            }
            Call(new { cmd = "set_state", screen = "home", name = "other", when = "Other" });
            Call(new { cmd = "new_section", name = "Flow", screens = new[] { "home", "settings" } });
            var copy = Call(new { cmd = "new_screen", from = "home", area = "exploration" })["id"]!.ToString();
            screens = Screens();
            var rows = new PlatformRows(screens, true);
            var home = screens.Single(s => s.Id == "home");
            var ipad = screens.Single(s => s.Id == "settings");
            Check(rows.Versions(screens.Single(s => s.Id == copy)).Length == 0, "exploration");
            Check(rows.Label(home) == "Main Window · Mac, iPad" && rows.First(home) && !rows.First(ipad), "combined row");
            Check(new PlatformRows(screens, false).Members(ipad).Single() == ipad, "separate rows");
            // The position after a combined destination counts both screens.
            var single = new ScreenRow(JsonNode.Parse("""{"id":"next","name":"Next","section":"flow"}""")!);
            var positions = rows.Positions([home, ipad, single], single, "flow").ToArray();
            Check(positions.Select(p => p.Index).SequenceEqual([0, 2]), "do not split a destination row");
            var outside = new ScreenRow(JsonNode.Parse("""
                {"id":"other","name":"Home, iPhone","view":"main-window","platform":"ios","section":"flow"}
                """)!) { Outside = true };
            Check(new PlatformRows([home, outside], true).Label(home) == "Home · Mac, iPhone · Changed outside",
                "shared name and outside badge on companion");
            Check(ipad.StateFor("review") == "review" && ipad.StateFor("other") == null, "shared and missing state");
            var prefs = PlatformPreferences.Load(prefsFile);
            Check(prefs.Combine && !prefs.Strip, "defaults");
            prefs.Strip = true;
            prefs.Last[home.View!] = ipad.Platform!;
            prefs.Save(prefsFile);
            Check(rows.Open(home, null, prefs) == ipad && rows.Open(ipad, home.Id, prefs) == home, "active before remembered");
            string Snapshot() => string.Join("", Directory.GetFiles(folder, "*.json", SearchOption.AllDirectories)
                .Order().Select(File.ReadAllText));
            var before = Snapshot();
            var frames = Call(new { cmd = "board", screen = ipad.Id, platforms = true })["frames"]!.AsArray();
            var board = new WidthBoard(frames, ipad.Id, true);
            var transform = new ViewTransform { OffsetX = 17 + board.Active.X * .4, OffsetY = -23, Zoom = .4, PixelScale = 1 };
            var p = transform.Document(57, 17);
            Check(board.Screen(board.Hit(p.X, p.Y)) == home.Id && board.Hit(-1, 0) == -1 &&
                board.Screen(board.Hit(1, 1)) == ipad.Id, "frame under pan and zoom");
            transform.OffsetX = 17;
            var pixels = new byte[500 * 400 * 4];
            Check(core.Render(ipad.Id, board.RenderKey, "other", pixels, 500, 400, transform, 0, 0).drew &&
                pixels[(50 * 500 + 50) * 4 + 3] > 0 && pixels[(50 * 500 + 250) * 4 + 3] > 0, "both base frames");
            foreach (var s in rows.Versions(home))
                Check(Call(new { cmd = "render", screen = s.Id, scale = .1, state = "review", asShown = true })["png"] != null, "thumbnail");
            Check(before == Snapshot(), "read-only browsing");
            string Read(ScreenRow s) => File.ReadAllText(Path.Combine(folder, "screens", s.Id + ".json"));
            var untouched = Read(home);
            Call(new { cmd = "set", screen = ipad.Id, node = "page", field = "opacity", value = .91 });
            Check(Read(home) == untouched && Read(ipad).Contains("0.91"), "isolated edit");
            Call(new { cmd = "undo" });
            Call(rows.Move(ipad, null, 0));
            Check(Screens().Where(s => !s.IsExploration).Take(2).Select(s => (s.Id, s.Section))
                .SequenceEqual(new[] { ("home", (string?)null), ("settings", (string?)null) }), "move in row order");
            Call(new { cmd = "undo" });
            Check(before == Snapshot(), "one undo restores grouped placement");
            var map = new OverviewMap(Call(new { cmd = "all_screens" }), screens);
            Call(map.Drop(map.Items.Single(i => i.Key == "Open.settings"), -500, -500, 0)!.Command);
            var split = Screens();
            var separated = new PlatformRows(split, true);
            var moved = split.Single(s => s.Id == ipad.Id);
            Check(moved.Section == null && split.Single(s => s.Id == home.Id).Section == "flow" &&
                separated.Members(moved).Length == 1 && separated.Versions(moved).Length == 2, "split by All Screens drag");
            Call(new { cmd = "undo" });
        }
        using var reopened = Core.Open(folder);
        JsonNode ReadProject(object command) => reopened.Call(JsonSerializer.Serialize(command));
        ScreenRow[] Production() => ReadProject(new { cmd = "project" })["screens"]!.AsArray().Select(s => new ScreenRow(s!)).ToArray();
        var restored = PlatformPreferences.Load(prefsFile);
        var all = Production();
        Check(restored.Strip && new PlatformRows(all, restored.Combine).Open(all[0], null, restored).Id == "settings", "reopen");
        restored.Combine = false;
        restored.Save(prefsFile);
        Check(!PlatformPreferences.Load(prefsFile).Combine &&
            PlatformPreferences.Load(Path.Combine(root, "another.json")).Combine, "grouping scoped to project");
        ReadProject(new { cmd = "reload_if_changed", track = true });
        using (var editor = Core.Open(folder))
            editor.Call("""{"cmd":"set_view","screen":"settings","view":null,"platform":null}""");
        ReadProject(new { cmd = "reload_if_changed", track = true });
        all = Production();
        Check(new PlatformRows(all, true).Versions(all[0]).Length == 0, "outside unlink");
    }
}
