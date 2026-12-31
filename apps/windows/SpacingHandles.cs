using System.Text.Json;
using System.Text.Json.Nodes;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Screens.Models;
using static Screens.Models.CanvasDocument;

namespace Screens;

public partial class MainWindow {
    JsonNode? spacing;
    sealed record Grip(string Field, double Start, bool Horizontal, int Sign);
    Grip? activeGrip;

    async void LoadSpacing(InspectorScope scope, string id) {
        int pending = revision;
        var current = core!;
        try {
            var request = JsonSerializer.Serialize(scope.Layout(id, "spacing", modes: modes));
            var reply = await Task.Run(() => current.Call(request));
            if (pending != revision || layerId != id || current != core) return;
            spacing = reply["spacing"];
            ShowOutline();
        } catch (Exception error) {
            if (pending == revision && layerId == id) Status.Text = error.Message;
        }
    }

    void ShowSpacing() {
        if (spacing == null || activeGrip != null) return;
        void Add(Grip grip, double x, double y) {
            var mark = new Border {
                Width = grip.Horizontal ? 9 : 19, Height = grip.Horizontal ? 19 : 9,
                Background = Handle.Background, BorderBrush = Handle.BorderBrush,
                BorderThickness = new Thickness(1), CornerRadius = new CornerRadius(4), Tag = grip,
            };
            ToolTipService.SetToolTip(mark, $"{grip.Field} · {grip.Start}");
            Canvas.SetLeft(mark, x - mark.Width / 2);
            Canvas.SetTop(mark, y - mark.Height / 2);
            SpacingHandles.Children.Add(mark);
        }
        double left = Canvas.GetLeft(Outline), top = Canvas.GetTop(Outline);
        bool rtl = spacing["rightToLeft"]?.GetValue<bool>() == true;
        foreach (string side in new[] { "left", "right", "top", "bottom" }) {
            double start = Number(spacing["padding"]!, side);
            bool horizontal = side is "left" or "right";
            bool far = horizontal ? (side == "right") != rtl : side == "bottom";
            double distance = start * view.Zoom;
            double x = horizontal ? (far ? Outline.Width - distance : distance) : Outline.Width / 2;
            double y = horizontal ? Outline.Height / 2 : (far ? Outline.Height - distance : distance);
            Add(new("layout.padding." + side, start, horizontal, far ? -1 : 1), left + x, top + y);
        }
        foreach (var gap in spacing["gaps"]!.AsArray()) {
            var r = gap!["rect"]!;
            var p = view.CanvasPoint(Number(r, "x") + Number(r, "w") / 2, Number(r, "y") + Number(r, "h") / 2);
            bool horizontal = gap["horizontal"]!.GetValue<bool>();
            Add(new("layout.gap", Number(spacing, "gap"), horizontal, horizontal && rtl ? -1 : 1), p.X, p.Y);
        }
    }

    double SpacingValue(Grip grip, CanvasGesture gesture, Windows.Foundation.Point end) {
        double delta = grip.Horizontal ? end.X - gesture.StartX : end.Y - gesture.StartY;
        return Math.Max(0, grip.Start + Math.Round(grip.Sign * delta / view.Zoom));
    }
}
