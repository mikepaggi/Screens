using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Screens.Models;
using Windows.System;

namespace Screens;

public partial class MainWindow {
    Choice[] shownWidths = [];
    string[] extraWidths = [];

    // Keep one selection for both the segments and the compact picker. Reuse
    // the buttons on a screen reload so keyboard focus stays on the same width.
    void UpdateBreakpointStrip() {
        var choices = Breakpoints.Items.Cast<Choice>().ToArray();
        LayoutBar.Visibility = Tools.Visibility = InOverview || InSystem || choices.Length == 0 ? Visibility.Collapsed : Visibility.Visible;
        if (!choices.SequenceEqual(shownWidths)) {
            shownWidths = choices;
            BreakpointStrip.Children.Clear();
            foreach (var choice in choices) {
                var name = choice.Id ?? "Base";
                var button = new RadioButton {
                    Style = (Style)CanvasPane.Resources["DrawingTool"],
                    GroupName = "Breakpoints", Content = name, Tag = choice,
                };
                AutomationProperties.SetAutomationId(button, "Width." + name);
                AutomationProperties.SetName(button, choice.Label);
                ToolTipService.SetToolTip(button, choice.Label + " pt");
                button.PreviewKeyDown += SegmentKey;
                button.Checked += (_, _) => {
                    if (Selected(Breakpoints) != choice.Id)
                        Breakpoints.SelectedItem = Breakpoints.Items.Cast<Choice>().FirstOrDefault(c => c.Id == choice.Id);
                };
                BreakpointStrip.Children.Add(button);
            }
        }
        foreach (var button in BreakpointStrip.Children.OfType<RadioButton>())
            button.IsChecked = ((Choice)button.Tag).Id == breakpoint;
        var current = Breakpoints.SelectedItem as Choice;
        var description = current == null ? "Breakpoint" : $"Breakpoint, {current.Label} pt";
        ToolTipService.SetToolTip(Breakpoints, description);
        AutomationProperties.SetName(Breakpoints, description);
        extraWidths = availableWidths.Where(name => !choices.Any(c => c.Id == name)).ToArray();
        AddWidthButton.Visibility = choices.Length > 0 && extraWidths.Length > 0 ? Visibility.Visible : Visibility.Collapsed;
        AddWidthButton.IsEnabled = BaseDesign;
        ToolTipService.SetToolTip(AddWidthButton, BaseDesign ? "Add breakpoint" : "Choose Base and Default to add a breakpoint");
        ShowWidths.Visibility = RemoveWidth.Visibility = choices.Length > 1 ? Visibility.Visible : Visibility.Collapsed;
        if (choices.Length <= 1) ShowWidths.IsChecked = false;
        RemoveWidth.IsEnabled = breakpoint != null && state == null;
        UpdatePlatforms();
        ArrangeBars();
    }

    void ToggleWidths(object sender, RoutedEventArgs e) {
        comparePlatforms = false;
        ResetView();
        LoadDesign();
    }

    void RemoveBreakpoint(object sender, RoutedEventArgs e) => RunAction(async () => {
        if (document == null || breakpoint == null || state != null) return;
        var screen = document.Screen;
        var name = breakpoint;
        if (await ConfirmAsync($"Remove {name} from {screen}?",
            Note("This deletes this width’s overrides, including visibility and sibling order. Wider layouts inherit from the next narrower design unless they have their own overrides. Shared layers, other screens and the design system stay intact. You can undo this."), "Remove"))
            await WriteAsync(new { cmd = "remove_breakpoint", screen, name });
    });

    void SegmentKey(object sender, KeyRoutedEventArgs e) {
        if (e.Key is not (VirtualKey.Left or VirtualKey.Right)) return;
        var buttons = ((RadioButton)sender).GroupName == "Platforms" ? PlatformChoices.Children : BreakpointStrip.Children;
        int index = buttons.IndexOf((RadioButton)sender) + (e.Key == VirtualKey.Right ? 1 : -1);
        if (index >= 0 && index < buttons.Count) {
            var next = (RadioButton)buttons[index];
            next.Focus(FocusState.Keyboard);
            next.IsChecked = true;
        }
        e.Handled = true;
    }

    void ChooseNewBreakpoint(object sender, RoutedEventArgs e) {
        if (document == null || !BaseDesign) return;
        var screen = document.Screen;
        var menu = new MenuFlyout();
        foreach (var name in extraWidths)
            menu.Items.Add(MenuItem("Add " + name, () => {
                if (document?.Screen == screen && BaseDesign && extraWidths.Contains(name))
                    RunAction(() => WriteAsync(new { cmd = "add_breakpoint", screen, name }));
            }));
        menu.ShowAt(AddWidthButton);
    }

    void ArrangeCanvasBars(object sender, SizeChangedEventArgs e) => ArrangeBars();

    void ArrangeBars() {
        double width = CanvasPane.ActualWidth;
        if (width <= 0) return;
        var unbounded = new Windows.Foundation.Size(double.PositiveInfinity, double.PositiveInfinity);
        ArrangePlatforms(width, unbounded);
        double segments = 0;
        foreach (var button in BreakpointStrip.Children) {
            button.Measure(unbounded);
            segments += button.DesiredSize.Width + BreakpointStrip.Spacing;
        }
        // Leave space for the state, design system and optional add button.
        double reserved = 184 + (shownWidths.Length > 1 ? 82 : 0) + (AddWidthButton.Visibility == Visibility.Visible ? 34 : 0);
        bool wrapPreview = width < reserved + 328;
        Grid.SetRow(PreviewStrip, wrapPreview ? 1 : 0);
        Grid.SetColumn(PreviewStrip, wrapPreview ? 0 : 2);
        Grid.SetColumnSpan(PreviewStrip, wrapPreview ? 2 : 1);
        PreviewStrip.Margin = new Thickness(0, wrapPreview ? 4 : 0, 0, 0);
        reserved += wrapPreview ? 8 : 213;
        bool direct = segments > 0 && segments + reserved <= width;
        var focused = FocusManager.GetFocusedElement(Content.XamlRoot);
        bool wasSegment = focused is RadioButton { GroupName: "Breakpoints" };
        BreakpointStrip.Visibility = direct ? Visibility.Visible : Visibility.Collapsed;
        Breakpoints.Visibility = direct ? Visibility.Collapsed : Visibility.Visible;
        Breakpoints.Width = Math.Clamp(width - reserved - 8, 72, 110);
        if (!direct && wasSegment) Breakpoints.Focus(FocusState.Keyboard);
        if (direct && ReferenceEquals(focused, Breakpoints))
            BreakpointStrip.Children.OfType<RadioButton>().FirstOrDefault(b => b.IsChecked == true)?.Focus(FocusState.Keyboard);

        // Center the tools until zoom needs the space. On very small canvases
        // put zoom on a separate row instead of clipping either group.
        ToolStrip.Measure(unbounded);
        ZoomStrip.Measure(unbounded);
        double available = width - Tools.Margin.Left - Tools.Margin.Right;
        double tools = ToolStrip.DesiredSize.Width;
        double zoom = ZoomStrip.DesiredSize.Width + 8;
        bool stacked = tools + zoom > available;
        Grid.SetRow(ZoomStrip, stacked ? 0 : 1);
        ToolStrip.Margin = new Thickness(0, stacked ? 6 : 0, 0, 0);
        ToolStrip.HorizontalAlignment = stacked || tools + 2 * zoom <= available
            ? HorizontalAlignment.Center : HorizontalAlignment.Left;
    }

    void CommentOnSelection(object sender, RoutedEventArgs e) {
        if (document is { } doc) RunAction(() => AddComment(doc.Screen, layerId));
    }

    void ZoomIn(object sender, RoutedEventArgs e) => Zoom(view.Zoom * 1.25, ZoomAnchor);
    void ZoomOut(object sender, RoutedEventArgs e) => Zoom(view.Zoom * 0.8, ZoomAnchor);

    void ChooseZoom(object sender, RoutedEventArgs e) {
        var menu = new MenuFlyout();
        menu.Items.Add(MenuItem("Zoom to fit", () => FitCanvas(sender, e)));
        menu.Items.Add(new MenuFlyoutSeparator());
        foreach (int percent in new[] { 50, 100, 200, 400 }) {
            var item = MenuItem($"{percent}%", () => Zoom(percent / 100.0, ZoomAnchor));
            AutomationProperties.SetAutomationId(item, $"Zoom.{percent}");
            menu.Items.Add(item);
        }
        menu.ShowAt(ZoomLabel);
    }
}
