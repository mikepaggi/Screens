using System.IO;
using System.Text.Json.Nodes;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Screens.Models;

namespace Screens;

public partial class MainWindow {
    WindowPreferences windowPreferences = WindowPreferences.Load();
    JsonNode? projectCanvas;
    bool DarkCanvas => CanvasPane.ActualTheme == ElementTheme.Dark;

    // The core resolves the dark-to-light fallback and normalizes CSS to sRGB.
    uint lightCanvas, darkCanvas;
    uint CanvasColor => DarkCanvas ? darkCanvas : lightCanvas;

    void UpdateCanvasColors(JsonNode? canvas) {
        projectCanvas = canvas;
        lightCanvas = ReadColor("light");
        darkCanvas = ReadColor("dark");

        uint ReadColor(string key) {
            var hex = canvas?[key]?["hex"]?.ToString();
            if (hex == null || SwatchColor(hex) is not { } color) return 0;
            return (uint)color.R << 24 | (uint)color.G << 16 | (uint)color.B << 8 | color.A;
        }
    }

    void SaveWindowPreferences(WindowPreferences next) {
        windowPreferences = next;
        try { next.Save(); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) {
            Status.Text = $"Couldn’t save settings on this PC. {e.Message}";
        }
    }

    void RefreshAppearance() {
        if (closed || core == null) return;
        RequestCanvasDraw();
        if (windowPreferences.FollowAppearance && !busy)
            RunAction(async () => await ShowProjectAsync(), keepProperty: true);
    }

    static CheckBox Setting(string key, string label, bool value) {
        var box = new CheckBox { Content = label, IsChecked = value };
        AutomationProperties.SetAutomationId(box, key);
        return box;
    }

    void OpenSettings(object sender, RoutedEventArgs e) => RunAction(async () => {
        var reopen = Setting("ReopenLast", "Reopen the last project at startup", windowPreferences.Reopen);
        var appearance = Picker("AppearanceChoice", "Canvas appearance",
            [new("0", "Windows default"), new("1", "Light"), new("2", "Dark")],
            windowPreferences.Appearance.ToString());
        var follow = Setting("FollowAppearance", "Preview light and dark modes with the canvas", windowPreferences.FollowAppearance);
        var panel = Panel(Note("On this PC"), reopen, appearance, follow);
        var current = core;
        var originalLight = projectCanvas?["light"]?["css"]?.ToString();
        var originalDark = projectCanvas?["darkIsOwn"]?.GetValue<bool>() == true
            ? projectCanvas["dark"]?["css"]?.ToString() : null;
        var light = Entry("CanvasLight", "Light background", originalLight);
        var dark = Entry("CanvasDark", "Dark background", originalDark);
        light.PlaceholderText = "Default";
        dark.PlaceholderText = "Use light background";
        var strict = Setting("RequireTokens", "Require design tokens for colors and sizes", strictTokens);
        if (current != null) {
            var shared = Note("Shared with this project");
            shared.Margin = new Thickness(0, 8, 0, 0);
            panel.Children.Add(shared);
            panel.Children.Add(strict);
            var colors = new Grid { ColumnSpacing = 12 };
            colors.ColumnDefinitions.Add(new());
            colors.ColumnDefinitions.Add(new());
            Grid.SetColumn(dark, 1);
            colors.Children.Add(light);
            colors.Children.Add(dark);
            panel.Children.Add(colors);
            panel.Children.Add(Note("Enter CSS colors such as #242424. Clear a field to reset it."));
        }
        var error = Note("");
        AutomationProperties.SetAutomationId(error, "SettingsError");
        error.Visibility = Visibility.Collapsed;
        panel.Children.Insert(0, error);
        static string? ValueOrNull(TextBox field) => field.Text.Trim() is { Length: > 0 } value ? value : null;
        while (await ConfirmAsync("Settings", panel, "Save")) {
            if (current != core) return;
            string? lightColor = ValueOrNull(light), darkColor = ValueOrNull(dark);
            if (current != null && (lightColor != originalLight || darkColor != originalDark || strict.IsChecked != strictTokens)) {
                try {
                    if (await WriteAsync(new { cmd = "set_project_settings", strictTokens = strict.IsChecked,
                        light = lightColor, dark = darkColor }) == null) return;
                } catch (CoreException ex) {
                    error.Text = ex.Message;
                    error.Visibility = Visibility.Visible;
                    continue;
                }
            }
            bool remember = reopen.IsChecked == true;
            SaveWindowPreferences(new(remember, remember && current != null ? Path.GetFullPath(current.Root) : null,
                appearance.SelectedIndex, follow.IsChecked == true));
            CanvasTheme.SelectedIndex = windowPreferences.Appearance;
            if (current != null) await ShowProjectAsync();
            return;
        }
    });
}
