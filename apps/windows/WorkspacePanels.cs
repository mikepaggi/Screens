using System.Text.Json.Nodes;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Screens.Models;

namespace Screens;

public sealed record LibraryEntry(string Key, string Name, string Detail, bool Component) {
    // Only display a swatch for a solid RGB value already resolved by Rust.
    public SolidColorBrush? Swatch { get; } = !Component && Detail.Length == 7 && Detail[0] == '#' &&
        uint.TryParse(Detail.AsSpan(1), System.Globalization.NumberStyles.HexNumber, null, out var rgb)
        ? new SolidColorBrush(Windows.UI.Color.FromArgb(255, (byte)(rgb >> 16), (byte)(rgb >> 8), (byte)rgb)) : null;
    public Visibility SwatchVisibility => Swatch == null ? Visibility.Collapsed : Visibility.Visible;
    public string Glyph => Swatch != null ? "" : Component ? "\uE8C8" : "\uE81E";
    public override string ToString() => $"{Name}, {Detail}";
}

public partial class MainWindow {
    List<LibraryEntry> libraryItems = [];
    int libraryRevision;

    void ConfigurePanels() {
        // The size picker appears before the reading order in XAML.
        // Subscribe only after all three inspector pages are initialized.
        InspectorText.SelectionChanged += ChangeInspectorText;
        LayersTab.Checked += SidebarChanged;
        LibraryTab.Checked += SidebarChanged;
        DesignTab.Checked += InspectorChanged;
        AccessibilityTab.Checked += InspectorChanged;
        ChecksTab.Checked += InspectorChanged;
        AnnounceChanges(LibrarySummary);
        AnnounceChanges(SystemTitle);
    }

    void SidebarChanged(object sender, RoutedEventArgs e) {
        bool library = ReferenceEquals(sender, LibraryTab);
        LayerPanel.Visibility = library ? Visibility.Collapsed : Visibility.Visible;
        LibraryPanel.Visibility = library ? Visibility.Visible : Visibility.Collapsed;
        if (library) RefreshLibrary();
    }

    void InspectorChanged(object sender, RoutedEventArgs e) {
        closeProperty?.Invoke();
        DesignPanel.Visibility = ReferenceEquals(sender, DesignTab) ? Visibility.Visible : Visibility.Collapsed;
        AccessibilityPanel.Visibility = ReferenceEquals(sender, AccessibilityTab) ? Visibility.Visible : Visibility.Collapsed;
        ChecksPanel.Visibility = ReferenceEquals(sender, ChecksTab) ? Visibility.Visible : Visibility.Collapsed;
        InspectorScroll.ChangeView(null, 0, null, true);
    }

    // Fetch the active mode's token values only while browsing the library.
    // A new project, preview or outside change supersedes an older request.
    async void RefreshLibrary() {
        int pending = ++libraryRevision;
        var current = core;
        libraryItems.Clear();
        LibraryEntries.ItemsSource = null;
        LibrarySystem.IsEnabled = current != null;
        if (current == null) {
            LibrarySummary.Text = "Open a project to see its library.";
            return;
        }
        LibrarySummary.Text = "Loading library…";
        try {
            var reply = await CallAsync(current, new { cmd = "tokens", modes });
            if (closed || pending != libraryRevision || current != core) return;
            foreach (var component in components.OfType<JsonObject>()) {
                var key = component["id"]!.ToString();
                libraryItems.Add(new(key, component["name"]?.ToString() ?? key, "Component · " + DesignSystem.Source(component), true));
            }
            foreach (var token in reply["tokens"]!.AsArray().OfType<JsonObject>()) {
                var path = token["path"]!.ToString();
                libraryItems.Add(new(path, path, DesignSystem.Value(token), false));
            }
            ShowLibraryEntries();
        } catch (Exception error) {
            if (!closed && current == core && pending == libraryRevision) LibrarySummary.Text = error.Message;
        }
    }

    void FilterLibrary(object sender, TextChangedEventArgs e) {
        if (libraryItems.Count > 0) ShowLibraryEntries();
    }

    void ShowLibraryEntries() {
        var query = LibrarySearch.Text.Trim();
        var matches = libraryItems.Where(item => item.Name.Contains(query, StringComparison.OrdinalIgnoreCase)
            || item.Key.Contains(query, StringComparison.OrdinalIgnoreCase)
            || item.Detail.Contains(query, StringComparison.OrdinalIgnoreCase)).ToList();
        int count = matches.Count(item => item.Component);
        LibrarySummary.Text = matches.Count == 0 ? "No components or tokens found."
            : $"Components ({count}) · Tokens ({matches.Count - count})";
        LibraryEntries.ItemsSource = matches;
    }

    void OpenLibraryEntry(object sender, ItemClickEventArgs e) {
        if (e.ClickedItem is LibraryEntry item)
            RunAction(() => item.Component ? ComponentDetails(item.Key) : TokenDetails(item.Key));
    }
}
