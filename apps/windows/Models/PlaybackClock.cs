using System.Diagnostics;

namespace Screens.Models;

// Negative time asks the renderer for each image's own still frame.
sealed class PlaybackClock {
    readonly Stopwatch clock = new();
    bool enabled;
    bool still = true;
    public bool Running => clock.IsRunning;
    public bool Paused => !still && !Running;
    public double Time => still ? -1 : clock.Elapsed.TotalSeconds;

    public void Reset(bool animationsEnabled) {
        enabled = animationsEnabled;
        if (enabled) Play();
        else ShowStill();
    }

    public void FollowSettings(bool animationsEnabled) {
        if (animationsEnabled != enabled) Reset(animationsEnabled);
    }

    public void Play() { still = false; clock.Restart(); }
    public void Pause() => clock.Stop();
    public void Resume() { if (Paused) clock.Start(); }
    public void ShowStill() { still = true; clock.Reset(); }
}
