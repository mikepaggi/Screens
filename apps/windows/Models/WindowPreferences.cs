using System.Text.Json;
using System.Text.Json.Nodes;

namespace Screens.Models;

// Per Windows account. Never put the project path or preview choices in screens.json.
sealed record WindowPreferences(bool Reopen = true, string? LastProject = null,
    int Appearance = 0, bool FollowAppearance = false) {
    public static string StateDirectory => Environment.GetEnvironmentVariable("SCREENS_STATE_DIR") is { Length: > 0 } path
        ? path : Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Screens");

    static string FileName => Path.Combine(StateDirectory, "window.json");

    public static WindowPreferences Load() {
        try {
            var saved = JsonSerializer.Deserialize<WindowPreferences>(File.ReadAllText(FileName));
            return saved is { Appearance: >= 0 and <= 2 } ? saved : new();
        } catch (Exception e) when (e is IOException or UnauthorizedAccessException or JsonException) {
            return new();
        }
    }

    public void Save() {
        Directory.CreateDirectory(StateDirectory);
        var temp = FileName + "." + Guid.NewGuid() + ".tmp";
        try {
            File.WriteAllText(temp, JsonSerializer.Serialize(this));
            File.Move(temp, FileName, true);
        } finally { File.Delete(temp); }
    }

    public string? LaunchFolder(string[] args) {
        if (args.Length > 1) return Directory.Exists(args[1]) ? args[1] : null;
        return Reopen && LastProject != null && Path.IsPathFullyQualified(LastProject)
            && File.Exists(Path.Combine(LastProject, "screens.json")) ? LastProject : null;
    }

    public string? AutomaticMode(JsonNode collection, bool dark) {
        if (!FollowAppearance || collection["byWidth"]?.GetValue<bool>() == true) return null;
        var names = collection["modes"]!.AsArray().Select(m => m!.ToString()).ToList();
        if (!names.Contains("light", StringComparer.OrdinalIgnoreCase) ||
            !names.Contains("dark", StringComparer.OrdinalIgnoreCase)) return null;
        return names.First(n => n.Equals(dark ? "dark" : "light", StringComparison.OrdinalIgnoreCase));
    }
}
