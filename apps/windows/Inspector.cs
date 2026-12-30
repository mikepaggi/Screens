using System.Text.Json;
using System.Text.Json.Nodes;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Screens.Models;

namespace Screens;

public partial class MainWindow {
    void Inspect(LayerRow? layer) {
        PathButton.Visibility = EditTextButton.Visibility = OpacityButton.Visibility = Visibility.Collapsed;
        Details.Text = "";
        if (layer is null) return;
        var node = layer.Node;
        var lines = new List<string> { layer.Name, $"{layer.Kind} · {layer.Id}", "" };
        if (node["rect"] is JsonNode rect) {
            lines.Add($"X  {rect["x"]}    Y  {rect["y"]}");
            lines.Add($"W  {rect["w"]}    H  {rect["h"]}");
        } else {
            lines.Add($"{node["width"]} × {node["height"]}");
        }
        foreach (string key in new[] { "background", "fill", "stroke", "radius", "opacity", "component", "src" }) {
            if (node[key] is JsonNode value) lines.Add($"{char.ToUpper(key[0])}{key[1..]}  {value}");
        }
        if (node["text"] is JsonNode text) {
            lines.Add($"\n{text["content"]}\n{text["fontFamily"]} · {text["fontSize"]} · {text["fontWeight"]}\n{text["color"]}");
        }
        if (node["a11y"] is JsonObject access && access.Count > 0) {
            lines.Add("\nAccessibility");
            foreach (var (key, value) in access) lines.Add($"{key}  {value}");
        }
        Details.Text = string.Join("\n", lines);
        // Resolved descendants inside an instance aren't standalone document nodes.
        if (layer.Kind == "screen" || layer.Id.Contains('/')) return;
        OpacityButton.Visibility = Visibility.Visible;
        if (layer.Kind == "text") EditTextButton.Visibility = Visibility.Visible;
        if (layer.Kind is "path" or "rect" or "ellipse") {
            PathButton.Content = layer.Kind == "path" ? "Edit path…" : "Convert to path…";
            PathButton.Visibility = Visibility.Visible;
        }
    }

    void EditText(object sender, RoutedEventArgs e) => RunAction(() => EditAsync("text"));
    void EditOpacity(object sender, RoutedEventArgs e) => RunAction(() => EditAsync("opacity"));
    void Undo(object sender, RoutedEventArgs e) => RunAction(() => WriteAsync(new { cmd = "undo" }));
    void Redo(object sender, RoutedEventArgs e) => RunAction(() => WriteAsync(new { cmd = "redo" }));

    async Task EditAsync(string field) {
        if (Layers.SelectedItem is not LayerRow layer || design is null) return;
        int pending = revision;
        var input = new TextBox { Header = "Text", Text = layer.Node["text"]?["content"]?.ToString() ?? "",
                                  AcceptsReturn = true, TextWrapping = TextWrapping.Wrap };
        var opacity = new NumberBox { Header = "Opacity (0 to 1)", Minimum = 0, Maximum = 1, SmallChange = 0.05,
                                      Value = layer.Node["opacity"]!.GetValue<double>() };
        var scope = state != null ? $"{state} at all widths" : breakpoint != null ? $"{breakpoint} and wider" : "Base design";
        if (!await ConfirmAsync(layer.Name, Panel(Note(scope), field == "text" ? input : opacity), "Apply")) return;
        if (pending != revision) throw new InvalidOperationException("The design changed. Select the layer again.");
        if (field == "opacity" && !double.IsFinite(opacity.Value)) throw new ArgumentException("Enter an opacity from 0 to 1.");
        await WriteAsync(new {
            cmd = "set", screen = design["id"]!.ToString(), node = layer.Id, field,
            value = field == "text" ? (object)input.Text : opacity.Value,
            breakpoint, state, asShown = true, keepStrings = true,
        });
    }

    async Task<JsonNode?> WriteAsync(object command, string? select = null, bool selectAdded = false) {
        int pending = revision;
        var current = core!;
        var request = JsonSerializer.Serialize(command);
        // A picker or edit dialog can stay open through an outside change.
        // Refresh first so an old preview never silently replaces the new work.
        var changes = await Task.Run(() => current.Call("""{"cmd":"reload_if_changed","track":true}"""));
        if (current != core) return null;
        if (changes["changed"]?.GetValue<bool>() == true) {
            await ShowProjectAsync();
            await ConfirmAsync("Project changed", Note("Review the latest design and try again. Your action wasn’t applied."));
            return null;
        }
        if (pending != revision) return null;
        var reply = await Task.Run(() => current.Call(request));
        if (current == core) {
            if (pending == revision)
                layerId = selectAdded ? reply["node"]?.ToString() : select ?? layerId;
            await ShowProjectAsync();
        }
        return reply;
    }
}
