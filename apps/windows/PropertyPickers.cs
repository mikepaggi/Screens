using System.Globalization;
using System.Runtime.InteropServices;
using System.Text.Json;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Screens.Models;
using Windows.UI;

namespace Screens;

public partial class MainWindow {
    static Color? SwatchColor(string text) {
        if (!text.StartsWith('#')) return null;
        var hex = text[1..];
        if (hex.Length is 3 or 4) hex = string.Concat(hex.Select(c => new string(c, 2)));
        if (hex.Length == 6) hex += "ff";
        if (hex.Length != 8 || !uint.TryParse(hex, NumberStyles.HexNumber, null, out uint rgba)) return null;
        return Color.FromArgb((byte)rgba, (byte)(rgba >> 24), (byte)(rgba >> 16), (byte)(rgba >> 8));
    }

    void PropertyPickers(StackPanel panel, string field, TextBox input, Core current, Action<string> report) {
        ComboBox Menu(string key, string title) {
            var box = new ComboBox { PlaceholderText = title, HorizontalAlignment = HorizontalAlignment.Stretch,
                FontSize = inspectorSize };
            AutomationProperties.SetAutomationId(box, key);
            AutomationProperties.SetName(box, title);
            panel.Children.Add(box);
            return box;
        }
        if (field == "style.fontFamily") {
            var fonts = Menu("FontPicker", "Installed fonts");
            fonts.ItemsSource = InstalledFonts();
            fonts.SelectionChanged += (_, _) => {
                if (fonts.SelectedItem is string name) input.Text = name;
            };
            return;
        }
        if (!(field is "width" or "height" or "src" or "style.lineHeight" or "fill" or "stroke" or "strokeWidth"
            or "radius" or "style.color" or "style.fontSize" or "layout.gap" or "layout.padding"
            || field.StartsWith("layout.padding."))) return;
        var tokens = current.Call(JsonSerializer.Serialize(new { cmd = "tokens", field, modes }))["tokens"]!.AsArray();
        var colorField = field is "fill" or "stroke" or "style.color";
        var colors = new Dictionary<string, Color>();
        if (tokens.Count > 0) {
            var menu = Menu("CompatibleTokens", "Design token");
            foreach (var token in tokens) {
                var reference = "{" + token!["path"] + "}";
                var title = $"{token["path"]} · {DesignSystem.Value(token)} · {DesignSystem.Source(token)}";
                var item = new ComboBoxItem { Tag = reference, Content = title };
                AutomationProperties.SetName(item, title);
                if (colorField && SwatchColor(DesignSystem.Value(token)) is Color color) {
                    colors[reference] = color;
                    var swatch = new StackPanel { Orientation = Orientation.Horizontal, Spacing = 8 };
                    swatch.Children.Add(new Border { Width = 18, Height = 18, CornerRadius = new CornerRadius(4),
                        Background = new SolidColorBrush(color), BorderBrush = menu.Foreground, BorderThickness = new Thickness(1) });
                    swatch.Children.Add(new TextBlock { Text = title });
                    item.Content = swatch;
                }
                menu.Items.Add(item);
            }
            menu.SelectionChanged += (_, _) => {
                if (menu.SelectedItem is ComboBoxItem { Tag: string reference }) input.Text = reference;
            };
            input.TextChanged += (_, _) => {
                if (menu.SelectedItem is ComboBoxItem item && input.Text != (string)item.Tag) menu.SelectedIndex = -1;
            };
        }
        if (colorField) {
            var picker = new ColorPicker { IsAlphaEnabled = true, IsHexInputVisible = false };
            AutomationProperties.SetName(picker, "Custom color");
            var flyout = new Flyout();
            var content = Panel(picker);
            ActionRow(content, "UseColor", "Use color", () => {
                var c = picker.Color;
                input.Text = $"#{c.R:x2}{c.G:x2}{c.B:x2}" + (c.A == 255 ? "" : $"{c.A:x2}");
                flyout.Hide();
            });
            flyout.Content = new ScrollViewer { Content = content, MaxHeight = 460 };
            flyout.Opening += (_, _) => picker.Color = SwatchColor(input.Text) ?? colors.GetValueOrDefault(input.Text, Microsoft.UI.Colors.Black);
            ActionRow(panel, "ColorPicker", "Choose color…", () => { }).Flyout = flyout;
        }
        if (strictTokens) panel.Children.Add(Note("Project rules can require tokens. Preview to check this value."));
        if (field.StartsWith("layout.")) ActionRow(panel, "SnapToken", "Snap to nearest spacing token", () => {
            try {
                if (InspectorScope.Parse(field, input.Text) is not double points) { report("Enter a number of points first."); return; }
                var snap = InspectorScope.Snap(current, field, points, true, modes);
                if (snap.Value is string reference) input.Text = reference;
                else report("No nearby spacing token.");
            } catch (Exception error) { report(error.Message); }
        });
    }

    // EnumFontFamiliesW returns one LOGFONTW per family. Skip vertical aliases.
    delegate int FontCallback(IntPtr font, IntPtr metric, uint type, IntPtr data);
    [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr window);
    [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr window, IntPtr dc);
    [DllImport("gdi32.dll")] static extern int EnumFontFamiliesW(IntPtr dc, IntPtr family, FontCallback callback, IntPtr data);

    static string[] InstalledFonts() {
        var names = new SortedSet<string>(StringComparer.CurrentCultureIgnoreCase);
        var dc = GetDC(IntPtr.Zero);
        if (dc == IntPtr.Zero) return [];
        try {
            EnumFontFamiliesW(dc, IntPtr.Zero, (font, _, _, _) => {
                // lfFaceName follows five LONGs and eight BYTEs.
                var name = Marshal.PtrToStringUni(font + 28);
                if (!string.IsNullOrEmpty(name) && !name.StartsWith('@')) names.Add(name);
                return 1;
            }, IntPtr.Zero);
        } finally { ReleaseDC(IntPtr.Zero, dc); }
        return names.ToArray();
    }
}
