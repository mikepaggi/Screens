using System.Text.Json;
using System.Text.Json.Nodes;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Screens.Models;

namespace Screens;

public partial class MainWindow {
    JsonNode? inspection;
    InspectorScope Scope => new(document!.Screen, breakpoint, state);
    double inspectorSize = 14;

    Button ActionRow(StackPanel host, string key, string title, Action action, string? displayValue = null) {
        var label = new TextBlock { Text = title, TextWrapping = TextWrapping.Wrap, FontSize = inspectorSize };
        var button = new Button { HorizontalAlignment = HorizontalAlignment.Stretch,
                                  HorizontalContentAlignment = HorizontalAlignment.Left };
        if (displayValue == null) button.Content = label;
        else {
            var value = new TextBlock { Text = displayValue, TextWrapping = TextWrapping.Wrap,
                FontSize = inspectorSize, FontWeight = Microsoft.UI.Text.FontWeights.SemiBold };
            var row = new Grid { ColumnSpacing = 8 };
            if (inspectorSize * settings.TextScaleFactor > 16) {
                row.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
                row.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
                Grid.SetRow(value, 1);
            } else {
                row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
                row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
                value.TextAlignment = TextAlignment.Right;
                Grid.SetColumn(value, 1);
            }
            row.Children.Add(label);
            row.Children.Add(value);
            button.Content = row;
            button.HorizontalContentAlignment = HorizontalAlignment.Stretch;
            title += " · " + displayValue;
        }
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetAutomationId(button, key);
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetName(button, title);
        button.GotFocus += (_, _) => button.StartBringIntoView();
        button.Click += (_, _) => action();
        host.Children.Add(button);
        return button;
    }

    void Inspect(LayerRow? layer) {
        PathButton.Visibility = EditTextButton.Visibility = Visibility.Collapsed;
        Fields.Children.Clear();
        AccessibilityFields.Children.Clear();
        AccessibilityHint.Visibility = Visibility.Visible;
        SelectionTitle.Text = "";
        SelectionCard.Visibility = Visibility.Collapsed;
        SelectionHint.Visibility = Visibility.Collapsed;
        Details.Text = "";
        spacing = null;
        if (layer == null || document == null || inspection == null) return;
        var scope = Scope;
        var id = layer.Id;
        var node = layer.Node;
        var rect = node["rect"];
        SelectionTitle.Text = layer.Kind == "screen" ? layer.Name : $"{layer.Name} · {layer.Kind}";
        SelectionCard.Visibility = Visibility.Visible;
        SelectionHint.Visibility = layer.Kind == "screen" ? Visibility.Visible : Visibility.Collapsed;
        static string Size(JsonNode? number) => number?.GetValue<double>().ToString("0.##") ?? "–";
        Details.Text = (rect == null
            ? $"Size     {Size(node["width"])} × {Size(node["height"])}"
            : $"X {Size(rect["x"])}    Y {Size(rect["y"])}    ·    {Size(rect["w"])} × {Size(rect["h"])}") + $"\n{scope.Label}";
        void Heading(string text) => Fields.Children.Add(new TextBlock {
            Text = text, Style = (Style)Workspace.Resources["GroupTitle"], FontSize = inspectorSize,
        });
        void NoteRow(string title) => Fields.Children.Add(new TextBlock {
            Text = title, TextWrapping = TextWrapping.Wrap, FontSize = inspectorSize,
        });
        void Command(string key, string title, object request, string? select = null) =>
            ActionRow(Fields, key, title, () => RunAction(() => WriteAsync(request, select)));

        foreach (var hidden in document.Nodes.Where(n => n["visible"]?.GetValue<bool>() == false)) {
            var target = hidden["id"]!.ToString();
            Command("Show." + target, $"Show {hidden["name"] ?? hidden["id"]}", scope.Edit(target, "visible", true), target);
        }
        if (layer.Kind == "screen") {
            if (state == null && collections.OfType<JsonObject>().Any(c => c["byWidth"]?.GetValue<bool>() != true)) Heading("View");
            ModeRows(null);
            if (breakpoint != null && state == null && inspection["document"]!["breakpoints"]?[breakpoint]?["childOrder"] is JsonArray { Count: > 0 }
                && document.Nodes.FirstOrDefault() is JsonNode first)
                Command("ResetOrder", "Reset screen order", scope.Layout(first["id"]!.ToString(), "reorder_node"));
            foreach (var point in availableWidths.Where(p => !Breakpoints.Items.Cast<Choice>().Any(b => b.Id == p)))
                if (BaseDesign) Command("AddWidth." + point, "Add breakpoint " + point,
                    new { cmd = "add_breakpoint", screen = scope.Screen, name = point });
            return;
        }
        if (document.Source(id) is not JsonNode source) {
            if (node["slot"] is JsonObject slot) SlotRows(id.Split('/')[0], slot["name"]!.ToString());
            NoteRow("This layer belongs to a component. Select its instance to edit placement.");
            return;
        }
        if (source["type"]!.ToString() is "frame" or "instance") ModeRows(id);
        ComponentRows(id, source);
        if (layer.Kind == "text") {
            EditTextButton.Visibility = locale == null && StringId(source) == null ? Visibility.Visible : Visibility.Collapsed;
            TextActions(layer, source);
        }
        if (layer.Kind is "path" or "rect" or "ellipse") {
            if (layer.Kind == "path") ActionRow(Fields, "Points", "Edit points on canvas", () => RunAction(() => OpenPoints(id)));
            ActionRow(Fields, "Combine", "Combine shapes…", () => RunAction(() => CombineShapes(source)));
            PathButton.Content = layer.Kind == "path" ? "Edit path…" : "Convert to path…";
            PathButton.Visibility = Visibility.Visible;
        }

        void Field(string key, string label, string fallback = "", string[]? options = null) {
            JsonNode? raw = source;
            foreach (var part in key.Split('.')) raw = (raw as JsonObject)?[part];
            string value = raw?.ToString() ?? fallback;
            if (raw is JsonValue v && v.TryGetValue<bool>(out bool flag)) value = flag ? "true" : "false";
            bool accessibility = key.StartsWith("a11y.");
            ActionRow(accessibility ? AccessibilityFields : Fields, "Edit." + key, label,
                () => RunAction(() => EditField(scope, id, key, label, value, options)), value.Length == 0 ? "Set…" : value);
            if (raw is JsonValue && !value.StartsWith('{') && value is not ("fill" or "hug") &&
                (key is "width" or "height" or "fill" or "stroke" or "strokeWidth" or "radius" or "style.color" or "style.fontSize"
                    or "layout.gap" or "layout.padding" || key.StartsWith("layout.padding.")))
                ActionRow(Fields, "Promote." + key, $"Create token from {label}…", () => RunAction(async () => {
                    var path = new TextBox { Header = "New token path" };
                    if (await ConfirmAsync("Create project token", Panel(Note($"{label} · {value}"), path), "Create"))
                        await WriteAsync(new { cmd = "promote_to_token", screen = scope.Screen, node = id, field = key,
                            token = path.Text.Trim(), breakpoint = scope.Breakpoint, state = scope.State, asShown = true });
                }));
        }
        var changes = state != null && inspection["state"] == null ? null : inspection["overrides"]?[id];
        if (changes is JsonObject { Count: > 0 } fields)
            Command("ResetLayer", "Reset layer · " + string.Join(", ", fields.Select(f => f.Key)), scope.Layout(id, "reset_layer"));
        Heading("Position and size");
        var parent = source.Parent?.Parent;
        bool inStack = parent?["layout"] != null;
        if (inStack) Field("absolute", "Absolute position", "false", ["false", "true"]);
        if (inStack && source["absolute"]?.GetValue<bool>() != true)
            NoteRow("Auto layout sets X and Y. Choose absolute position to move freely.");
        else {
            Field("x", "X", "0");
            Field("y", "Y", "0");
        }
        Field("width", "Width", "hug");
        Field("height", "Height", "hug");
        Heading(layer.Kind == "text" ? "Typography" : "Appearance");
        Field("opacity", "Opacity", "1");
        if (layer.Kind == "text") {
            var text = node["text"]!;
            Field("style.fontFamily", "Font family", text["fontFamily"]!.ToString());
            Field("style.fontWeight", "Weight", text["fontWeight"]!.ToString());
            Field("style.lineHeight", "Line height");
            Field("style.fontSize", "Size", text["fontSize"]!.ToString());
            Field("style.fontStyle", "Style", text["fontStyle"]?.ToString() ?? "normal", ["normal", "italic"]);
            Field("style.underline", "Underline", "false", ["false", "true"]);
            Field("style.color", "Text color", text["color"]?.ToString() ?? "");
        } else if (source["type"]!.ToString() != "instance") {
            if (layer.Kind == "image") {
                Field("src", "Image source");
                if (node["src"] is JsonNode src)
                    ActionRow(Fields, "Motion", "Duration, loop and still…", () => RunAction(() => MotionSettings(layer, src.ToString())));
            }
            else Field("fill", "Fill");
            Field("stroke", "Stroke");
            if (source["stroke"] != null) Field("strokeWidth", "Stroke width", "1");
            if (layer.Kind is not ("path" or "ellipse")) Field("radius", "Radius", "0");
        }
        Heading("Layout");
        if (source["layout"] != null) {
            Field("layout.direction", "Direction", "column", ["column", "row"]);
            Field("layout.wrap", "Wrap", "false", ["false", "true"]);
            Field("layout.gap", "Gap", "0");
            var padding = source["layout"]!["padding"];
            if (padding is not JsonObject) Field("layout.padding", "Padding", "0");
            foreach (var side in new[] { "top", "right", "bottom", "left" })
                Field("layout.padding." + side, "Padding " + side, padding is JsonValue ? padding.ToString() : "0");
            LoadSpacing(scope, id);
        } else if (source["type"]!.ToString() == "frame")
            Command("AddLayout", "Add auto layout", scope.Layout(id, "add_auto_layout"));
        if (BaseDesign) {
            var frame = document.Fresh("stack");
            Command("WrapLayout", "Wrap in auto layout", new {
                cmd = "group", screen = scope.Screen, nodes = new[] { id }, id = frame, direction = "column",
            }, frame);
        } else NoteRow("Wrapping adds a frame to every layout. Use Base and Default.");
        if (state != null && parent?["type"] == null)
            NoteRow("A state can only reorder layers inside a frame.");
        else if (source.Parent is JsonArray siblings) {
            int index = siblings.IndexOf(source);
            if (index > 0) Command("Earlier", "Move earlier", scope.Layout(id, "reorder_node", index - 1));
            if (index + 1 < siblings.Count) Command("Later", "Move later", scope.Layout(id, "reorder_node", index + 1));
            if (!BaseDesign) Command("ResetOrder", "Reset sibling order", scope.Layout(id, "reorder_node"));
        }
        Command("HideLayer", "Hide layer", scope.Edit(id, "visible", false));
        AccessibilityHint.Visibility = Visibility.Collapsed;
        Field("a11y.role", "Role", "", ["", "button", "link", "heading", "image", "text", "textfield", "checkbox",
            "switch", "radio", "slider", "tab", "list", "listitem", "navigation", "header", "main", "footer", "group", "none"]);
        Field("a11y.label", "Accessible name");
        Field("a11y.hint", "Hint");
        Field("a11y.hidden", "Decorative", "false", ["false", "true"]);
    }

    void EditText(object sender, RoutedEventArgs e) {
        if (Layers.SelectedItem is LayerRow layer)
            RunAction(() => EditField(Scope, layer.Id, "text", "Text", layer.Node["text"]!["content"]!.ToString(), null));
    }
    void Undo(object sender, RoutedEventArgs e) => RunAction(() => WriteAsync(new { cmd = "undo" }));
    void Redo(object sender, RoutedEventArgs e) => RunAction(() => WriteAsync(new { cmd = "redo" }));

    async Task EditField(InspectorScope scope, string id, string field, string label, string value, string[]? options, string? propType = null) {
        int pending = revision;
        var current = core!;
        var input = new TextBox { Header = label, Text = value, AcceptsReturn = field == "text", TextWrapping = TextWrapping.Wrap };
        var pick = new ComboBox { Header = label, HorizontalAlignment = HorizontalAlignment.Stretch };
        if (options != null) Choose(pick, options.Select(o => new Choice(o, o == "" ? "Automatic" : o)), value);
        Control editor = options == null ? input : pick;
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetAutomationId(editor, "PropertyValue");
        string Read() => options == null ? input.Text : Selected(pick) ?? "";
        object? Parsed() => propType switch {
            "boolean" => bool.Parse(Read()),
            "string" or "enum" => Read(),
            _ => InspectorScope.Parse(field, Read()),
        };
        var note = Note(field switch {
            "width" or "height" => "Enter points, a {token}, hug for content or fill for a flow child.",
            "opacity" => "Enter a number from 0 to 1.",
            "src" => "Enter a project-relative file or a {token}.",
            "fill" or "stroke" or "style.color" => "Enter a color or a {token}.",
            _ => "",
        });
        var result = Note("");
        var choices = new ComboBox { Header = "Design token", HorizontalAlignment = HorizontalAlignment.Stretch,
                                     PlaceholderText = "Choose a token", Visibility = Visibility.Collapsed };
        var extras = Panel();
        if (field is "width" or "height" or "src" or "style.lineHeight" or "fill" or "stroke" or "strokeWidth" or "radius" or "style.color" or "style.fontSize"
            or "layout.gap" or "layout.padding" || field.StartsWith("layout.padding.")) {
            var tokens = current.Call(JsonSerializer.Serialize(new { cmd = "tokens", field, modes }))["tokens"]!.AsArray();
            if (tokens.Count > 0) {
                choices.ItemsSource = tokens.Select(t => new Choice("{" + t!["path"] + "}", $"{t["path"]} · {DesignSystem.Value(t)} · {DesignSystem.Source(t)}")).ToList();
                Microsoft.UI.Xaml.Automation.AutomationProperties.SetAutomationId(choices, "CompatibleTokens");
                choices.Visibility = Visibility.Visible;
                choices.SelectionChanged += (_, _) => {
                    if (Selected(choices) is string reference) input.Text = reference;
                };
            }
            if (strictTokens) extras.Children.Add(Note("Project rules require tokens for styled values. Choose a compatible reference or preview to check the value."));
            if (field.StartsWith("layout.")) ActionRow(extras, "SnapToken", "Snap to nearest spacing token", () => {
                try {
                    if (Parsed() is not double points) { result.Text = "Enter a number of points first."; return; }
                    var snap = InspectorScope.Snap(current, field, points, true, modes);
                    if (snap.Value is string reference) input.Text = reference;
                    else result.Text = "No nearby spacing token.";
                } catch (Exception error) { result.Text = error.Message; }
            });
        }
        AnnounceChanges(result);
        var preview = new Button { Content = "Preview" };
        Microsoft.UI.Xaml.Automation.AutomationProperties.SetAutomationId(preview, "PreviewProperty");
        preview.Click += (_, _) => {
            if (pending != revision) { result.Text = "Design changed. Reopen the editor."; return; }
            try {
                var command = scope.Edit(id, field, Parsed(), true, modes);
                var reply = current.Call(JsonSerializer.Serialize(command));
                result.Text = reply["rejected"] is JsonArray { Count: > 0 } errors
                    ? errors[0]!["message"]!.ToString() : "Preview on canvas";
                DrawCanvas(false);
            } catch (Exception error) { result.Text = error.Message; }
        };
        try {
            if (!await ConfirmAsync(label, Panel(Note(scope.Label), editor, choices, note, extras, preview, result), "Apply")) return;
        } finally {
            if (!closed && current == core) {
                current.Call("""{"cmd":"end_preview"}""");
                DrawCanvas(false);
            }
        }
        if (pending != revision) throw new InvalidOperationException("The design changed. Select the layer again.");
        if (Read() != value) await WriteAsync(scope.Edit(id, field, Parsed()));
    }

    async Task<JsonNode?> WriteAsync(object command, string? select = null, bool selectAdded = false,
                                     int? pointIndex = null, bool inDialog = false) {
        int pending = revision;
        var current = core!;
        var edit = JsonSerializer.SerializeToNode(command)!;
        edit["ifUnchanged"] = true;
        var request = edit.ToJsonString();
        // A picker or edit dialog can stay open through an outside change.
        // Refresh first so an old preview never silently replaces the new work.
        var changes = await Task.Run(() => current.Call("""{"cmd":"reload_if_changed","track":true}"""));
        if (current != core) return null;
        if (changes["changed"]?.GetValue<bool>() == true || (busy && actionVersion != outsideVersion)) {
            await ShowProjectAsync();
            // WinUI allows only one ContentDialog per window. Batch capture
            // reports the failure in its own dialog and stops the batch.
            if (!inDialog) await ConfirmAsync("Project changed", Note("Review the latest design and try again. Your action wasn’t applied."));
            return null;
        }
        if (pending != revision) return null;
        var reply = await Task.Run(() => current.Call(request));
        if (current == core) {
            if (pending == revision) {
                layerId = selectAdded ? reply["node"]?.ToString() : select ?? layerId;
                if (pointIndex is int index && layerId != null) resumePoints = (layerId, index);
            }
            await ShowProjectAsync();
        }
        return reply;
    }
}
