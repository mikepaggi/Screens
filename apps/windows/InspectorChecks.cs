using System.Text.Json.Nodes;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Screens.Models;

namespace Screens;

public partial class MainWindow {
    void ShowChecks(JsonArray issues) {
        Checks.Children.Clear();
        var overflow = inspection!["textProblems"]!.AsArray();
        int total = issues.Count + overflow.Count;
        ChecksTab.Content = total == 0 ? "Checks" : $"Checks ({total})";
        foreach (var problem in overflow) {
            var id = InspectorScope.Owner(problem!);
            ActionRow(Checks, "Overflow." + id, $"Text overflow · {id} · {problem!["message"]}", () => {
                if (Sidebar.Visibility != Visibility.Visible) {
                    SidebarToggle.IsChecked = true;
                    TogglePane(SidebarToggle, new RoutedEventArgs());
                }
                LayersTab.IsChecked = true;
                Layers.SelectedItem = Layers.Items.Cast<LayerRow>().FirstOrDefault(l => l.Id == id);
                if (Layers.SelectedItem != null) { Layers.ScrollIntoView(Layers.SelectedItem); Layers.Focus(FocusState.Keyboard); }
            });
        }
        Diagnostics.Text = issues.Count == 0 ? "No diagnostics" : string.Join(" · ",
            issues.GroupBy(d => d!["severity"]!.ToString()).Select(group => $"{group.Key} {group.Count()}"));
        for (int i = 0; i < issues.Count; ++i) {
            var issue = issues[i]!;
            var width = issue["breakpoint"]?.ToString();
            var look = issue["state"]?.ToString();
            var text = $"{issue["severity"]} · {width ?? "Base"} · {look ?? "Default"}\n{issue["node"]} {issue["message"]}";
            ActionRow(Checks, $"Diagnostic.{i}", text, () => {
                layerId = InspectorScope.Owner(issue);
                breakpoint = width;
                state = look;
                ResetView();
                binding = true;
                Breakpoints.SelectedItem = Breakpoints.Items.Cast<Choice>().FirstOrDefault(b => b.Id == width);
                binding = false;
                LoadDesign(issue["code"]?.ToString() is "a11y-name" or "a11y-image-label"
                    ? "Edit.a11y.label" : "Details");
            });
        }
    }

    void ChangeInspectorText(object sender, SelectionChangedEventArgs e) {
        inspectorSize = ((ComboBox)sender).SelectedIndex switch { 1 => 18, 2 => 22, _ => 14 };
        OrderSummary.LineHeight = inspectorSize * 1.75;
        SelectionTitle.FontSize = Details.FontSize = Diagnostics.FontSize = OrderSummary.FontSize = inspectorSize;
        EditTextButton.FontSize = PathButton.FontSize = inspectorSize;
        if (inspection == null) return;
        Inspect(Layers.SelectedItem as LayerRow);
        ShowChecks(inspection["diagnostics"]!.AsArray());
    }

    void ChangeCanvasTheme(object sender, SelectionChangedEventArgs e) {
        int index = ((ComboBox)sender).SelectedIndex;
        if (index < 0) return;
        if (windowPreferences.Appearance != index)
            SaveWindowPreferences(windowPreferences with { Appearance = index });
        CanvasPane.RequestedTheme = index switch {
            1 => ElementTheme.Light, 2 => ElementTheme.Dark, _ => ElementTheme.Default,
        };
    }
}
