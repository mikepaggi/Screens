using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Automation.Peers;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Screens.Models;
using Windows.System;

namespace Screens;

// Empty controls give WinUI real focus targets and DPI-aware UIA bounds.
// They never simulate the controls in the design or paint over the bitmap.
sealed partial class ReadingTarget : Control {
    public ReadingEntry Entry { get; }

    public ReadingTarget(ReadingEntry entry) {
        Entry = entry;
        IsTabStop = true;
        UseSystemFocusVisuals = true;
        AllowFocusOnInteraction = false;
        AutomationProperties.SetAutomationId(this, "Canvas." + entry.Id);
        AutomationProperties.SetName(this, entry.Name);
        AutomationProperties.SetHelpText(this, entry.Help);
        AutomationProperties.SetItemStatus(this, entry.Status);
        if (entry.Level is >= 1 and <= 9)
            AutomationProperties.SetHeadingLevel(this, (AutomationHeadingLevel)entry.Level);
        if (entry.Language is string language && Windows.Globalization.Language.IsWellFormed(language))
            Language = language;
    }

    protected override AutomationPeer OnCreateAutomationPeer() => new ReadingPeer(this);
}

sealed partial class ReadingPeer(ReadingTarget target) : FrameworkElementAutomationPeer(target) {
    protected override string GetClassNameCore() => "CanvasEntry";
    protected override string GetLocalizedControlTypeCore() => target.Entry.Role switch {
        "textfield" => "text field", "listitem" => "list item", "radio" => "radio button",
        var role => role,
    };
    protected override AutomationControlType GetAutomationControlTypeCore() => target.Entry.Role switch {
        "button" => AutomationControlType.Button,
        "link" => AutomationControlType.Hyperlink,
        "heading" or "text" => AutomationControlType.Text,
        "image" => AutomationControlType.Image,
        "textfield" => AutomationControlType.Edit,
        "checkbox" or "switch" => AutomationControlType.CheckBox,
        "radio" => AutomationControlType.RadioButton,
        "slider" => AutomationControlType.Slider,
        "tab" => AutomationControlType.TabItem,
        "list" => AutomationControlType.List,
        "listitem" => AutomationControlType.ListItem,
        _ => AutomationControlType.Group,
    };
}

public partial class MainWindow {
    // F6 skips the controls within a pane. Leave ordinary Tab and Shift+Tab to WinUI.
    void PaneKey(object sender, KeyRoutedEventArgs e) {
        if (e.Key != VirtualKey.F6 || (design is null && !InSystem)) return;
        var shift = Microsoft.UI.Input.InputKeyboardSource.GetKeyStateForCurrentThread(VirtualKey.Shift);
        int step = shift.HasFlag(Windows.UI.Core.CoreVirtualKeyStates.Down) ? -1 : 1;
        UIElement[] panes = InSystem ? [Toolbar, Sidebar, SystemPage, Inspector] :
            InOverview ? [Toolbar, Sidebar, OverviewPane, Inspector] : [Toolbar, Sidebar, LayoutBar, ReadingOrder, Inspector];
        for (var node = e.OriginalSource as DependencyObject; node != null; node = VisualTreeHelper.GetParent(node)) {
            // The tools below the canvas share a pane with the view controls above it.
            int index = Array.IndexOf(panes, node == Tools || node == PlatformScroll ? LayoutBar : node);
            if (index < 0) continue;
            for (int i = 1; i < panes.Length; i++) {
                var pane = panes[(index + step * i + panes.Length) % panes.Length];
                if (pane.Visibility != Visibility.Visible ||
                    (CanvasPane.Visibility == Visibility.Collapsed && (pane == LayoutBar || pane == ReadingOrder))) continue;
                var first = pane == ReadingOrder
                    ? ReadingOrder.Children.Cast<ReadingTarget>().FirstOrDefault(t => t.Entry.Layer == Layers.SelectedItem)
                    : null;
                var next = first ?? FocusManager.FindFirstFocusableElement(pane);
                if (next is UIElement element && element.Focus(FocusState.Keyboard)) {
                    e.Handled = true;
                    return;
                }
            }
            return;
        }
    }

    static void AnnounceChanges(TextBlock label) {
        label.RegisterPropertyChangedCallback(TextBlock.TextProperty, (sender, _) => {
            if (sender is TextBlock { Text.Length: > 0 } text && AutomationPeer.ListenerExists(AutomationEvents.LiveRegionChanged))
                FrameworkElementAutomationPeer.CreatePeerForElement(text)?.RaiseAutomationEvent(AutomationEvents.LiveRegionChanged);
        });
    }

    void SetReadingOrder(IEnumerable<ReadingEntry> entries) {
        foreach (var entry in entries) {
            var target = new ReadingTarget(entry) {
                Template = (ControlTemplate)ReadingOrder.Resources["TargetTemplate"],
            };
            target.GotFocus += (_, _) => {
                Layers.SelectedItem = entry.Layer;
                Layers.ScrollIntoView(entry.Layer);
            };
            ReadingOrder.Children.Add(target);
        }
    }

    void PositionReadingOrder() {
        ReadingOrder.Clip = new RectangleGeometry {
            Rect = new Windows.Foundation.Rect(0, 0, CanvasArea.ActualWidth, CanvasArea.ActualHeight),
        };
        foreach (ReadingTarget target in ReadingOrder.Children) {
            var rect = target.Entry.Bounds();
            var at = view.CanvasPoint(rect.X, rect.Y);
            Canvas.SetLeft(target, at.X);
            Canvas.SetTop(target, at.Y);
            target.Width = Math.Max(2, rect.Width * view.Zoom);
            target.Height = Math.Max(2, rect.Height * view.Zoom);
        }
    }

    void ReadingKey(object sender, KeyRoutedEventArgs e) {
        if (e.OriginalSource is not ReadingTarget target) return;
        var items = ReadingOrder.Children;
        int index = items.IndexOf(target);
        switch (e.Key) {
            case VirtualKey.Home: index = 0; break;
            case VirtualKey.End: index = items.Count - 1; break;
            case VirtualKey.Left: case VirtualKey.Up: index--; break;
            case VirtualKey.Right: case VirtualKey.Down: index++; break;
            case VirtualKey.Escape:
                LayersTab.IsChecked = true;
                e.Handled = Layers.Focus(FocusState.Keyboard);
                return;
            default: return;
        }
        e.Handled = true;
        if (index >= 0 && index < items.Count) items[index].Focus(FocusState.Keyboard);
    }
}
