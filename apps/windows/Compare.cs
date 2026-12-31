using System.Text.Json.Nodes;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media.Imaging;
using Screens.Models;
using Windows.Storage.Streams;

namespace Screens;

public partial class MainWindow {
    async Task FileDiffAsync(string path, JsonNode? commits) {
        string root = core!.Root;
        using var review = await Task.Run(() => Core.Open(root));
        var diff = await CallAsync(review, GitReview.Comparison("git_diff", commits, path));
        await ConfirmAsync(path, new TextBox {
            Header = "Unified diff", Text = diff["diff"]!.ToString(), IsReadOnly = true,
            AcceptsReturn = true, TextWrapping = Microsoft.UI.Xaml.TextWrapping.Wrap,
        });
    }

    async Task CompareAsync(JsonNode? commits) {
        // Keep Git and rendering of historical designs off the live canvas handle.
        string root = core!.Root;
        using var review = await Task.Run(() => Core.Open(root));
        var changes = await CallAsync(review, GitReview.Comparison("git_screens", commits));
        var screens = changes["screens"]!.AsArray();
        var files = changes["files"]?.AsArray() ?? [];
        var labels = screens.Select(s => $"{s!["name"]} · {s["state"]} · {s["layers"]} layers")
            .Concat(files.Select(FileLabel)).ToArray();
        var summary = Note(commits == null ? $"Since {changes["commit"]}" : $"{changes["others"]} files outside this project");
        if (labels.Length == 0) {
            await ConfirmAsync("No project differences", summary);
            return;
        }
        var item = Options("Screen or file", labels);
        if (!await ConfirmAsync("Compare", Panel(summary, item), "View")) return;
        if (item.SelectedIndex >= screens.Count) {
            await FileDiffAsync(files[item.SelectedIndex - screens.Count]!["path"]!.ToString(), commits);
            return;
        }
        var screen = screens[item.SelectedIndex]!;
        var path = screen["path"]!.ToString();
        var comparison = await CallAsync(review, GitReview.Comparison("git_compare", commits, path));
        var layouts = comparison["layouts"]!.AsArray();
        var layout = Options("Layout", layouts.Select(l =>
            $"{l!["breakpoint"]?.ToString() ?? "Base"} · {l["screenState"]?.ToString() ?? "Default"} · {l["state"]}").ToArray());
        if (!await ConfirmAsync(screen["name"]!.ToString(), Panel(Note(path), layout), "Compare")) return;
        var selected = layouts[layout.SelectedIndex];
        if (selected?["breakpoint"] != null || selected?["screenState"] != null)
            comparison = await CallAsync(review, GitReview.Comparison("git_compare", commits, path, selected));
        var panel = Panel(Note(layout.SelectedItem.ToString()!));
        await AddComparison(panel, review, comparison, commits, path, selected, screen["name"]!.ToString());
        void Fields(JsonNode node) {
            foreach (var field in node["fields"]!.AsArray())
                panel.Children.Add(Note($"{field!["field"]} · {field["before"]} → {field["after"]}"));
        }
        Fields(comparison);
        foreach (var layer in comparison["layers"]!.AsArray()) {
            panel.Children.Add(Note($"{layer!["title"]} · {layer["state"]}"));
            Fields(layer);
        }
        if (await ConfirmAsync(screen["name"]!.ToString(), panel, "File diff")) await FileDiffAsync(path, commits);
    }

    static async Task<Image> PngImage(string png, string name) {
        using var stream = new InMemoryRandomAccessStream();
        using var writer = new DataWriter(stream);
        writer.WriteBytes(Convert.FromBase64String(png));
        await writer.StoreAsync();
        stream.Seek(0);
        var bitmap = new BitmapImage();
        await bitmap.SetSourceAsync(stream);
        var image = new Image { Source = bitmap, MaxHeight = 360 };
        AutomationProperties.SetName(image, name);
        return image;
    }

    async Task AddComparison(StackPanel panel, Core review, JsonNode comparison, JsonNode? commits,
                             string path, JsonNode? layout, string title, bool conflict = false) {
        var layers = comparison["layers"]!.AsArray();
        var list = Options("Changed layer", layers.Select(l => $"{l!["title"]} · {l["id"]} · {l["state"]}").ToArray());
        if (layers.Count > 0) panel.Children.Add(list);
        var pictures = new Grid { ColumnSpacing = 8 };
        panel.Children.Add(pictures);
        foreach (string version in new[] { "before", "after" }) {
            var side = comparison[version];
            string label = version == "before" ? (conflict ? "Mine" : "Before") : (conflict ? "Theirs" : "After");
            var column = Panel(Note($"{label} · {side?["width"]} × {side?["height"]}"));
            Grid.SetColumn(column, pictures.ColumnDefinitions.Count);
            pictures.ColumnDefinitions.Add(new ColumnDefinition());
            pictures.Children.Add(column);
            if (side == null || side["error"] != null) {
                column.Children.Add(Note(side?["error"]?.ToString() ?? "Absent"));
                continue;
            }
            var render = GitReview.Comparison("git_render", commits, path, layout);
            render["version"] = version;
            var image = await PngImage((await CallAsync(review, render))["png"]!.ToString(), $"{title} {label}");
            var canvas = new Canvas { IsHitTestVisible = false };
            var stack = new Grid();
            stack.Children.Add(image);
            stack.Children.Add(canvas);
            column.Children.Add(stack);
            var location = Note("");
            column.Children.Add(location);
            void OutlineLayer() {
                canvas.Children.Clear();
                if (list.SelectedIndex < 0) return;
                var rect = layers[list.SelectedIndex]![version];
                if (rect == null) { location.Text = "Layer absent"; return; }
                double N(JsonNode n, string key) => n[key]!.GetValue<double>();
                double w = N(side, "width"), h = N(side, "height");
                double scale = Math.Min(image.ActualWidth / w, image.ActualHeight / h);
                location.Text = $"X {rect["x"]} Y {rect["y"]} · {rect["w"]} × {rect["h"]}";
                var outline = new Border { BorderBrush = Handle.BorderBrush, BorderThickness = new(1),
                    Width = Math.Max(6, N(rect, "w") * scale), Height = Math.Max(6, N(rect, "h") * scale),
                    Child = new Border { BorderBrush = Handle.Background, BorderThickness = new(2) } };
                Canvas.SetLeft(outline, (image.ActualWidth - w * scale) / 2 + N(rect, "x") * scale);
                Canvas.SetTop(outline, (image.ActualHeight - h * scale) / 2 + N(rect, "y") * scale);
                canvas.Children.Add(outline);
            }
            image.SizeChanged += (_, _) => OutlineLayer();
            list.SelectionChanged += (_, _) => OutlineLayer();
        }
    }
}
