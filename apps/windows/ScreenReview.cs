using System.Text.Json.Nodes;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Screens.Models;
using Windows.ApplicationModel.DataTransfer;

namespace Screens;

public partial class MainWindow {
    void ManageStates(object sender, RoutedEventArgs e) => RunAction(async () => {
        if (inspection == null || document == null) return;
        var scope = Scope;
        string screen = scope.Screen;
        var source = inspection["document"]!;
        var panel = Panel(Note($"{screen} · {scope.Label}"));
        await Browse("States and behavior", panel, add => {
            add("NewState", "Create state…", async () => {
                var title = Entry("StateName", "State name");
                var trigger = Entry("Trigger", "When does it appear?");
                if (!await ConfirmAsync("Create state", Panel(title, trigger), "Create")) return;
                var name = title.Text.Trim();
                if (source["states"]?[name] != null) throw new ArgumentException("That state already exists.");
                if (await WriteAsync(new { cmd = "set_state", screen, name, when = trigger.Text.Trim() }) != null)
                    await Jump(screen, name, scope.Breakpoint);
            });
            var names = ScreenRow.States(inspection).Skip(1).ToList();
            if (names.Count > 0) {
                var picker = Picker("StateChoice", "State", names, scope.State);
                panel.Children.Add(picker);
                add("ShowState", "Show selected state", () => Jump(screen, Selected(picker), scope.Breakpoint));
                add("RenameState", "Rename…", async () => {
                    var name = Selected(picker)!;
                    var title = Entry("StateName", "New name", name);
                    if (!await ConfirmAsync("Rename state", title, "Rename")) return;
                    var to = title.Text.Trim();
                    if (await WriteAsync(new { cmd = "rename_state", screen, name, to }) != null)
                        await Jump(screen, to, scope.Breakpoint);
                });
                add("NotNeeded", "Mark not needed…", async () => {
                    var name = Selected(picker)!;
                    var reason = Entry("Reason", "Why is this state unnecessary?", source["states"]?[name]?["notNeeded"]?.ToString());
                    if (await ConfirmAsync($"Mark {name} not needed", reason, "Save"))
                        await WriteAsync(new { cmd = "set_state", screen, name, notNeeded = reason.Text.Trim(),
                            when = (string?)null, announce = (string?)null, focus = (string?)null });
                });
                add("RemoveState", "Remove state…", async () => {
                    var name = Selected(picker)!;
                    if (await ConfirmAsync("Remove state", Note($"Remove {name} and its overrides?"), "Remove") &&
                        await WriteAsync(new { cmd = "remove_state", screen, name }) != null)
                        await Jump(screen, null, scope.Breakpoint);
                });
            }
            if (scope.State == null || inspection["state"] != null) {
                foreach (var (node, fields) in inspection["overrides"]?.AsObject() ?? new JsonObject()) {
                    var kind = fields?["visible"]?.GetValue<bool>() == false ? "Hidden" : "Changed";
                    add($"Override.{node}", $"{kind} · {node} · review and reset…", async () => {
                        if (await ConfirmAsync($"Reset {node}", Note($"{scope.Label}\n{fields}"), "Reset layer"))
                            await WriteAsync(scope.Layout(node, "reset_layer"), node);
                    });
                }
            }
            foreach (var (node, behavior) in source["behavior"]?["layers"]?.AsObject() ?? new JsonObject()) {
                if (behavior?["goesTo"]?.ToString() is string target)
                    add($"Go.{node}", $"{node} → screen {target}", () => Jump(target));
                if (behavior?["shows"]?.ToString() is string look)
                    add($"Show.{node}", $"{node} → state {look}", () => Jump(screen, look, scope.Breakpoint));
            }
        });
    });

    JsonArray Threads => inspection?["document"]?["comments"]?.AsArray() ?? [];

    void Comments(object sender, RoutedEventArgs e) => RunAction(async () => {
        if (document == null) return;
        var screen = document.Screen;
        var selected = layerId;
        await Browse($"Comments · {screen}", Panel(), add => {
            if (selected != null)
                add("LayerComment", $"Comment on layer {selected}…", () => AddComment(screen, selected));
            add("PinComment", "Pin a point or area…", () => AddComment(screen, null));
            foreach (var thread in Threads) {
                var status = thread!["resolved"]?.GetValue<bool>() == true ? "Resolved" : "Open";
                add($"Thread.{thread["id"]}", $"{status} · {thread["id"]} · {thread["text"]}", () => ThreadActions(screen, thread));
            }
        });
    });

    async Task AddComment(string screen, string? node) {
        var text = Entry("CommentText", "Comment");
        text.AcceptsReturn = true;
        var panel = Panel(text);
        var x = Entry("PinX", "X", "20");
        var y = Entry("PinY", "Y", "20");
        var w = Entry("PinWidth", "Area width · optional");
        var h = Entry("PinHeight", "Area height · optional");
        if (node == null) panel.Children.Add(Panel(x, y, w, h));
        if (!await ConfirmAsync(node == null ? "Pin comment" : $"Comment on {node}", panel, "Add")) return;
        static double? Number(TextBox field) => string.IsNullOrWhiteSpace(field.Text) ? null : double.Parse(field.Text);
        if (node == null && (Number(x) == null || Number(y) == null || Number(w).HasValue != Number(h).HasValue))
            throw new ArgumentException("Enter X and Y, and both dimensions for an area.");
        await WriteAsync(new { cmd = "add_comment", screen, node, text = text.Text.Trim(),
            x = node == null ? Number(x) : null, y = node == null ? Number(y) : null, w = Number(w), h = Number(h) });
    }

    Task ThreadActions(string screen, JsonNode thread) {
        string comment = thread["id"]!.ToString();
        var resolved = thread["resolved"]?.GetValue<bool>() == true;
        var request = ReviewText.Agent(screen, thread);
        var panel = Panel(Note(request));
        return Browse($"Thread {comment}", panel, add => {
            add("ReplyComment", "Reply…", async () => {
                var text = Entry("ReplyText", "Reply");
                text.AcceptsReturn = true;
                if (await ConfirmAsync("Reply to comment", text, "Reply"))
                    await WriteAsync(new { cmd = "reply_comment", screen, comment, text = text.Text.Trim() });
            });
            add("CopyAgent", "Copy for Agent", () => {
                var data = new DataPackage();
                data.SetText(request);
                Clipboard.SetContent(data);
                Status.Text = "Copied the comment thread for an agent.";
                return Task.CompletedTask;
            });
            add("ResolveComment", resolved ? "Reopen" : "Resolve", () =>
                WriteAsync(new { cmd = "resolve_comment", screen, comment, resolved = !resolved }));
            add("RemoveComment", "Remove thread…", async () => {
                if (await ConfirmAsync("Remove comment and replies?", Note(request), "Remove"))
                    await WriteAsync(new { cmd = "remove_comment", screen, comment });
            });
        });
    }
}
