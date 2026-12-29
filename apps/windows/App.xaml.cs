using Microsoft.UI.Xaml;

namespace Screens;

public partial class App : Application {
    /// The window, so announcements and dialogs can find it.
    public static MainWindow? Window { get; private set; }

    protected override void OnLaunched(Microsoft.UI.Xaml.LaunchActivatedEventArgs args) {
        Window = new MainWindow();
        Window.Activate();
    }
}
