using System.Text.Json.Nodes;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Screens.Models;

namespace Screens;

public partial class MainWindow {
    static string SlotLimits(JsonNode spec) {
        string allowed = DesignSystem.List(spec["allow"]);
        return (allowed == "" ? "Any layer" : allowed) + (spec["max"] is JsonNode max ? $" · Up to {max}" : "");
    }

    void SlotRows(string parent, string slot) {
        var doc = document!;
        var instance = doc.Source(parent);
        var spec = Contract(instance?["component"]?.ToString())?["slots"]?[slot];
        if (spec == null) return;
        Fields.Children.Add(Note($"{slot} slot · {SlotLimits(spec)}\n{spec["description"]}"));
        if (state != null) {
            Fields.Children.Add(Note("Choose Default to change slot content."));
            return;
        }
        ActionRow(Fields, "PlaceSlot." + slot, $"Place component in {slot}…", () => RunAction(async () => {
            var options = components.OfType<JsonObject>().Where(c => spec["allow"] is not JsonArray { Count: > 0 } allowed
                || allowed.Any(a => a!.ToString() == c["id"]!.ToString()));
            var pick = Picker("SlotComponent", "Component", options.Select(c => new Choice(c["id"]!.ToString(), c["name"]!.ToString())));
            if (await ConfirmAsync("Place in " + slot, pick, "Place") && Selected(pick) is string component)
                await PlaceInstance(component, parent, slot);
        }));
        ActionRow(Fields, "MoveSlot." + slot, $"Move layer into {slot}…", () => RunAction(async () => {
            var candidates = doc.Nodes.Where(n => n != instance && !LayerRow.Flatten(n).Any(r => r.Node == instance))
                .Select(n => new Choice(n["id"]!.ToString(), $"{n["name"] ?? n["id"]} · {n["id"]}"));
            var layer = Picker("SlotLayer", "Layer", candidates);
            if (await ConfirmAsync("Move into " + slot, Panel(Note(SlotLimits(spec)), layer), "Move") &&
                Selected(layer) is string node)
                await WriteAsync(new { cmd = "move_into", screen = doc.Screen, breakpoint, node, parent, slot }, node);
        }));
    }

    async Task PlaceInstance(string component, string? parent = null, string? slot = null) {
        var doc = document ?? throw new InvalidOperationException("Wait for the screen to load.");
        if (slot == null) {
            var destinations = doc.Frames(null).Select(f => new Choice(f["id"]!.ToString(), $"{f["name"] ?? f["id"]} · {f["id"]}"));
            var pick = Picker("InstanceParent", "Destination", destinations.Prepend(new(null, "Screen")), layerId);
            if (!await ConfirmAsync("Place " + component, pick, "Place")) return;
            parent = Selected(pick);
        }
        if (doc != document) return;
        var id = doc.Fresh(component);
        await WriteAsync(new { cmd = "add_node", screen = doc.Screen, breakpoint, parent, slot,
            node = new { type = "instance", id, component } }, id);
    }

    void ShowSlots(LayerRow selection) {
        string owner = selection.Id.Split('/')[0];
        foreach (var row in LayerRow.Flatten(selection.Node)) {
            if (row.Node["slot"] is not JsonObject slot || row.Id.Split('/')[0] != owner) continue;
            var rect = row.Node["rect"]!;
            var at = view.CanvasPoint(CanvasDocument.Number(rect, "x"), CanvasDocument.Number(rect, "y"));
            var mark = new Border {
                Width = Math.Max(24, CanvasDocument.Number(rect, "w") * view.Zoom),
                Height = Math.Max(24, CanvasDocument.Number(rect, "h") * view.Zoom),
                BorderBrush = Handle.Background, BorderThickness = new Thickness(2), IsHitTestVisible = false,
                Child = new Border { Background = Handle.Background, VerticalAlignment = VerticalAlignment.Top,
                    Child = new TextBlock { Text = slot["name"] + " slot", Foreground = Handle.BorderBrush } },
            };
            Canvas.SetLeft(mark, at.X);
            Canvas.SetTop(mark, at.Y);
            SpacingHandles.Children.Add(mark);
        }
    }
}
