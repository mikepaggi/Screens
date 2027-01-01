using System.Security.Cryptography;
using System.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Screens.Models;
using Windows.System;

namespace Screens;

public partial class MainWindow {
    PlatformRows platformRows = new([], true);
    PlatformPreferences preferences = new();
    string preferencePath = "";
    bool comparePlatforms, updatingPlatforms;
    Choice[] platformChoices = [];

    void LoadPlatformPreferences(string path) {
        var project = Path.TrimEndingDirectorySeparator(Path.GetFullPath(path)).ToUpperInvariant();
        var key = Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(project)));
        var root = Environment.GetEnvironmentVariable("SCREENS_STATE_DIR");
        if (string.IsNullOrEmpty(root))
            root = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Screens");
        preferencePath = Path.Combine(root, "Platforms", key + ".json");
        preferences = PlatformPreferences.Load(preferencePath);
    }

    void SavePreferences() {
        try { preferences.Save(preferencePath); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) {
            Status.Text = $"Couldn’t save platform preferences. {e.Message}";
        }
    }

    void ToggleGrouping(object sender, RoutedEventArgs e) {
        preferences.Combine = CombineMenu.IsChecked;
        SavePreferences();
        platformRows = new(screens, preferences.Combine);
        ShowScreens();
        if (SectionToggle.IsChecked == true) PopulateSections();
    }

    void ToggleStrip(object sender, RoutedEventArgs e) {
        preferences.Strip = !preferences.Strip;
        SavePreferences();
        UpdatePlatforms();
        if (core != null && design != null) RefreshThumbnails(revision, core);
    }

    void ToggleComparison(object sender, RoutedEventArgs e) => ChoosePlatform(comparePlatforms ? CurrentScreen?.Id : null);

    void ChoosePlatform(string? id) {
        if (updatingPlatforms || CurrentScreen == null || InOverview || InSystem) return;
        if (id != null && id != CurrentScreen.Id) {
            comparePlatforms = false;
            SwitchPlatform(id);
            return;
        }
        if (comparePlatforms == (id == null)) return;
        comparePlatforms = id == null;
        ShowWidths.IsChecked = false;
        binding = true;
        Breakpoints.SelectedIndex = 0;
        breakpoint = null;
        binding = false;
        ResetView();
        LoadDesign();
    }

    void PickPlatform(object sender, SelectionChangedEventArgs e) {
        if (PlatformPicker.SelectedItem is Choice item) ChoosePlatform(item.Id);
    }

    void ShowScreensFor(string id) {
        binding = true;
        if (!ScreenList.Items.Cast<SidebarEntry>().Any(entry => platformRows.Members(entry.Screen).Any(s => s.Id == id)))
            SectionList.SelectedIndex = 0;
        BindScreens(id);
        binding = false;
        ShowScreen(true, switching: true);
    }

    // Strip, frame and step commands keep a comparison in place, including its pan and zoom.
    void SwitchPlatform(string id) {
        if (id == CurrentScreen?.Id || !platformRows.Versions(CurrentScreen).Any(s => s.Id == id)) return;
        bool focus = ScreenListFocused;
        ShowScreensFor(id);
        if (focus) FocusScreen();
        if (SectionToggle.IsChecked == true) PopulateSections();
    }

    void StepPlatform(object sender, RoutedEventArgs e) {
        var versions = platformRows.Versions(CurrentScreen);
        int next = Array.IndexOf(versions, CurrentScreen) + (ReferenceEquals(sender, PreviousPlatform) ? -1 : 1);
        if (next >= 0 && next < versions.Length) SwitchPlatform(versions[next].Id);
    }

    bool PlatformKey(VirtualKey key, bool alt) {
        if (platformChoices.Length == 0) return false;
        if (alt && key == VirtualKey.P) ToggleComparison(AllPlatforms, new());
        else if (!alt && key is VirtualKey.PageUp or VirtualKey.PageDown)
            StepPlatform(key == VirtualKey.PageUp ? PreviousPlatform : NextPlatform, new());
        else return false;
        return true;
    }

    void UpdatePlatforms() {
        var screen = CurrentScreen;
        var versions = platformRows.Versions(screen);
        if (versions.Length > 0 && screen?.View is string view && screen.Platform is string platform &&
            preferences.Last.GetValueOrDefault(view) != platform) {
            preferences.Last[view] = platform;
            SavePreferences();
        }
        bool show = versions.Length > 0 && !InOverview && !InSystem;
        PlatformBar.Visibility = PreviousPlatform.Visibility = NextPlatform.Visibility = AllPlatforms.Visibility =
            StripMenu.Visibility = show ? Visibility.Visible : Visibility.Collapsed;
        CombineMenu.Visibility = screens.Any(s => platformRows.Versions(s).Length > 0) ? Visibility.Visible : Visibility.Collapsed;
        CombineMenu.IsChecked = preferences.Combine;
        StripToggle.IsChecked = StripMenu.IsChecked = preferences.Strip;
        PlatformScroll.Visibility = show && preferences.Strip ? Visibility.Visible : Visibility.Collapsed;
        int at = Array.IndexOf(versions, screen);
        PreviousPlatform.IsEnabled = at > 0;
        NextPlatform.IsEnabled = at + 1 < versions.Length;
        AllPlatforms.IsChecked = comparePlatforms;
        Choice[] choices = versions.Length == 0 ? [] :
            [.. versions.Select(v => new Choice(v.Id, v.PlatformName)), new(null, "All platforms")];
        updatingPlatforms = true;
        if (!platformChoices.SequenceEqual(choices)) {
            platformChoices = choices;
            PlatformChoices.Children.Clear();
            PlatformStrip.Children.Clear();
            PlatformPicker.ItemsSource = choices;
            foreach (var choice in choices) {
                var button = new RadioButton { GroupName = "Platforms", Content = choice.Label, Tag = choice,
                    Style = (Style)CanvasPane.Resources["DrawingTool"] };
                AutomationProperties.SetAutomationId(button, "Platform." + (choice.Id ?? "All"));
                button.Checked += (_, _) => ChoosePlatform(choice.Id);
                button.PreviewKeyDown += SegmentKey;
                PlatformChoices.Children.Add(button);
                if (choice.Id == null) continue;
                var panel = new StackPanel { Spacing = 3 };
                panel.Children.Add(new TextBlock { Text = choice.Label });
                panel.Children.Add(new Image());
                var tile = new Button { Content = panel };
                AutomationProperties.SetAutomationId(tile, "Thumbnail." + choice.Id);
                tile.Click += (_, _) => SwitchPlatform(choice.Id);
                PlatformStrip.Children.Add(tile);
            }
        }
        PlatformPicker.SelectedIndex = comparePlatforms ? versions.Length : at;
        AutomationProperties.SetName(PlatformPicker, comparePlatforms ? $"All platforms, editing {screen?.PlatformName}" : "Platform");
        foreach (var button in PlatformChoices.Children.OfType<RadioButton>()) {
            var choice = (Choice)button.Tag;
            button.IsChecked = choice.Id == (comparePlatforms ? null : screen?.Id);
            AutomationProperties.SetName(button, choice.Label + (choice.Id == screen?.Id ? ", editing" : ""));
        }
        updatingPlatforms = false;
        AutomationProperties.SetName(CanvasArea, show ? (comparePlatforms ? "All platforms, editing " : "Canvas, ") +
            platformRows.Title(screen!) : "Canvas");
        if (!show) return;
        double scale = Math.Min(132 / versions.Max(s => s.Width), 72 / versions.Max(s => s.Height));
        for (int i = 0; i < versions.Length; i++) {
            var s = versions[i];
            var tile = (Button)PlatformStrip.Children[i];
            var picture = (Image)((StackPanel)tile.Content).Children[1];
            picture.Width = s.Width * scale;
            picture.Height = s.Height * scale;
            bool active = i == at;
            tile.Style = (Style)Application.Current.Resources[active ? "AccentButtonStyle" : "DefaultButtonStyle"];
            tile.BorderThickness = active ? new Thickness(3) : new Thickness(1);
            tile.Padding = active ? new Thickness(8, 3, 8, 3) : new Thickness(10, 5, 10, 5);
            var label = (TextBlock)((StackPanel)tile.Content).Children[0];
            label.FontWeight = active ? Microsoft.UI.Text.FontWeights.Bold : Microsoft.UI.Text.FontWeights.Normal;
            AutomationProperties.SetName(tile, platformRows.Title(s) + (active ? ", editing" : ""));
            AutomationProperties.SetItemStatus(tile, active ? "Editing" : "");
            if (active && preferences.Strip) DispatcherQueue.TryEnqueue(() => {
                if (!closed && tile.IsLoaded && CurrentScreen?.Id == s.Id)
                    tile.StartBringIntoView(new BringIntoViewOptions { AnimationDesired = false });
            });
        }
    }

    async void RefreshThumbnails(int pending, Core current) {
        if (PlatformScroll.Visibility != Visibility.Visible) return;
        var versions = platformRows.Versions(CurrentScreen);
        await Task.Delay(180);
        for (int i = 0; i < versions.Length; i++) {
            if (pending != revision || current != core || closed || PlatformScroll.Visibility != Visibility.Visible) return;
            var s = versions[i];
            var tile = (Button)PlatformStrip.Children[i];
            var image = (Image)((StackPanel)tile.Content).Children[1];
            var scale = image.Width / s.Width * CanvasArea.XamlRoot.RasterizationScale;
            try {
                var reply = await CallAsync(current, new { cmd = "render", screen = s.Id, scale,
                    state = s.StateFor(state), asShown = true, modes, locale });
                var bitmap = await DecodeThumbnail(reply["png"]!);
                if (pending == revision && current == core && !closed) image.Source = bitmap;
            } catch (Exception error) when (error is CoreException or ObjectDisposedException or System.Runtime.InteropServices.COMException) {
                if (pending == revision) image.Source = null;
            }
        }
    }

    void ArrangePlatforms(double width, Windows.Foundation.Size unbounded) {
        if (PlatformBar.Visibility != Visibility.Visible) return;
        StripToggle.Measure(unbounded);
        double total = StripToggle.DesiredSize.Width + 36;
        foreach (var button in PlatformChoices.Children) {
            button.Measure(unbounded);
            total += button.DesiredSize.Width + PlatformChoices.Spacing;
        }
        bool direct = total <= width;
        var focus = FocusManager.GetFocusedElement(Content.XamlRoot);
        PlatformChoices.Visibility = direct ? Visibility.Visible : Visibility.Collapsed;
        PlatformPicker.Visibility = direct ? Visibility.Collapsed : Visibility.Visible;
        if (!direct && focus is RadioButton { GroupName: "Platforms" }) PlatformPicker.Focus(FocusState.Keyboard);
        if (direct && ReferenceEquals(focus, PlatformPicker))
            PlatformChoices.Children.OfType<RadioButton>().FirstOrDefault(b => b.IsChecked == true)?.Focus(FocusState.Keyboard);
    }
}
