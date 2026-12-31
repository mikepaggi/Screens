using System.Text.Json.Nodes;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Screens.Models;

namespace Screens;

public partial class MainWindow {
    static async Task CheckBranchAsync(string root, string branch) {
        var latest = await RemoteAsync(root, new { cmd = "git_status" });
        if (latest["branch"]?.ToString() != branch)
            throw new CoreException("Review the current branch in Changes before continuing.");
    }

    static ComboBox Options(string header, params string[] labels) => new() {
        Header = header, ItemsSource = labels, SelectedIndex = labels.Length > 0 ? 0 : -1,
        HorizontalAlignment = HorizontalAlignment.Stretch,
    };

    static string FileLabel(JsonNode? file) =>
        $"{file!["state"]} · {file["path"]}  +{file["added"]} −{file["removed"]}";

    void Changes(object sender, RoutedEventArgs e) => RunAction(async () => {
        var root = core!.Root;
        var status = await RemoteAsync(root, new { cmd = "git_status" });
        if (status["repo"]?.GetValue<bool>() != true) {
            if (status["error"] != null) throw new CoreException(status["error"]!.ToString());
            if (!await ConfirmAsync("Changes", Note($"Start local Git history in {root}?"), "Start history")) return;
            await RemoteAsync(root, new { cmd = "git_prepare" });
            status = await RemoteAsync(root, new { cmd = "git_status" });
            if (status["repo"]?.GetValue<bool>() != true) throw new CoreException("No Git repository found.");
        }
        var files = status["changes"]!.AsArray();
        string branch = status["branch"]?.ToString() ?? "Detached HEAD";
        var panel = Panel(Note($"{branch} · {status["upstream"] ?? status["remote"]}\n{status["ahead"]} ahead · {status["behind"]} behind"));
        if (status["history"]?["synced"] is JsonNode synced)
            panel.Children.Add(Note($"A synced folder ({synced["service"]}) can damage local Git history."));
        var actions = new List<string> { "Compare screens", "Branches", "Fetch", "Pull", "Push", "Pull requests" };
        var history = status["history"];
        if (history?["surrounding"] != null || history?["backup"] != null) {
            panel.Children.Add(Note($"Current repository · {history["root"]}"));
            actions.Add("Choose repository");
        }
        var file = Options("Changed file", files.Select(FileLabel).ToArray());
        if (files.Count > 0) {
            panel.Children.Add(file);
            actions.InsertRange(0, ["Show file diff", "Commit project", "Discard selected file"]);
        } else panel.Children.Add(Note("No uncommitted changes."));
        var action = Options("Action", actions.ToArray());
        panel.Children.Add(action);
        if (!await ConfirmAsync("Changes", panel, "Continue")) return;
        string? path = file.SelectedIndex < 0 ? null : files[file.SelectedIndex]!["path"]!.ToString();
        switch (action.SelectedItem) {
            case "Choose repository":
                await ChooseHistory(history!);
                break;
            case "Show file diff":
                await FileDiffAsync(path!, null);
                break;
            case "Compare screens":
                await CompareAsync(null);
                break;
            case "Commit project":
                var message = new TextBox { Header = "Commit message", AcceptsReturn = true, TextWrapping = TextWrapping.Wrap };
                if (await ConfirmAsync($"Commit to {branch}", Panel(message, Note(string.Join("\n", files.Select(FileLabel)))), "Commit all project changes")) {
                    await CheckBranchAsync(root, branch);
                    await WriteAsync(new { cmd = "git_commit", message = message.Text.Trim() });
                }
                break;
            case "Discard selected file":
                if (await ConfirmAsync("Discard changes", Note($"Restore {path} to the last commit? New files will be deleted."), "Discard")) {
                    await CheckBranchAsync(root, branch);
                    await WriteAsync(new { cmd = "git_discard", paths = new[] { path } });
                }
                break;
            case "Branches":
                var branches = (await RemoteAsync(root, new { cmd = "git_branches" }))["branches"]!.AsArray();
                var list = Options("Switch to", branches.Select(b => b!["name"]!.ToString()).ToArray());
                var create = new TextBox { Header = "Or create and switch to a new branch" };
                if (await ConfirmAsync("Branches", Panel(Note($"Current branch · {branch}"), list, create), "Switch")) {
                    string name = create.Text.Trim();
                    if (name.Length > 0) await WriteAsync(new { cmd = "git_create_branch", branch = name });
                    else if (list.SelectedItem is string selected) await WriteAsync(new { cmd = "git_switch", branch = selected });
                }
                break;
            case "Fetch":
                await RemoteAsync(root, new { cmd = "git_fetch" });
                await ConfirmAsync("Fetched", Note(branch));
                break;
            case "Pull":
                if (!await ConfirmAsync("Pull changes", Note($"Fetch and integrate upstream changes into {branch}? This can change files across the repository."), "Pull")) return;
                await RemoteAsync(root, new { cmd = "git_fetch" });
                await CheckBranchAsync(root, branch);
                var pull = await WriteAsync(new { cmd = "git_pull" });
                if (pull?["conflicts"] is JsonNode conflicts) await ResolveAsync(conflicts);
                else if (pull != null) await ConfirmAsync("Pull complete", Note($"{pull["commits"]} incoming commits"));
                break;
            case "Push":
                if (await ConfirmAsync("Push commits", Note($"Send committed changes on {branch} to {status["upstream"] ?? status["remote"]}?"), "Push")) {
                    await CheckBranchAsync(root, branch);
                    await RemoteAsync(root, new { cmd = "git_push" });
                    await ConfirmAsync("Push complete", Note(branch));
                }
                break;
            case "Pull requests":
                await PullRequestsAsync(root, branch);
                break;
        }
    });

    async Task ChooseHistory(JsonNode history) {
        string choice;
        if (history["surrounding"] is JsonNode outer) {
            var options = Options("Repository", "Keep local history", "Use surrounding repository", "Decide later");
            var summary = Note($"Local · {history["root"]}\nSurrounding · {outer["root"]}\n" +
                $"Local only · {outer["commits"]} commits, {outer["branches"]} branches, {outer["stashes"]} stashes. " +
                "Switching backs up local history. It does not transfer commits.");
            if (!await ConfirmAsync("Choose repository", Panel(summary, options), "Continue")) return;
            choice = new[] { "keep", "switch", "later" }[options.SelectedIndex];
            if (choice == "switch" && !await ConfirmAsync("Back up and switch", Note($"Use {outer["root"]} for this project?"), "Switch")) return;
        } else {
            if (!await ConfirmAsync("Restore local history", Note($"Restore {history["backup"]!["folder"]} and stop using {history["root"]} for this project?"), "Restore")) return;
            choice = "restore";
        }
        var current = (await RemoteAsync(core!.Root, new { cmd = "git_status" }))["history"];
        if (!JsonNode.DeepEquals(history, current)) throw new CoreException("Repository changed. Reopen Changes.");
        var result = await WriteAsync(new { cmd = "git_choose", choice });
        if (result?["backup"] is JsonNode backup)
            await ConfirmAsync("History backed up", Note($"{backup["folder"]}\nRestore from Changes → Choose repository."));
    }

    async Task ResolveAsync(JsonNode conflicts) {
        using var review = await Task.Run(() => Core.Open(core!.Root));
        var commits = new JsonObject { ["before"] = conflicts["mine"]!.ToString(), ["after"] = conflicts["theirs"]!.ToString() };
        var panel = Panel(Note($"Choose a side for each conflict with {conflicts["upstream"]}. Other changes merge automatically."));
        var picks = new List<(string Path, string Key, ComboBox Side)>();
        foreach (var file in conflicts["files"]!.AsArray()) {
            string path = file!["path"]!.ToString();
            panel.Children.Add(Note(path));
            if (file["kind"]?.ToString() == "screen") {
                try {
                    var field = file["clashes"]!.AsArray().SelectMany(c => c!["fields"]!.AsArray()).FirstOrDefault();
                    var layout = new JsonObject { ["breakpoint"] = field?["breakpoint"]?.ToString(), ["screenState"] = field?["state"]?.ToString() };
                    var comparison = await CallAsync(review, GitReview.Comparison("git_compare", commits, path, layout));
                    panel.Children.Add(Note($"{layout["breakpoint"] ?? "Base"} · {layout["screenState"] ?? "Default"}"));
                    await AddComparison(panel, review, comparison, commits, path, layout, path, true);
                } catch (CoreException error) { panel.Children.Add(Note($"Preview unavailable · {error.Message}")); }
            }
            foreach (var clash in file["clashes"]!.AsArray()) {
                var side = Options($"{clash!["title"]} · {clash["kind"]}", $"Mine · {clash["mine"]}", $"Theirs · {clash["theirs"]}");
                side.SelectedIndex = -1;
                panel.Children.Add(side);
                foreach (var field in clash["fields"]!.AsArray())
                    panel.Children.Add(Note($"{field!["breakpoint"]} {field["state"]} {field["field"]}\nMine · {field["mine"]}\nTheirs · {field["theirs"]}"));
                picks.Add((path, clash["key"]!.ToString(), side));
            }
        }
        if (!await ConfirmAsync("Resolve conflicts", panel, "Merge choices")) return;
        var request = GitReview.Resolution(conflicts, picks.Select(p => (p.Path, p.Key, p.Side.SelectedIndex)));
        var result = await WriteAsync(request);
        if (result?["conflicts"] != null) throw new CoreException("Conflicts remain. Pull again to review.");
    }
}
