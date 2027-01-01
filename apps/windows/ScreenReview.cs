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
            var open = Threads.OfType<JsonObject>().Count(ReviewText.IsOpen);
            if (open > 0) add("CopyOpen", $"Copy all open threads for Agent ({open})", () => {
                CopyRequest(ReviewText.OpenThreads(screen, Threads));
                return Task.CompletedTask;
            });
            foreach (var thread in Threads.OfType<JsonObject>().OrderByDescending(ReviewText.IsOpen)) {
                var status = ReviewText.IsOpen(thread) ? "Open" : "Resolved";
                add($"Thread.{thread["id"]}", $"{status} · {thread["id"]} · {thread["text"]}", () => ThreadActions(screen, thread));
            }
        });
    });

    async Task AddComment(string screen, string? node, CanvasBox? pin = null) {
        var text = Entry("CommentText", "Comment");
        text.AcceptsReturn = true;
        var panel = Panel(text);
        var x = Entry("PinX", "X", pin?.X.ToString() ?? "20");
        var y = Entry("PinY", "Y", pin?.Y.ToString() ?? "20");
        var w = Entry("PinWidth", "Area width · optional", pin is { Width: > 0 } area ? area.Width.ToString() : null);
        var h = Entry("PinHeight", "Area height · optional", pin is { Height: > 0 } box ? box.Height.ToString() : null);
        if (node == null) panel.Children.Add(Panel(x, y, w, h));
        if (!await ConfirmAsync(node == null ? "Pin comment" : $"Comment on {node}", panel, "Add")) return;
        static double? Number(TextBox field) => string.IsNullOrWhiteSpace(field.Text) ? null : double.Parse(field.Text);
        if (node == null && (Number(x) == null || Number(y) == null || Number(w).HasValue != Number(h).HasValue))
            throw new ArgumentException("Enter X and Y, and both dimensions for an area.");
        await WriteAsync(new { cmd = "add_comment", screen, node, text = text.Text.Trim(),
            x = node == null ? Number(x) : null, y = node == null ? Number(y) : null, w = Number(w), h = Number(h) });
    }

    void CopyRequest(string request) {
        var data = new DataPackage();
        data.SetText(request);
        Clipboard.SetContent(data);
        Status.Text = "Copied comments for an agent.";
    }

    void RevealThread(JsonNode thread) {
        if (!HasCanvas || ThreadRect(thread) is not { } rect) return;
        var pin = PinPosition(rect);
        var dx = ViewTransform.Reveal(pin.X - 16, 32, CanvasArea.ActualWidth);
        var dy = ViewTransform.Reveal(pin.Y - 16, 32, CanvasArea.ActualHeight);
        if (dx == 0 && dy == 0) return;
        panX += dx;
        panY += dy;
        DrawCanvas(true);
    }

    Task ThreadActions(string screen, JsonNode thread) {
        RevealThread(thread);
        string comment = thread["id"]!.ToString();
        var resolved = !ReviewText.IsOpen(thread);
        var request = ReviewText.Agent(screen, thread);
        var panel = Panel(Note(request));
        return Browse($"Thread {comment}", panel, add => {
            var rows = Threads.OfType<JsonObject>().OrderByDescending(ReviewText.IsOpen).ToList();
            var index = rows.FindIndex(t => t == thread);
            if (index > 0) add("PreviousThread", "Previous thread", () => ThreadActions(screen, rows[index - 1]));
            if (index + 1 < rows.Count) add("NextThread", "Next thread", () => ThreadActions(screen, rows[index + 1]));
            add("ReplyComment", "Reply…", async () => {
                var text = Entry("ReplyText", "Reply");
                text.AcceptsReturn = true;
                if (await ConfirmAsync("Reply to comment", text, "Reply"))
                    await WriteAsync(new { cmd = "reply_comment", screen, comment, text = text.Text.Trim() });
            });
            add("CopyAgent", "Copy for Agent", () => {
                CopyRequest(request);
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
