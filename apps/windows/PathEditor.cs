using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Screens.Models;

namespace Screens;

public partial class MainWindow {
    void EditPath(object sender, RoutedEventArgs e) => RunAction(async () => {
        if (Layers.SelectedItem is not LayerRow layer || design == null) return;
        int pending = revision;
        string screen = design["id"]!.ToString(), node = layer.Id;
        if (layer.Kind != "path") {
            if (await ConfirmAsync("Convert to path", Note($"Convert {layer.Name} across all layouts?"), "Convert") && pending == revision)
                await WriteAsync(new { cmd = "convert_to_path", screen, node });
            return;
        }
        var reply = await SessionAsync(new { cmd = "path", screen, node, breakpoint, state, modes, locale, asShown = true });
        var points = PathPoint.Read(reply).ToArray();
        if (points.Length == 0) throw new CoreException("This path has no anchors.");
        var anchor = Options("Anchor", points.Select(p => p.ToString()).ToArray());
        string[] operations = ["move", "handle", "removeHandle", "insert", "smooth", "corner", "delete", "close"];
        var action = Options("Action", "Move anchor", "Set handle", "Remove handle", "Insert nearest point",
            "Smooth", "Make corner", "Delete anchor", "Toggle open or closed");
        var direction = Options("Handle", "Incoming", "Outgoing");
        var split = new CheckBox { Content = "Keep the opposite handle fixed" };
        var x = new NumberBox { Header = "X in screen points" };
        var y = new NumberBox { Header = "Y in screen points" };
        string Handle() => direction.SelectedIndex == 0 ? "in" : "out";
        void Update(object? sender = null, SelectionChangedEventArgs? args = null) {
            if (anchor.SelectedIndex < 0 || action.SelectedIndex < 0) return;
            string op = operations[action.SelectedIndex];
            var value = points[anchor.SelectedIndex].Anchor;
            direction.Visibility = op is "handle" or "removeHandle" ? Visibility.Visible : Visibility.Collapsed;
            split.Visibility = op == "handle" ? Visibility.Visible : Visibility.Collapsed;
            x.Visibility = y.Visibility = op is "move" or "insert" or "handle" ? Visibility.Visible : Visibility.Collapsed;
            if (op == "handle") value = value[Handle()] ?? value;
            x.Value = value["x"]!.GetValue<double>();
            y.Value = value["y"]!.GetValue<double>();
        }
        anchor.SelectionChanged += Update;
        action.SelectionChanged += Update;
        direction.SelectionChanged += Update;
        Update();
        var scope = state != null ? $"{state} at all widths" : breakpoint != null ? $"{breakpoint} and wider" : "Base design";
        if (!await ConfirmAsync(layer.Name, Panel(Note(scope), anchor, action, direction, x, y, split), "Apply")) return;
        if (pending != revision) throw new CoreException("The design changed. Select the path again.");
        var edit = points[anchor.SelectedIndex].Edit(operations[action.SelectedIndex], Handle(), x.Value, y.Value, split.IsChecked == true);
        await WriteAsync(new { cmd = "edit_path", screen, node, breakpoint, state, locale, asShown = true, edits = new[] { edit } });
    });
}
