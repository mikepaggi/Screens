using System.Text.Json;
using System.Text.Json.Nodes;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Screens.Models;
using Windows.System;

namespace Screens;

public partial class MainWindow {
    Action? closeProperty;
    StackPanel? propertyPanel;

    bool IsPropertyControl(object source) {
        for (var item = source as DependencyObject; item != null; item = Microsoft.UI.Xaml.Media.VisualTreeHelper.GetParent(item))
            if (item == propertyPanel) return true;
        return false;
    }

    void BehaviorRows(InspectorScope scope, string? node, JsonNode reply) {
        var behavior = reply["document"]!["behavior"];
        var layer = node == null ? null : behavior?["layers"]?[node];
        void Row(string field, string label, List<Choice>? options = null) {
            var raw = node == null ? behavior?["notes"] : layer?[field];
            var value = raw is JsonArray lines ? string.Join("\n", lines) : raw?.ToString() ?? "";
            if (options != null && !options.Any(c => c.Id == value)) options.Add(new(value, value));
            PropertyRow(Fields, scope, node, field, label, value, options, behavior: true);
        }
        if (node == null) {
            Row("screenNotes", "Screen notes");
            return;
        }
        Row("action", "When used");
        Row("goesTo", "Opens screen", [new("", "None"), .. screens.Select(s => new Choice(s.Id, s.Label))]);
        Row("shows", "Shows state", [new("", "None"), new("default", "Normal design"),
            .. ScreenRow.States(reply).Where(s => s.Id != null && reply["states"]?[s.Id]?.ToString() is "designed" or "described")]);
        Row("rules", "Rules");
        Row("notes", "Notes");
    }

    void PropertyRow(StackPanel host, InspectorScope scope, string? node, string field, string label,
                     string value, List<Choice>? options, bool behavior = false) {
        var key = "Edit." + (behavior ? "behavior." : "") + field;
        var display = options?.Find(c => c.Id == value)?.Label ?? (value.Length == 0 ? "Set…" : value);
        Button row = null!;
        row = ActionRow(host, key, label, () => {
            if (busy || closed || core == null || !host.Children.Contains(row)) return;
            closeProperty?.Invoke();
            try { OpenProperty(host, row, scope, node, field, label, value, options, behavior, core); }
            catch (Exception error) { Status.Text = error.Message; }
        }, display);
    }

    // Only the active row owns a draft. Rebuilding the inspector invalidates
    // it even if the user returns to the same layer during an outside read.
    void OpenProperty(StackPanel host, Button row, InspectorScope scope, string? node, string field,
                      string label, string value, List<Choice>? options, bool behavior, Core current) {
        int pending = revision;
        var panel = new StackPanel { Spacing = 6, Margin = new Thickness(4, 4, 4, 10) };
        bool Active() => !closed && propertyPanel == panel && current == core && pending == revision &&
            document != null && Scope == scope && layerId == node;
        bool multiline = behavior && field is "screenNotes" or "rules" or "notes";
        var input = new TextBox { Header = label, Text = value, AcceptsReturn = multiline,
            TextWrapping = TextWrapping.Wrap, MinHeight = multiline ? 80 : 32 };
        var pick = new ComboBox { Header = label, HorizontalAlignment = HorizontalAlignment.Stretch };
        if (options != null) Choose(pick, options, value);
        Control editor = options == null ? input : pick;
        editor.FontSize = inspectorSize;
        AutomationProperties.SetAutomationId(editor, "PropertyValue");
        AutomationProperties.SetName(editor, label);
        string Read() => options == null ? input.Text : Selected(pick) ?? "";
        object Edit(bool preview) => behavior ? scope.Behavior(node, field, Read()) :
            scope.Edit(node!, field, InspectorScope.Parse(field, Read()), preview, modes);

        var result = new TextBlock { TextWrapping = TextWrapping.Wrap, FontSize = inspectorSize };
        AutomationProperties.SetAutomationId(result, "PropertyValidation");
        AutomationProperties.SetLiveSetting(result, AutomationLiveSetting.Polite);
        AnnounceChanges(result);
        void Report(string message) {
            result.Text = message;
            AutomationProperties.SetHelpText(editor, message);
            result.StartBringIntoView();
        }
        var scopeText = behavior ? "All widths and states" : scope.Label;
        panel.Children.Add(new TextBlock { Text = scopeText, TextWrapping = TextWrapping.Wrap, FontSize = inspectorSize });
        panel.Children.Add(editor);
        var hint = field switch {
            "width" or "height" => "Enter points, a {token}, hug for content or fill for a flow child.",
            "opacity" => "Enter a number from 0 to 1.",
            "src" => "Enter a project-relative file or a {token}.",
            "rules" or "screenNotes" => "One per line. Clear to remove all.",
            _ => "",
        };
        AutomationProperties.SetHelpText(editor, $"{scopeText}. {hint}");
        if (hint != "") panel.Children.Add(Note(hint));
        PropertyPickers(panel, field, input, current, Report);
        panel.Children.Add(result);
        bool previewing = false;
        void EndPreview() {
            if (!previewing || closed || current != core) return;
            previewing = false;
            current.Call("""{"cmd":"end_preview"}""");
            if (document != null) DrawCanvas(false);
        }
        void Changed() {
            if (!Active()) return;
            EndPreview();
            result.Text = "";
            AutomationProperties.SetHelpText(editor, $"{scopeText}. {hint}");
        }
        input.TextChanged += (_, _) => Changed();
        pick.SelectionChanged += (_, _) => Changed();
        void Close() {
            closeProperty = null;
            propertyPanel = null;
            host.Children.Remove(panel);
            row.Visibility = Visibility.Visible;
            EndPreview();
        }
        void Cancel() {
            if (!Active()) return;
            Close();
            row.Focus(FocusState.Keyboard);
        }
        void Apply() {
            if (!Active() || busy) return;
            if (Read() == value) { Cancel(); return; }
            RunAction(async () => {
                try {
                    EndPreview();
                    var command = Edit(false);
                    row.Visibility = Visibility.Visible;
                    row.UpdateLayout();
                    row.Focus(FocusState.Keyboard);
                    panel.Visibility = Visibility.Collapsed;
                    var reply = await WriteAsync(command, stillCurrent: Active);
                    if (reply == null && current == core && !closed)
                        Status.Text = "Selection or project changed. Edit discarded.";
                } catch (Exception error) {
                    if (!Active()) return;
                    panel.Visibility = Visibility.Visible;
                    row.Visibility = Visibility.Collapsed;
                    editor.Focus(FocusState.Keyboard);
                    Report(error.Message);
                }
            }, keepProperty: true);
        }
        if (!behavior) ActionRow(panel, "PreviewProperty", "Preview", () => {
            if (!Active() || busy) return;
            try {
                EndPreview();
                var reply = current.Call(JsonSerializer.Serialize(Edit(true)));
                previewing = true;
                Report(reply["rejected"] is JsonArray { Count: > 0 } errors
                    ? errors[0]!["message"]!.ToString() : "Preview on canvas");
                DrawCanvas(false);
            } catch (Exception error) { Report(error.Message); }
        });
        ActionRow(panel, "ApplyProperty", "Apply", Apply);
        ActionRow(panel, "CancelProperty", "Cancel", Cancel);
        panel.PreviewKeyDown += (_, e) => {
            if (Ancestor<ComboBox>(e.OriginalSource)?.IsDropDownOpen == true) return;
            if (e.Key == VirtualKey.Escape) { e.Handled = true; Cancel(); }
            else if (e.Key == VirtualKey.Enter && Ancestor<TextBox>(e.OriginalSource) == input &&
                     (!multiline || Down(VirtualKey.Control))) { e.Handled = true; Apply(); }
        };
        closeProperty = Close;
        propertyPanel = panel;
        host.Children.Insert(host.Children.IndexOf(row) + 1, panel);
        row.Visibility = Visibility.Collapsed;
        editor.Loaded += (_, _) => {
            if (!Active()) return;
            editor.Focus(FocusState.Keyboard);
            if (editor == input) input.SelectAll();
            editor.StartBringIntoView();
        };
    }
}
