using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Screens.Models;

namespace Screens;

public partial class MainWindow {
    void ResetPlayback() => motionClock.Reset(settings.AnimationsEnabled);

    void Playback(object sender, RoutedEventArgs e) {
        var menu = new MenuFlyout();
        void Add(string label, Action action) {
            var item = new MenuFlyoutItem { Text = label };
            item.Click += (_, _) => { action(); DrawCanvas(false); };
            menu.Items.Add(item);
        }
        motionClock.FollowSettings(settings.AnimationsEnabled);
        if (motionClock.Paused) Add("Resume", motionClock.Resume);
        else if (motionClock.Running) Add("Pause", motionClock.Pause);
        Add("Play from start", motionClock.Play);
        Add("Show still frames", motionClock.ShowStill);
        menu.ShowAt((FrameworkElement)sender);
    }

    async Task MotionSettings(LayerRow layer, string src) {
        int pending = revision;
        var scope = Scope;
        var motion = (await SessionAsync(new { cmd = "motion", src }))["motion"]
            ?? throw new CoreException("No animation found for this image.");
        var playback = layer.Node["playback"];
        double duration = motion["duration"]!.GetValue<double>();
        var action = Options("Change", "Still frame", "Loop");
        var still = new NumberBox { Header = "Still frame in seconds", Minimum = 0, Maximum = duration,
            Value = (playback?["still"] ?? motion["still"])!.GetValue<double>(), SmallChange = .1 };
        var loop = new CheckBox { Content = "Loop", IsChecked = playback?["loop"]?.GetValue<bool>() ?? true, Visibility = Visibility.Collapsed };
        action.SelectionChanged += (_, _) => {
            still.Visibility = action.SelectedIndex == 0 ? Visibility.Visible : Visibility.Collapsed;
            loop.Visibility = action.SelectedIndex == 1 ? Visibility.Visible : Visibility.Collapsed;
        };
        if (!await ConfirmAsync($"Duration · {duration:0.###} seconds", Panel(action, still, loop,
            Note("Exports and reduced motion use the still frame.")), "Apply") || pending != revision) return;
        if (action.SelectedIndex == 1) await WriteAsync(scope.Edit(layer.Id, "playback.loop", loop.IsChecked == true));
        else if (double.IsFinite(still.Value)) await WriteAsync(scope.Edit(layer.Id, "playback.still", still.Value));
    }
}
