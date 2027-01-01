using System.Text.Json.Nodes;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media.Imaging;
using Screens.Models;
using Windows.Storage.Streams;

namespace Screens;

public partial class MainWindow {
    JsonNode? Contract(string? id) => components.FirstOrDefault(c => c!["id"]!.ToString() == id);

    void ComponentRows(string id, JsonNode source) {
        var scope = Scope;
        if (BaseDesign && source["type"]?.ToString() != "instance")
            ActionRow(Fields, "CreateComponent", "Create local component…", () => RunAction(async () => {
                var key = new TextBox { Header = "Component ID", Text = id };
                var name = new TextBox { Header = "Name", Text = source["name"]?.ToString() ?? id };
                if (await ConfirmAsync("Create component", Panel(key, name,
                    Note("Replaces this layer with an instance. Text layers become props.")), "Create"))
                    await WriteAsync(new { cmd = "create_component", screen = scope.Screen, node = id,
                        id = key.Text.Trim(), name = name.Text.Trim() });
            }));
        if (Contract(source["component"]?.ToString()) is not JsonNode contract) return;
        string component = contract["id"]!.ToString();
        ActionRow(Fields, "InstanceContract", $"{contract["name"]} · {DesignSystem.Source(contract)}…",
            () => RunAction(() => ComponentDetails(component)));
        foreach (var (key, prop) in contract["props"]?.AsObject() ?? []) {
            string type = prop!["type"]!.ToString();
            string value = (source["props"]?[key] ?? prop["default"])?.ToString() ?? "";
            string[]? options = type switch {
                "boolean" => ["false", "true"],
                "enum" => prop["options"]!.AsArray().Select(o => o!.ToString()).ToArray(),
                _ => null,
            };
            if (type == "boolean") value = value.ToLowerInvariant();
            ActionRow(Fields, "Prop." + key, key, () =>
                RunAction(() => EditField(scope, id, "props." + key, key, value, options, type)), value);
        }
        var active = source["states"]?.AsArray().Select(s => s!.ToString()).ToList() ?? [];
        var states = contract["states"]?.AsArray().Select(s => s!.ToString()).Where(s => !s.Contains('+')) ?? [];
        foreach (string name in states.Union(active)) {
            bool on = active.Contains(name);
            ActionRow(Fields, "State." + name, name, () => RunAction(async () => {
                var next = on ? active.Where(s => s != name).ToArray() : active.Append(name).ToArray();
                await WriteAsync(scope.Edit(id, "states", next.Length == 0 && BaseDesign ? null : next));
            }), on ? "On" : "Off");
        }
        foreach (var slot in contract["slots"]?.AsObject() ?? []) SlotRows(id, slot.Key);
    }

    async Task ComponentDetails(string component, string? look = null) {
        var contract = Contract(component)!;
        var preview = await SessionAsync(new { cmd = "component_preview", component, look, modes });
        var uses = await SessionAsync(new { cmd = "component_usages", component });
        var panel = Panel(Note($"{DesignSystem.Source(contract)} · {contract["file"]}"));
        using var stream = new InMemoryRandomAccessStream();
        using var writer = new DataWriter(stream);
        writer.WriteBytes(Convert.FromBase64String(preview["png"]!.ToString()));
        await writer.StoreAsync();
        stream.Seek(0);
        var bitmap = new BitmapImage();
        await bitmap.SetSourceAsync(stream);
        var image = new Image { Source = bitmap };
        var marks = preview["marks"]!.AsArray();
        var choices = marks.Select((m, i) => new Choice(i.ToString(),
            (m!["label"]?.ToString() ?? "Default") + (m["state"] is JsonNode state ? $" · {state}" : "")));
        var pick = Picker("VariantPreview", "Preview", choices.Prepend(new(null, "All appearances")));
        var viewport = new Canvas { Height = 200, IsHitTestVisible = false };
        viewport.Children.Add(image);
        // Mark rectangles are in design points even when Rust caps the PNG resolution.
        void ZoomToVariant() {
            if (viewport.ActualWidth <= 0 || pick.SelectedIndex < 0) return;
            var rect = pick.SelectedIndex == 0 ? null : marks[pick.SelectedIndex - 1]!["rect"];
            double width = CanvasDocument.Number(preview, "width"), height = CanvasDocument.Number(preview, "height");
            double w = rect == null ? width : CanvasDocument.Number(rect, "w");
            double h = rect == null ? height : CanvasDocument.Number(rect, "h");
            double x = rect == null ? 0 : CanvasDocument.Number(rect, "x");
            double y = rect == null ? 0 : CanvasDocument.Number(rect, "y");
            double scale = Math.Min(2, Math.Min(viewport.ActualWidth / Math.Max(1, w + 16), viewport.Height / Math.Max(1, h + 16)));
            viewport.Clip = new Microsoft.UI.Xaml.Media.RectangleGeometry {
                Rect = new Windows.Foundation.Rect(0, 0, viewport.ActualWidth, viewport.Height),
            };
            image.Width = width * scale;
            image.Height = height * scale;
            Canvas.SetLeft(image, viewport.ActualWidth / 2 - (x + w / 2) * scale);
            Canvas.SetTop(image, viewport.Height / 2 - (y + h / 2) * scale);
            AutomationProperties.SetName(image, $"{contract["name"]} · {pick.SelectedItem}");
        }
        viewport.SizeChanged += (_, _) => ZoomToVariant();
        pick.SelectionChanged += (_, _) => ZoomToVariant();
        panel.Children.Add(pick);
        panel.Children.Add(viewport);
        ShowSystemPage(contract["name"]!.ToString(), panel, add => {
            if (state == null && ScreenList.SelectedItem != null)
                add("PlaceInstance", "Place instance…", () => PlaceInstance(component));
            else panel.Children.Add(Note("Choose Default on a screen to place an instance."));
            if (look != null) add("AllLooks", "Show all variants and states", () => ComponentDetails(component));
            foreach (var name in contract["states"]?.AsArray() ?? [])
                add("Look." + name, $"Preview {name} across variants", () => ComponentDetails(component, name!.ToString()));
            if (contract["library"]?.GetValue<bool>() != true)
                add("EditLook", "Edit state appearance…", () => EditLook(contract, look));
            else panel.Children.Add(Note("Edit the definition in its library. Instance props and slot content belong to this project."));
            foreach (var (key, prop) in contract["props"]?.AsObject() ?? [])
                panel.Children.Add(Note($"{key} · {prop!["type"]} · Default {prop["default"]} {DesignSystem.List(prop["options"])}\n{prop["description"]}"));
            foreach (var (slot, spec) in contract["slots"]?.AsObject() ?? [])
                panel.Children.Add(Note($"Slot {slot} · {spec!["description"]} · {SlotLimits(spec)}"));
            foreach (var (platform, link) in contract["code"]?.AsObject() ?? [])
                panel.Children.Add(Note($"{platform} · {link!["name"]} · {link["import"]} {link["source"]}\n{link["props"]} {link["slots"]}"));
            Usages(uses, panel, add);
        });
    }

    async Task EditLook(JsonNode contract, string? look) {
        string component = contract["id"]!.ToString();
        var stateName = new TextBox { Header = "State or combination", Text = look ?? "hover", PlaceholderText = "hover+focus" };
        AutomationProperties.SetAutomationId(stateName, "LookName");
        var variants = new List<(string? Prop, string? Option)> { (null, null) };
        foreach (var (key, prop) in contract["props"]?.AsObject() ?? [])
            foreach (var option in prop!["options"]?.AsArray() ?? []) variants.Add((key, option!.ToString()));
        var variant = Picker("LookVariant", "Variant", variants.Select((v, i) =>
            new Choice(i.ToString(), i == 0 ? "All variants" : $"{v.Prop} = {v.Option}")));
        if (!await ConfirmAsync("State appearance", Panel(stateName, variant), "Inspect")) return;
        var (propName, optionName) = variants[variant.SelectedIndex];
        string name = stateName.Text.Trim();
        var reply = await SessionAsync(new { cmd = "component_look", component, name, prop = propName, option = optionName });
        var layers = reply["layers"]!.AsArray();
        var layer = Picker("LookLayer", "Layer", layers.Select(l => new Choice(l!["id"]!.ToString(),
            $"{l["name"] ?? l["id"]} · {l["kind"]}")));
        var field = Picker("LookField", "Field", new[] { "fill", "stroke", "strokeWidth", "radius", "opacity",
            "style.color", "style.fontSize", "outline.color", "outline.width", "outline.offset" }
            .Concat(layers.SelectMany(l => l!["changed"]!.AsArray().Select(f => f!.ToString()))).Distinct()
            .Select(f => new Choice(f, f)));
        var value = new TextBox { Header = "Value or {token}" };
        AutomationProperties.SetAutomationId(value, "LookValue");
        var changed = Note("");
        void Refresh() {
            if (layer.SelectedIndex < 0 || Selected(field) is not string key) return;
            var row = layers[layer.SelectedIndex]!;
            changed.Text = $"Changed here · {DesignSystem.List(row["changed"])}";
            var shown = row["shown"];
            // What follows `props.` is one prop's name, as in the core's `field_keys`.
            foreach (var part in key.Split('.', key.StartsWith("props.") ? 2 : int.MaxValue)) shown = (shown as JsonObject)?[part];
            value.Text = shown?.ToString() ?? "";
        }
        layer.SelectionChanged += (_, _) => Refresh();
        field.SelectionChanged += (_, _) => Refresh();
        Refresh();
        var reset = new CheckBox { Content = "Reset this field to the inherited appearance" };
        if (!await ConfirmAsync($"Edit {reply["name"]}", Panel(layer, field, changed, value, reset,
            Note("Applies to every instance in this state and variant.")), "Save")) return;
        var request = new Dictionary<string, object?> {
            ["cmd"] = "set_component_look", ["component"] = component, ["name"] = name,
            ["prop"] = propName, ["option"] = optionName, ["node"] = Selected(layer), ["field"] = Selected(field),
        };
        if (reset.IsChecked != true) request["value"] = Selected(field) == "outline.color"
            ? value.Text.Trim() : InspectorScope.Parse(Selected(field)!, value.Text);
        if (await WriteAsync(request) != null)
            await ComponentDetails(component, Contract(component)?["states"]?.AsArray()
                .Any(s => s!.ToString() == reply["name"]!.ToString()) == true ? reply["name"]!.ToString() : null);
    }
}
