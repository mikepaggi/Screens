using System.Text.Json.Nodes;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Media;
using Screens.Models;

namespace Screens;

public partial class MainWindow {
    JsonNode? outside;
    string outsideSummary = "";
    ulong? dismissed;
    JsonArray marks = [];
    int outsideVersion;

    async Task RefreshOutside(Core current) {
        var summary = await CallAsync(current, new { cmd = "outside_changes" });
        if (current != core) return;
        var group = summary["group"];
        outside = group != null && group["id"]!.GetValue<ulong>() != dismissed ? summary : null;
        OutsideButton.Visibility = outside == null ? Visibility.Collapsed : Visibility.Visible;
        if (outside != null) {
            outsideSummary = $"Outside changes · {group!["files"]!.AsArray().Count} files · {summary["screens"]!.AsArray().Count} screens";
            Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(OutsideButton, outsideSummary);
            ToolTipService.SetToolTip(OutsideButton, outsideSummary);
        }
    }

    ScreenRow SidebarRow(JsonNode row) => new(row) {
        Outside = outside?["screens"]?.AsArray().Any(s => s!["id"]?.ToString() == row["id"]!.ToString()) == true,
    };

    void ReviewOutside(object sender, RoutedEventArgs e) => RunAction(async () => {
        if (outside?["group"] is not JsonNode info) return;
        var group = info["id"]!.GetValue<ulong>();
        var steps = info["steps"]!.GetValue<int>();
        var panel = Panel(Note(DesignSystem.List(info["files"])));
        var summary = outside;
        await Browse("Changed outside the app", panel, add => {
            foreach (var row in summary["screens"]!.AsArray()) {
                var count = row!["layers"]!;
                var label = $"{row["name"]} · {row["state"]} · {count["changed"]} changed, {count["added"]} added, " +
                    $"{count["removed"]} removed, {count["moved"]} moved";
                if (row["id"]?.ToString() is string screen) {
                    var layout = row["layouts"]?.AsArray().FirstOrDefault();
                    add($"Outside.{screen}", label, () => Jump(screen, layout?["screenState"]?.ToString(),
                        layout?["breakpoint"]?.ToString()));
                } else panel.Children.Add(Note(label));
            }
            if (info["undoable"]!.GetValue<bool>()) {
                var count = steps == 1 ? "1 step" : $"{steps} steps";
                add("UndoOutside", $"Undo outside changes · {count}", () => WriteAsync(new { cmd = "undo_outside", group, steps }));
            }
            add("DismissOutside", "Dismiss and keep edits", async () => {
                await SessionAsync(new { cmd = "close_outside", group });
                dismissed = group;
                await ShowProjectAsync();
            });
        });
    });

    JsonNode? ThreadRect(JsonNode thread) => thread["node"] is JsonNode node
        ? Layers.Items.Cast<LayerRow>().FirstOrDefault(r => r.Id == node.ToString())?.Node["rect"] : thread;

    (double X, double Y) PinPosition(JsonNode rect) => view.CanvasPoint(
        CanvasDocument.Number(rect, "x") + (rect["w"]?.GetValue<double>() ?? 0), CanvasDocument.Number(rect, "y"));

    void DrawReviewMarks() {
        ReviewMarks.Children.Clear();
        if (!HasCanvas || inspection == null) return;
        var edge = (Brush)ReviewMarks.Resources["MarkEdge"];
        var fill = (Brush)ReviewMarks.Resources["MarkFill"];
        void Mark(JsonNode rect, string? pin = null) {
            double N(string key) => rect[key]?.GetValue<double>() ?? 0;
            var point = view.CanvasPoint(N("x"), N("y"));
            var border = new Border { Width = Math.Max(4, N("w") * view.Zoom), Height = Math.Max(4, N("h") * view.Zoom),
                BorderBrush = edge, BorderThickness = new Thickness(1), Child = new Border {
                    BorderBrush = fill, BorderThickness = new Thickness(2) } };
            Canvas.SetLeft(border, point.X);
            Canvas.SetTop(border, point.Y);
            ReviewMarks.Children.Add(border);
            if (pin == null) return;
            var badge = new Border { Background = fill, Padding = new Thickness(4, 1, 4, 1), CornerRadius = new CornerRadius(8),
                Child = new TextBlock { Text = pin, Foreground = edge } };
            Canvas.SetLeft(badge, point.X);
            Canvas.SetTop(badge, point.Y);
            ReviewMarks.Children.Add(badge);
        }
        foreach (var issue in inspection["textProblems"]!.AsArray()) {
            var id = issue!["node"]?.ToString();
            if (Layers.Items.Cast<LayerRow>().FirstOrDefault(r => r.Id == id)?.Node["rect"] is JsonNode box)
                Mark(box, "!");
        }
        foreach (var changed in marks) Mark(changed!["rect"]!);
        // Keep the same controls through zoom, playback and focus changes.
        int index = 0;
        foreach (var thread in Threads.OfType<JsonObject>().Where(ReviewText.IsOpen)) {
            if (ThreadRect(thread) is not { } rect) continue;
            if (thread["w"] != null) Mark(rect);
            var position = PinPosition(rect);
            if (index == CommentPins.Children.Count) {
                var button = new Button { Content = thread["id"]!.ToString(), Padding = new Thickness(4, 0, 4, 0),
                    Height = 32, MinWidth = 32, CornerRadius = new CornerRadius(16),
                    Style = (Style)Application.Current.Resources["AccentButtonStyle"] };
                string label = $"Open comment {thread["id"]} · {thread["text"]}";
                AutomationProperties.SetName(button, label);
                AutomationProperties.SetAutomationId(button, $"Pin.{thread["id"]}");
                ToolTipService.SetToolTip(button, label);
                button.GotFocus += (_, _) => {
                    if (button.FocusState == FocusState.Keyboard) RevealThread(thread);
                };
                button.Click += (_, _) => RunAction(() => ThreadActions(document!.Screen, thread));
                CommentPins.Children.Add(button);
            }
            var pin = CommentPins.Children[index++];
            Canvas.SetLeft(pin, position.X - 16);
            Canvas.SetTop(pin, position.Y - 16);
        }
    }
}
