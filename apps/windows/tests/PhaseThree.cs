using System.Diagnostics;
using System.Text.Json;
using System.Text.Json.Nodes;
using Screens.Models;

namespace Screens;

static class PhaseThree {
    static void Check(bool ok, string message) {
        if (!ok) throw new Exception(message);
    }

    public static void CheckProject(string folder, Core core) {
        JsonNode Call(object command) => core.Call(JsonSerializer.Serialize(command));
        JsonNode Remote(object command) => Core.RemoteCall(folder, JsonSerializer.Serialize(command));
        var plan = Call(new { cmd = "capture_script" });
        Check(plan["sizes"]!.AsArray().Count > 0 && plan["script"]!.ToString().Contains("return"), "capture plan");
        var capture = JsonNode.Parse("""
            {"version":1,"url":"http://localhost/cart","width":390,"height":844,"viewHeight":844,
             "fill":"rgb(255,255,255)","layers":[{"kind":"text","parent":-1,"at":[16,16,100,20],
             "ink":100,"lines":1,"lineHeight":20,"align":"start","runs":[{"text":"Your cart",
             "color":"rgb(0,0,0)","family":"system-ui","size":16,"weight":400}]}]}
            """)!;
        var page = Remote(new { cmd = "captured_page", url = "http://localhost/cart" })["page"];
        var added = Call(new { cmd = "import_capture", captures = new[] { capture }, page });
        Check(added["screen"]!.ToString() == "cart" && added["report"]!["lost"] is JsonArray, "import");
        Call(new { cmd = "undo" });
        Check(!Call(new { cmd = "project" })["screens"]!.AsArray().Any(s => s!["id"]!.ToString() == "cart"), "undo capture");

        Call(new { cmd = "add_path", screen = "home", node = new { id = "mark", fill = "{color.accent.default}" },
                   d = "M300 40 L340 40 L340 80 Z" });
        PathPoint First() => PathPoint.Read(Call(new { cmd = "path", screen = "home", node = "mark" })).First();
        void Edit(string op) => Call(new { cmd = "edit_path", screen = "home", node = "mark",
            edits = new[] { First().Edit(op, "out", 290, 35, false) } });
        Edit("move");
        Check(First().Anchor["x"]!.GetValue<double>() == 290, "move point");
        Call(new { cmd = "undo" });
        Check(First().Anchor["x"]!.GetValue<double>() == 300, "undo point");
        Edit("handle");
        Check(Math.Abs(First().Anchor["out"]!["x"]!.GetValue<double>() - 290) < 0.01, "handle");
        Edit("removeHandle");
        // SVG cubics can round-trip a missing handle as the anchor itself.
        var anchor = First().Anchor;
        Check(anchor["out"] == null || (JsonNode.DeepEquals(anchor["out"]!["x"], anchor["x"]) &&
              JsonNode.DeepEquals(anchor["out"]!["y"], anchor["y"])), $"remove handle {anchor}");

        // Only the temporary project has a Git identity. Its upstream is another local branch.
        string Git(params string[] args) {
            var start = new ProcessStartInfo("git") { WorkingDirectory = folder, RedirectStandardOutput = true, UseShellExecute = false };
            foreach (string arg in args) start.ArgumentList.Add(arg);
            using var git = Process.Start(start)!;
            string output = git.StandardOutput.ReadToEnd();
            git.WaitForExit();
            Check(git.ExitCode == 0, string.Join(" ", args));
            return output.Trim();
        }
        Git("init", "-q", "-b", "fixture");
        Git("config", "--local", "user.name", "Shell tests");
        Git("config", "--local", "user.email", "shell@example.invalid");
        Git("config", "--local", "commit.gpgsign", "false");
        Git("config", "--local", "core.autocrlf", "false");
        Git("config", "--local", "core.hooksPath", ".no-hooks");
        void Commit(string message) => Call(new { cmd = "git_commit", message });
        Commit("Initial");
        Check(Remote(new { cmd = "pr_list" })["unavailable"]?.ToString() == "noRemote", "offline PR list");
        string before = Git("rev-parse", "HEAD");
        string original = Git("branch", "--show-current");
        Call(new { cmd = "git_create_branch", branch = "peer" });
        void Change(string value) => Call(new { cmd = "set", screen = "home", node = "title", field = "text", value });
        Change("Peer");
        var status = Remote(new { cmd = "git_status" });
        Check(status["changes"]!.AsArray().Count == 1, "one changed file");
        string path = status["changes"]![0]!["path"]!.ToString();
        Check(Call(GitReview.Comparison("git_diff", null, path))["diff"]!.ToString().Contains("Peer"), "diff");
        var comparison = Call(GitReview.Comparison("git_compare", null, path));
        var title = comparison["layers"]!.AsArray().Single(l => l!["id"]!.ToString() == "title")!;
        Check(title["before"]!["w"] != null && title["after"]!["w"] != null, "both outline bounds");
        foreach (var side in new[] { "before", "after" }) {
            var render = GitReview.Comparison("git_render", null, path, comparison["layouts"]![0]);
            render["version"] = side;
            Check(Call(render)["png"]!.ToString().StartsWith("iVBOR"), "comparison PNG");
        }
        Commit("Peer");
        var pair = new JsonObject { ["before"] = before, ["after"] = Git("rev-parse", "HEAD") };
        Check(Call(GitReview.Comparison("git_screens", pair))["screens"]!.AsArray().Count > 0, "review commits");
        Call(new { cmd = "git_switch", branch = original });
        Change("Mine");
        Commit("Mine");
        Git("branch", "--set-upstream-to=peer");
        var conflicts = Call(new { cmd = "git_pull" })["conflicts"]!;
        Check(conflicts["files"]![0]!["kind"]!.ToString() == "screen", "screen conflict");
        var versions = new JsonObject { ["before"] = conflicts["mine"]!.ToString(), ["after"] = conflicts["theirs"]!.ToString() };
        foreach (string side in new[] { "before", "after" }) {
            var render = GitReview.Comparison("git_render", versions, path);
            render["version"] = side;
            Check(Call(render)["png"]!.ToString().StartsWith("iVBOR"), "conflict preview " + side);
        }
        var picks = conflicts["files"]!.AsArray().SelectMany(f => f!["clashes"]!.AsArray()
            .Select(c => (f["path"]!.ToString(), c!["key"]!.ToString(), 1)));
        var merged = Call(GitReview.Resolution(conflicts, picks));
        Check(merged["conflicts"] == null && Git("show", $"HEAD:{path}").Contains("Peer"), "resolve with theirs");
    }
}
