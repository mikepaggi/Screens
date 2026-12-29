using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Screens;

public partial class MainWindow {
    async Task PullRequestsAsync(string root, string branch) {
        var list = await RemoteAsync(root, new { cmd = "pr_list" });
        if (list["unavailable"] != null) {
            await ConfirmAsync("Pull requests unavailable", Note($"{list["unavailable"]}\n{list["web"]}\nCheck the GitHub remote and gh sign-in."));
            return;
        }
        var open = list["open"]!.AsArray();
        var select = Options("Pull request", open.Select(p => $"#{p!["number"]} · {p["title"]}").Append("New pull request").ToArray());
        if (!await ConfirmAsync("Pull requests", select, "Continue")) return;
        var body = new TextBox { AcceptsReturn = true, TextWrapping = TextWrapping.Wrap, Header = "Description" };
        if (select.SelectedIndex == open.Count) {
            var title = new TextBox { Header = "Title" };
            var target = new TextBox { Header = "Base branch", Text = list["defaultBranch"]?.ToString() ?? "" };
            var draft = new CheckBox { Content = "Draft" };
            if (!await ConfirmAsync($"Push {branch} and open a pull request", Panel(target, title, body, draft), "Push and create")) return;
            await CheckBranchAsync(root, branch);
            var created = await RemoteAsync(root, new {
                cmd = "pr_create", title = title.Text, body = body.Text, @base = target.Text, draft = draft.IsChecked == true,
            });
            await ConfirmAsync("Pull request opened", Note(created["url"]!.ToString()));
            return;
        }

        var number = open[select.SelectedIndex]!["number"]!;
        var fetched = await RemoteAsync(root, new { cmd = "pr_fetch", number });
        var pull = fetched["pull"]!;
        var head = pull["head"]!;
        var methods = list["methods"]!.AsArray();
        var actions = new List<string> { "Compare", "Review" };
        if (list["canMerge"]!.GetValue<bool>() && methods.Count > 0 && pull["draft"]!.GetValue<bool>() == false)
            actions.Add("Merge");
        string heading = $"#{number} · {pull["title"]}";
        while (!closed) {
            var action = Options("Action", actions.ToArray());
            var checks = pull["checks"]!;
            var panel = Panel(Note($"{pull["author"]} · {pull["branch"]} → {pull["base"]}\n{pull["body"]}\n{pull["url"]}"),
                Note($"{checks["passing"]} passing · {checks["pending"]} pending · {checks["failing"]} failing\n{pull["decision"]} · Conflicts {pull["conflicts"]}\n{head}"), action);
            if (!await ConfirmAsync(heading, panel, "Continue")) return;
            if (action.SelectedIndex == 0) {
                await CompareAsync(fetched);
                continue;
            }
            if (action.SelectedIndex == 1) {
                var verdict = Options("Review", pull["mine"]!.GetValue<bool>() ? ["Comment"] : ["Comment", "Approve", "Request changes"]);
                body.Header = "Review text";
                if (!await ConfirmAsync(heading, Panel(verdict, body), "Submit review")) return;
                var choice = new[] { "comment", "approve", "requestChanges" }[verdict.SelectedIndex];
                await RemoteAsync(root, new { cmd = "pr_review", number, head, verdict = choice, body = body.Text });
                await ConfirmAsync("Review submitted", Note(heading));
            } else {
                var method = Options("Merge method", methods.Select(m => m!.ToString()).ToArray());
                if (!await ConfirmAsync(heading, Panel(Note($"Merge into {pull["base"]} on GitHub?"), method), "Merge")) return;
                var result = await RemoteAsync(root, new { cmd = "pr_merge", number, head, method = method.SelectedItem });
                await ConfirmAsync(heading, Note(result["result"]!.ToString()));
            }
            return;
        }
    }
}
