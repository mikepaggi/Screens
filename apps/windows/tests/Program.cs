using System.Text.Json;
using System.Text.Json.Nodes;
using Screens;
using Screens.Models;

// Run against the same DLL as the app, without starting WinUI.
static void Check(bool condition, string message) {
    if (!condition) throw new Exception(message);
}

var root = Directory.CreateTempSubdirectory("screens-shell-");
Environment.SetEnvironmentVariable("SCREENS_STATE_DIR", Path.Combine(root.FullName, "state"));
try {
    JsonNode Remote(object request) => Core.RemoteCall(root.FullName, JsonSerializer.Serialize(request));
    var setup = Remote(new { cmd = "setup_suggest" })["suggestion"]!["setup"]!;
    setup["name"] = "Sample";
    setup["folder"] = Path.Combine(root.FullName, "Sample.screens");
    var folder = Remote(new { cmd = "setup_create", setup })["folder"]!.ToString();
    using var core = Core.Open(folder);
    JsonNode Call(object request) => core.Call(JsonSerializer.Serialize(request));
    if (args.Contains("--settings") || args.Length == 0) {
        var prefs = new WindowPreferences(true, folder, 2, true);
        prefs.Save();
        Check(WindowPreferences.Load() == prefs, "Saved appearance and startup settings");
        Check(prefs.LaunchFolder(["Screens"]) == folder, "Reopen the saved project");
        Check(prefs.LaunchFolder(["Screens", root.FullName]) == root.FullName, "Explicit folder wins");
        var missing = Path.Combine(root.FullName, "missing");
        Check(prefs.LaunchFolder(["Screens", missing]) == null, "No fallback for missing argument");
        Check((prefs with { LastProject = missing }).LaunchFolder(["Screens"]) == null, "Missing project");
        Check((prefs with { Reopen = false }).LaunchFolder(["Screens"]) == null, "Reopen disabled");
        var colors = JsonNode.Parse("""{"modes":["Light","Dark"]}""")!;
        Check(prefs.AutomaticMode(colors, true) == "Dark" && prefs.AutomaticMode(colors, false) == "Light",
            "Use the collection's original mode names");
        Check(new WindowPreferences().AutomaticMode(colors, true) == null, "Mode following is opt-in");
        colors["byWidth"] = true;
        Check(prefs.AutomaticMode(colors, true) == null, "Keep width-based modes");
        File.WriteAllText(Path.Combine(WindowPreferences.StateDirectory, "window.json"), "{");
        Check(WindowPreferences.Load() == new WindowPreferences(), "Recover from malformed preferences");
        Console.WriteLine("Windows settings checks passed.");
        if (args.Contains("--settings")) return;
    }
    if (args.Contains("--platforms") || args.Length == 0) {
        PlatformTests.Run(root.FullName, Remote);
        Console.WriteLine("Windows linked platform checks passed.");
        if (args.Contains("--platforms")) return;
    }
    if (args.Contains("--phase13") || args.Length == 0) {
        PhaseThirteen.Run(core);
        Console.WriteLine("Windows Phase 13 checks passed.");
        if (args.Contains("--phase13")) return;
    }
    if (args.Contains("--phase10") || args.Length == 0) {
        PhaseTen.Run(folder, core, root.FullName);
        Console.WriteLine("Windows Phase 10 checks passed.");
        if (args.Contains("--phase10")) return;
    }
    if (args.Contains("--organization") || args.Length == 0) {
        OrganizationTests.Run(root.FullName, Remote);
        Console.WriteLine("Windows project organization checks passed.");
        if (args.Contains("--organization")) return;
    }
    if (args.Contains("--system")) {
        SystemTests.Run(root.FullName);
        Console.WriteLine("Windows design system checks passed.");
        return;
    }
    if (args.Contains("--inspector")) {
        InspectorTests.Run(core);
        Console.WriteLine("Windows inspector checks passed.");
        return;
    }
    if (args.Contains("--canvas")) {
        CanvasTests.Run(core, root.FullName);
        Console.WriteLine("Windows canvas checks passed.");
        return;
    }
    JsonNode Project() => Call(new { cmd = "project" });
    JsonNode Screen(string? state = null) => Call(new { cmd = "screen", screen = "home", breakpoint = "md", state, asShown = true });
    LayerRow Title(JsonNode reply) => LayerRow.Flatten(reply["screen"]!).Single(layer => layer.Id == "title");

    Call(new { cmd = "new_section", name = "Main", screens = new[] { "home" } });
    var project = Project();
    var home = new ScreenRow(project["screens"]![0]!);
    Check(home.Section == project["sections"]![0]!["id"]!.ToString(), "section");
    Check(home.Breakpoints().Any(b => b.Id == "md"), "breakpoint");
    var before = Screen();
    ReadingEntry[] Order(JsonNode reply) => ReadingEntry.From(reply, LayerRow.Flatten(reply["screen"]!)).ToArray();
    var order = Order(before);
    Check(order.Select(e => e.Id).SequenceEqual(before["readingOrder"]!.AsArray().Select(e => e!["node"]!.ToString())), "Rust reading order");
    Check(order[0] is { Id: "title", Role: "heading", Level: 1, Name: "Welcome back" }, "heading");
    Check(order.Any(e => e is { Role: "button", Name: "Sign in" } && e.Bounds().Width > 0), "button bounds");
    Check(order.All(e => e.Id != "logo"), "decorative layer");
    var link = Order(JsonNode.Parse("""
        {"screen":{"id":"sample","children":[{"id":"instance/text","kind":"text"}]},
         "readingOrder":[{"node":"instance/text/more","role":"link","name":"Read more","lang":"en",
         "states":["selected","invalid"],"announce":"Check this","hint":"More information",
         "rects":[{"x":80,"y":10,"w":20,"h":12},{"x":10,"y":22,"w":30,"h":12}]}]}
        """)!).Single();
    Check(link.Layer.Id == "instance/text" && link.Bounds() == (10, 10, 90, 24), "wrapped inline link");
    Check(link.Status == "selected, invalid, Check this" && link.Help == "More information" && link.Language == "en", "reading metadata");
    Check(Title(before).Kind == "text", "nested text");
    Check(ScreenRow.States(before).Any(s => s.Id == "empty"), "state");
    Call(new { cmd = "set", screen = "home", node = "title", field = "text", value = "Empty",
               state = "empty", breakpoint = "md", asShown = true, keepStrings = true });
    Check(Title(Screen("empty")).Node["text"]!["content"]!.ToString() == "Empty", "state edit");
    Check(Order(Screen("empty"))[0].Name == "Empty" && Order(Screen())[0].Name == "Welcome back", "state reading order");
    Check(Title(Screen()).Node["text"]!["content"]!.ToString() != "Empty", "base unchanged");
    Call(new { cmd = "undo" });
    Check(Screen("empty")["states"]!["empty"]!.ToString() != "designed", "undo");
    Call(new { cmd = "redo" });
    Check(Screen("empty")["states"]!["empty"]!.ToString() == "designed", "redo");

    byte[] Render(string? state) {
        var pixels = new byte[384 * 512 * 4];
        var view = new ViewTransform { Zoom = 0.5, PixelScale = 1 };
        Check(core.Render("home", "md", state, pixels, 384, 512, view, 0, -1).drew, "render");
        return pixels;
    }
    Check(!Render(null).SequenceEqual(Render("empty")), "state pixels");
    using var outside = Core.Open(folder);
    outside.Call("""{"cmd":"set","screen":"home","node":"title","field":"opacity","value":0.5}""");
    Call(new { cmd = "reload_if_changed", track = true });
    Check(Title(Screen()).Node["opacity"]!.GetValue<double>() == 0.5, "outside edit");
    var agents = Core.RemoteCall(folder, """{"cmd":"agents"}""");
    foreach (var agent in agents["agents"]!.AsArray()) {
        var steps = Core.RemoteCall(folder, JsonSerializer.Serialize(new { cmd = "agent_setup", agent = agent!["id"] }));
        Check(steps["steps"]![0]!["text"] != null, "agent steps");
    }
    setup["name"] = "Blank";
    setup["tokens"] = new JsonObject { ["kind"] = "none" };
    setup["content"] = new JsonObject { ["kind"] = "blank" };
    var place = Remote(new { cmd = "setup_place", name = "Blank", parent = root.FullName });
    setup["folder"] = place["folder"]!.ToString();
    setup["codeRoot"] = place["codeRoot"]?.ToString();
    var blank = Remote(new { cmd = "setup_create", setup })["folder"]!.ToString();
    using var consumer = Core.Open(blank);
    JsonNode Library(string cmd, string? path = null) => consumer.Call(JsonSerializer.Serialize(new { cmd, path }));
    Check(Library("plan_library", folder)["tokens"]!.GetValue<int>() > 0, "library preview");
    Library("attach_library", folder);
    Check(Library("project")["designSystem"]!["library"]!["path"]!.ToString() == "../Sample.screens", "relative library");
    Library("detach_library");
    Check(Library("project")["designSystem"]!["library"] == null, "detach");
    SystemTests.Run(root.FullName);
    PhaseThree.CheckProject(folder, core);
    CanvasTests.Run(core, root.FullName);
    InspectorTests.Run(core);
    Console.WriteLine("Windows shell checks passed.");
} finally {
    // Git writes read-only loose objects even in a disposable repository.
    var objects = new DirectoryInfo(Path.Combine(root.FullName, "Sample.screens", ".git", "objects"));
    if (objects.Exists)
        foreach (var file in objects.EnumerateFiles("*", SearchOption.AllDirectories)) file.IsReadOnly = false;
    root.Delete(recursive: true);
}
