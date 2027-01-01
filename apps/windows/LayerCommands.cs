using System.Text.Json;
using System.Text.Json.Nodes;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Screens.Models;
using Windows.ApplicationModel.DataTransfer;
using Windows.System;
using static Screens.Models.CanvasDocument;

namespace Screens;

public partial class MainWindow {
    static bool Down(VirtualKey key) => Microsoft.UI.Input.InputKeyboardSource.GetKeyStateForCurrentThread(key)
        .HasFlag(Windows.UI.Core.CoreVirtualKeyStates.Down);

    static T? Ancestor<T>(object source) where T : DependencyObject {
        for (var item = source as DependencyObject; item != null; item = VisualTreeHelper.GetParent(item))
            if (item is T match) return match;
        return null;
    }

    void AuthorKey(object sender, KeyRoutedEventArgs e) {
        if (core == null || busy) return;
        if (InSystem) {
            if (e.Key == VirtualKey.Escape && Ancestor<ComboBox>(e.OriginalSource)?.IsDropDownOpen != true) {
                ReturnCanvas(sender, e);
                e.Handled = true;
            }
            return;
        }
        if (propertyPanel != null && IsPropertyControl(e.OriginalSource)) return;
        // Leave menu navigation and access keys to WinUI.
        if ((Ancestor<MenuBar>(e.OriginalSource) != null || Ancestor<RadioButton>(e.OriginalSource)?.GroupName is "Sidebar" or "Inspector" or "Breakpoints" or "Platforms"
            || Ancestor<ListView>(e.OriginalSource) == LibraryEntries) && !Down(VirtualKey.Control)) return;
        var key = e.Key;
        if (InlinePanel.Visibility == Visibility.Visible) {
            if (key == VirtualKey.Escape) { CancelText(sender, e); e.Handled = true; }
            else if (key == VirtualKey.Enter && Ancestor<TextBox>(e.OriginalSource) == InlineText) {
                CommitText(sender, e);
                e.Handled = true;
            }
            return;
        }
        if (Ancestor<TextBox>(e.OriginalSource) != null || Ancestor<ComboBox>(e.OriginalSource)?.IsDropDownOpen == true) return;
        bool ctrl = Down(VirtualKey.Control), shift = Down(VirtualKey.Shift), alt = Down(VirtualKey.Menu);
        if (ctrl && shift && key == VirtualKey.C) {
            Comments(sender, e);
            e.Handled = true;
            return;
        }
        if (!InOverview && ctrl && !shift && PlatformKey(key, alt)) {
            e.Handled = true;
            return;
        }
        if (!InOverview && ctrl && alt && key == VirtualKey.B && shownWidths.Length > 1) {
            ShowWidths.IsChecked = ShowWidths.IsChecked != true;
            ToggleWidths(sender, e);
            e.Handled = true;
            return;
        }
        if (InOverview) {
            if (key == VirtualKey.Escape) {
                if (!CancelMapDrag()) ExitOverview(sender, e);
            } else if (ctrl && key == VirtualKey.Number0) FitOverview(sender, e);
            else if (ctrl && key == VirtualKey.Z && !shift) Undo(sender, e);
            else if (ctrl && (key == VirtualKey.Y || key == VirtualKey.Z)) Redo(sender, e);
            else if (ctrl && key == VirtualKey.M && Ancestor<MapButton>(e.OriginalSource) is { } tile) tile.ArrangeItem();
            else return;
            e.Handled = true;
            return;
        }
        if (Drawing && !ctrl && !alt && DrawingKey(key, shift)) { e.Handled = true; return; }
        if (drag != null || (key == VirtualKey.Escape && SelectTool.IsChecked != true)) {
            if (key == VirtualKey.Escape) { CancelGesture(); SelectTool.IsChecked = true; }
            e.Handled = true;
            return;
        }
        if (ctrl && key == VirtualKey.N) { NewScreen(sender, e); e.Handled = true; return; }
        if (ctrl && key is VirtualKey.Z or VirtualKey.Y) {
            if (shift || key == VirtualKey.Y) Redo(sender, e); else Undo(sender, e);
            e.Handled = true;
            return;
        }
        // Let the note context menu handle Shift+F10. Never apply a
        // sidebar Delete or arrow shortcut to the hidden layer selection.
        if (Ancestor<ScrollViewer>(e.OriginalSource) == SectionPane || ReferenceEquals(e.OriginalSource, SectionToggle)) return;
        if (document == null) return;
        int step = shift ? 10 : 1;
        var (dx, dy) = key switch {
            VirtualKey.Left => (-step, 0), VirtualKey.Right => (step, 0),
            VirtualKey.Up => (0, -step), VirtualKey.Down => (0, step), _ => (0, 0),
        };
        if ((ctrl || alt) && (dx != 0 || dy != 0)) {
            if (alt) { panX += dx * 20; panY += dy * 20; DrawCanvas(true); }
            else if (Editable) MoveLayer(dx, dy);
            e.Handled = true;
            return;
        }
        if (ctrl && key is VirtualKey.Number0 or VirtualKey.Number1 or VirtualKey.Add or VirtualKey.Subtract
                or (VirtualKey)187 or (VirtualKey)189) {
            if (key == VirtualKey.Number0) FitCanvas(sender, e);
            else if (key == VirtualKey.Number1) ActualSize(sender, e);
            else if (key is VirtualKey.Add or (VirtualKey)187) ZoomIn(sender, e);
            else ZoomOut(sender, e);
            e.Handled = true;
            return;
        }
        string? action = ctrl ? key switch {
            VirtualKey.X => "Cut", VirtualKey.C => "Copy", VirtualKey.V => "Paste", VirtualKey.D => "Duplicate",
            VirtualKey.G => shift ? "Ungroup" : "Group", VirtualKey.R => "Resize",
            (VirtualKey)219 => shift ? "Send to back" : "Send backward",
            (VirtualKey)221 => shift ? "Bring to front" : "Bring forward", _ => null,
        } : key switch {
            VirtualKey.Delete => "Delete", VirtualKey.F2 => "Rename", _ => null,
        };
        if (action != null) { Execute(action); e.Handled = true; return; }
        if (ctrl || alt) return;
        switch (key) {
            case VirtualKey.C: CommentTool.IsChecked = true; break;
            case VirtualKey.P: PenTool.IsChecked = true; break;
            case VirtualKey.F: FrameTool.IsChecked = true; break;
            case VirtualKey.T: TextTool.IsChecked = true; break;
            case VirtualKey.V: SelectTool.IsChecked = true; break;
            case VirtualKey.Enter when Ancestor<Microsoft.UI.Xaml.Controls.Primitives.ButtonBase>(e.OriginalSource)
                    is { } button && button is not RadioButton: return;
            case VirtualKey.Enter when CommentTool.IsChecked == true:
                SelectTool.IsChecked = true;
                CommentOnSelection(sender, e);
                break;
            case VirtualKey.Enter when FrameTool.IsChecked == true || TextTool.IsChecked == true: Place(); break;
            case VirtualKey.Enter when Ancestor<ListView>(e.OriginalSource) == Layers ||
                                        e.OriginalSource is ReadingTarget: EditSelectedText(); break;
            case VirtualKey.Application:
            case VirtualKey.F10 when shift: ShowLayers(LayerButton); break;
            default: return;
        }
        e.Handled = true;
    }

    static MenuFlyoutItem MenuItem(string name, Action run, string? reason = null) {
        var item = new MenuFlyoutItem { Text = reason == null ? name : $"{name} — {reason}", IsEnabled = reason == null };
        AutomationProperties.SetAutomationId(item, "Action." + name.Replace(" ", ""));
        if (reason != null) AutomationProperties.SetHelpText(item, reason);
        item.Click += (_, _) => run();
        return item;
    }

    void LayerMenu(object sender, RightTappedRoutedEventArgs e) {
        if (document == null || InlinePanel.Visibility == Visibility.Visible) return;
        if (ReferenceEquals(sender, CanvasArea)) SelectAt(e.GetPosition(CanvasArea));
        else if (Ancestor<ListViewItem>(e.OriginalSource)?.Content is LayerRow row) Layers.SelectedItem = row;
        var target = (FrameworkElement)sender;
        ShowLayers(target, e.GetPosition(target));
        e.Handled = true;
    }

    void OpenLayerMenu(object sender, RoutedEventArgs e) => ShowLayers(LayerButton);

    static readonly string[] ClipboardActions = ["Cut", "Copy", "Paste", "Duplicate", "Delete"];
    static readonly string[] StructureActions = ["Rename", "Edit text", "Resize", "Group", "Ungroup",
        "Bring forward", "Send backward", "Bring to front", "Send to back", "Move into frame", "Move out"];

    void AddLayerCommands(MenuBarItem menu, string[] actions) {
        foreach (string action in actions) {
            var item = MenuItem(action, () => Execute(action));
            item.KeyboardAcceleratorTextOverride = action switch {
                "Cut" => "Ctrl+X", "Copy" => "Ctrl+C", "Paste" => "Ctrl+V", "Duplicate" => "Ctrl+D",
                "Delete" => "Del", "Rename" => "F2", "Resize" => "Ctrl+R",
                "Group" => "Ctrl+G", "Ungroup" => "Ctrl+Shift+G",
                "Bring forward" => "Ctrl+]", "Send backward" => "Ctrl+[",
                "Bring to front" => "Ctrl+Shift+]", "Send to back" => "Ctrl+Shift+[",
                _ => "",
            };
            item.Loaded += (_, _) => {
                var reason = Reason(action);
                item.IsEnabled = reason == null;
                AutomationProperties.SetHelpText(item, reason ?? "");
            };
            menu.Items.Add(item);
        }
    }

    void ShowLayers(FrameworkElement target, Windows.Foundation.Point? at = null) {
        var menu = new MenuFlyout();
        foreach (string action in ClipboardActions.Concat(StructureActions))
            menu.Items.Add(MenuItem(action, () => Execute(action), Reason(action)));
        if (at.HasValue) menu.ShowAt(target, at.Value);
        else menu.ShowAt(target);
    }

    string? Reason(string action) {
        if (document == null) return "Open a screen";
        if (action != "Paste" && !Editable) return "Select an editable layer";
        if (state != null && action is not ("Edit text" or "Copy")) return "Choose Default";
        if (breakpoint != null && action == "Resize") return "Use the width and height fields in the inspector";
        var source = document.Source(layerId);
        var siblings = source?.Parent?.AsArray();
        int index = siblings?.IndexOf(source) ?? -1;
        return action switch {
            "Edit text" when source?["type"]?.ToString() != "text" => "Select text",
            "Ungroup" when source?["type"]?.ToString() != "frame" => "Select a frame",
            "Bring forward" or "Bring to front" when index == siblings!.Count - 1 => "Already in front",
            "Send backward" or "Send to back" when index == 0 => "Already at back",
            "Move out" when Parent(source) == null => "Already at top level",
            "Move into frame" when !Destinations().Any() => "No other frame",
            "Paste" when !Clipboard.GetContent().Contains(StandardDataFormats.Text) => "Copy a layer first",
            _ => null,
        };
    }

    IEnumerable<Choice> Destinations() {
        var parent = Parent(document!.Source(layerId));
        return document.Frames(layerId).Where(n => n["id"]!.ToString() != parent)
            .Select(n => new Choice(n["id"]!.ToString(), $"{n["name"] ?? n["id"]} ({n["id"]})"));
    }

    void Execute(string action) => RunAction(async () => {
        if (Reason(action) is string why) { Status.Text = why; return; }
        var doc = document!;
        var screen = doc.Screen;
        var node = layerId;
        var source = doc.Source(node);
        var parent = Parent(source);
        var siblings = source?.Parent?.AsArray();
        int index = siblings?.IndexOf(source) ?? -1;
        switch (action) {
            case "Edit text": EditSelectedText(); return;
            case "Copy": case "Cut":
                var data = new DataPackage();
                data.SetText(source!.ToJsonString());
                Clipboard.SetContent(data);
                if (action == "Copy") { Status.Text = "Copied layer."; return; }
                goto case "Delete";
            case "Delete":
                await WriteAsync(new { cmd = "remove_node", screen, breakpoint, node }, parent);
                return;
            case "Paste": case "Duplicate":
                JsonNode? copy = source;
                int? insert = index + 1;
                if (action == "Paste") {
                    string text = await Clipboard.GetContent().GetTextAsync();
                    if (doc != document) return;
                    try { copy = JsonNode.Parse(text); } catch (JsonException) { copy = null; }
                    if (copy is not JsonObject || copy["type"] == null || copy["id"] == null)
                        throw new ArgumentException("Copy a Screens layer first.");
                    if (source?["type"]?.ToString() == "frame") { parent = node; insert = null; }
                    else if (source == null) insert = null;
                }
                await WriteAsync(new { cmd = "add_node", screen, breakpoint, node = copy, parent, index = insert, copy = true }, selectAdded: true);
                return;
            case "Rename":
                var name = new TextBox { Header = "Layer name", Text = source!["name"]?.ToString() ?? node };
                if (await ConfirmAsync(action, name, action) && doc == document) {
                    if (string.IsNullOrWhiteSpace(name.Text)) throw new ArgumentException("Enter a layer name.");
                    await WriteAsync(new { cmd = "set", screen, node, field = "name", value = name.Text.Trim() });
                }
                return;
            case "Resize":
                var rect = ((LayerRow)Layers.SelectedItem).Node["rect"]!;
                var w = new NumberBox { Header = "Width", Value = Number(rect, "w"), Minimum = 1 };
                var h = new NumberBox { Header = "Height", Value = Number(rect, "h"), Minimum = 1 };
                if (await ConfirmAsync(action, Panel(w, h), action) && doc == document)
                    await WriteAsync(new { cmd = "resize_node", screen, node, width = w.Value, height = h.Value });
                return;
            case "Group":
                var id = doc.Fresh("group");
                await WriteAsync(new { cmd = "group", screen, nodes = new[] { node }, id }, id);
                return;
            case "Ungroup":
                await WriteAsync(new { cmd = "ungroup", screen, node }, source!["children"]?.AsArray().FirstOrDefault()?["id"]?.ToString());
                return;
            case "Move into frame":
                var frames = new ComboBox { Header = "Destination", ItemsSource = Destinations().ToList(), SelectedIndex = 0 };
                if (await ConfirmAsync(action, frames, "Move") && doc == document && Selected(frames) is string destination)
                    await WriteAsync(new { cmd = "move_into", screen, breakpoint, node, parent = destination });
                return;
            case "Move out":
                await WriteAsync(new { cmd = "move_into", screen, breakpoint, node, parent = Parent(doc.Source(parent)) });
                return;
            default:
                int to = action switch {
                    "Bring forward" => index + 1, "Send backward" => index - 1,
                    "Bring to front" => siblings!.Count - 1, "Send to back" => 0,
                    _ => throw new ArgumentException(action),
                };
                await WriteAsync(new { cmd = "reorder_node", screen, breakpoint, node, index = to });
                return;
        }
    });
}
