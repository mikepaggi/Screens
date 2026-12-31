using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Screens.Models;
using Windows.Storage.Pickers;
using WinRT.Interop;

namespace Screens;

public partial class MainWindow {
    void NewScreen(object sender, RoutedEventArgs e) => RunAction(async () => {
        var current = core!;
        var templates = await Task.Run(() => current.Call("""{"cmd":"templates"}""")["templates"]!.AsArray());
        if (current != core) return;
        var name = new TextBox { Header = "Screen name" };
        var id = new TextBox { Header = "ID (letters, digits, hyphens and underscores)" };
        AutomationProperties.SetAutomationId(name, "ScreenName");
        AutomationProperties.SetAutomationId(id, "ScreenId");
        var template = new ComboBox { Header = "Template" };
        Choose(template, templates.Select(t => new Choice(t!["id"]!.ToString(), t["name"]!.ToString())), "blank");
        var problem = Note("");
        var panel = Panel(name, id, template, problem);
        while (await ConfirmAsync("New screen", panel, "Create")) {
            if (current != core) return;
            string key = id.Text.Trim();
            if (string.IsNullOrWhiteSpace(name.Text) || key.Length == 0 ||
                key.Any(c => !char.IsAsciiLetterOrDigit(c) && c != '-' && c != '_')) {
                problem.Text = "Enter a name and a valid ID.";
            } else if (screens.Any(row => row.Id.Equals(key, StringComparison.OrdinalIgnoreCase))) {
                problem.Text = "That ID is already in use.";
            } else {
                if (await WriteAsync(new { cmd = "new_screen", name = name.Text.Trim(), id = key, template = Selected(template) }) != null
                    && current == core) {
                    LayersTab.IsChecked = DesignTab.IsChecked = true;
                    SectionList.SelectedIndex = 0;
                    var created = screens.First(row => row.Id == key);
                    ScreenList.SelectedItem = created;
                    ScreenList.ScrollIntoView(created);
                    // The list has just been rebound. Focus the realized row so
                    // Enter after F doesn't activate a toolbar button instead.
                    ScreenList.UpdateLayout();
                    if (ScreenList.ContainerFromItem(created) is ListViewItem item)
                        item.Focus(FocusState.Keyboard);
                    else ScreenList.Focus(FocusState.Keyboard);
                }
                return;
            }
        }
    });

    void ConfigureMenus() {
        // The flyout is recreated when opened. Use the current selection and
        // breakpoint, including changes made by an outside edit.
        foreach (var item in new[] { NewScreenButton, CapturePagesButton, LibraryButton, AgentButton })
            item.Loaded += (_, _) => item.IsEnabled = core != null;
        foreach (var item in new[] { ExportPng, ExportSvg, ZoomInItem, ZoomOutItem, FitItem, ActualItem })
            item.Loaded += (_, _) => item.IsEnabled = document != null;
        ImportSvg.Loaded += (_, _) => ImportSvg.IsEnabled = document != null && BaseDesign;
        ExportLayer.Loaded += (_, _) => ExportLayer.IsEnabled = document != null && layerId != null;
        ImportSvg.Click += (_, _) => ImportFile();
        ExportPng.Click += (_, _) => ExportFile(".png");
        ExportSvg.Click += (_, _) => ExportFile(".svg");
        ExportLayer.Click += (_, _) => ExportFile(".svg", layerId);
        ZoomInItem.Click += (_, _) => Zoom(view.Zoom * 1.25, ZoomAnchor);
        ZoomOutItem.Click += (_, _) => Zoom(view.Zoom * 0.8, ZoomAnchor);
        AddLayerCommands(EditMenu, ClipboardActions);
        AddLayerCommands(LayerActions, StructureActions);
    }

    void ExportFile(string extension, string? node = null) => RunAction(async () => {
        var doc = document!;
        var current = core!;
        var picker = new FileSavePicker { SuggestedFileName = (node ?? doc.Screen).Replace('/', '-') };
        picker.FileTypeChoices.Add(extension == ".png" ? "PNG image" : "SVG image", new[] { extension });
        InitializeWithWindow.Initialize(picker, WindowNative.GetWindowHandle(this));
        var file = await picker.PickSaveFileAsync();
        if (file == null || doc != document) return;
        if (!file.FileType.Equals(extension, StringComparison.OrdinalIgnoreCase))
            throw new ArgumentException("Choose a file ending in " + extension);
        var request = System.Text.Json.JsonSerializer.Serialize(new {
            cmd = extension == ".png" ? "export_png" : "export_svg", screen = doc.Screen, node, breakpoint, state, modes, path = file.Path,
        });
        await Task.Run(() => current.Call(request));
        Status.Text = "Exported " + file.Path;
    });

    void ImportFile() => RunAction(async () => {
        var doc = document!;
        var picker = new FileOpenPicker();
        picker.FileTypeFilter.Add(".svg");
        InitializeWithWindow.Initialize(picker, WindowNative.GetWindowHandle(this));
        var file = await picker.PickSingleFileAsync();
        if (file == null || doc != document) return;
        var svg = await File.ReadAllTextAsync(file.Path);
        if (doc != document) return;
        var current = core!;
        var colors = await Task.Run(() => current.Call("""{"cmd":"tokens","field":"fill"}""")["tokens"]!.AsArray());
        if (doc != document) return;
        var color = colors.Where(c => c!["type"]?.ToString() == "color")
            .OrderByDescending(c => c!["path"]!.ToString().Contains("accent")).FirstOrDefault();
        string? ink = color == null ? null : "{" + color["path"] + "}";
        var id = doc.Fresh("icon");
        var reply = await WriteAsync(new { cmd = "import_svg", screen = doc.Screen, id, name = file.DisplayName,
            label = file.DisplayName, svg, ink, x = 24, y = 24 }, id);
        if (reply?["warnings"]?.AsArray() is { Count: > 0 } warnings)
            await ConfirmAsync("SVG import warnings", Note(string.Join("\n", warnings.Select(w => w?.ToString()))));
    });
}
