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
        foreach (string version in new[] { "before", "after" }) {
            var side = comparison[version];
            string label = version == "before" ? "Before" : "After";
            if (side == null || side["error"] != null) {
                panel.Children.Add(Note($"{label} · {side?["error"]?.ToString() ?? "Absent"}"));
                continue;
            }
            panel.Children.Add(Note($"{label} · {side["width"]} × {side["height"]}"));
            var render = GitReview.Comparison("git_render", commits, path, selected);
            render["version"] = version;
            var png = (await CallAsync(review, render))["png"]!.ToString();
            using var stream = new InMemoryRandomAccessStream();
            using var writer = new DataWriter(stream);
            writer.WriteBytes(Convert.FromBase64String(png));
            await writer.StoreAsync();
            stream.Seek(0);
            var bitmap = new BitmapImage();
            await bitmap.SetSourceAsync(stream);
            var image = new Image { Source = bitmap, MaxHeight = 360 };
            AutomationProperties.SetName(image, $"{screen["name"]} {label}");
            panel.Children.Add(image);
        }
        void Fields(JsonNode node) {
            foreach (var field in node["fields"]!.AsArray())
                panel.Children.Add(Note($"{field!["field"]} · {field["before"]} → {field["after"]}"));
        }
        Fields(comparison);
        foreach (var layer in comparison["layers"]!.AsArray()) {
            panel.Children.Add(Note($"{layer!["title"]} · {layer["state"]}"));
            Fields(layer);
        }
        await ConfirmAsync(screen["name"]!.ToString(), panel);
    }
}
