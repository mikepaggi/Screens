using System.Text.Json;

namespace Screens.Models;

// Keep the screen order from project, even when the second platform is active.
// The section filter applies to sidebar rows only, never to the platform bar.
sealed class PlatformRows {
    readonly Dictionary<string, ScreenRow[]> linked = [];
    readonly Dictionary<string, ScreenRow[]> groups = [];

    public PlatformRows(IEnumerable<ScreenRow> screens, bool combine) {
        foreach (var view in screens.Where(s => !s.IsExploration && s.View != null && s.Platform != null).GroupBy(s => s.View)) {
            var versions = view.DistinctBy(s => s.Platform).ToArray();
            if (versions.Length < 2) continue;
            foreach (var s in versions) linked[s.Id] = versions;
            if (!combine) continue;
            foreach (var section in versions.GroupBy(s => s.Section)) {
                var members = section.ToArray();
                foreach (var s in members) groups[s.Id] = members;
            }
        }
    }

    public ScreenRow[] Versions(ScreenRow? s) => s != null && linked.TryGetValue(s.Id, out var all) ? all : [];
    public ScreenRow[] Members(ScreenRow s) => groups.TryGetValue(s.Id, out var row) ? row : [s];
    public bool First(ScreenRow s) => Members(s)[0] == s;
    public ScreenRow Open(ScreenRow s, string? selected, PlatformPreferences prefs) {
        var row = Members(s);
        if (row.Length == 1) return s;
        prefs.Last.TryGetValue(s.View!, out var last);
        return row.FirstOrDefault(r => r.Id == selected) ?? row.FirstOrDefault(r => r.Platform == last) ?? row[0];
    }

    public string Title(ScreenRow s) => linked.ContainsKey(s.Id) && !s.Name.Contains(s.PlatformName, StringComparison.OrdinalIgnoreCase)
        ? $"{s.Name}, {s.PlatformName}" : s.Name;

    public string Label(ScreenRow s) {
        var row = Members(s);
        if (row.Length == 1) return Title(s) + s.Label[s.Name.Length..];
        var punctuation = " ,:;-–—·/|([".ToCharArray();
        var names = row.Select(r => r.Name.Split(' ', StringSplitOptions.RemoveEmptyEntries)).ToArray();
        var common = names[0].TakeWhile((word, i) => names.All(n => i < n.Length &&
            n[i].Trim(punctuation) == word.Trim(punctuation)));
        var name = string.Join(" ", common).Trim(punctuation);
        if (name.Length == 0) name = ScreenRow.Words(s.View!);
        return $"{name} · {string.Join(", ", row.Select(r => r.PlatformName))}" +
            (row.Any(r => r.Outside) ? " · Changed outside" : "");
    }

    public object Move(ScreenRow s, string? section, int index) {
        var row = Members(s);
        return new { cmd = "place_screen", screen = row[0].Id, with = row.Skip(1).Select(r => r.Id).ToArray(), section, index };
    }

    // Core indices count individual production screens, or one slot per section at top level.
    public IEnumerable<(string Name, int Index)> Positions(IEnumerable<ScreenRow> screens, ScreenRow moving, string? section) {
        var seen = new HashSet<string>();
        int index = 0;
        var leaving = Members(moving);
        foreach (var s in screens) {
            if (s.IsExploration || leaving.Contains(s)) continue;
            if (section == null && s.Section != null) {
                if (seen.Add(s.Section)) yield return ($"Before {s.Section}", index++);
            } else if (s.Section == section) {
                if (First(s)) yield return ($"Before {Label(s)}", index);
                index++;
            }
        }
        yield return ("At the end", index);
    }
}

sealed record SidebarEntry(ScreenRow Screen, string Label) {
    public string Name => Screen.Name;
    public override string ToString() => Label;
}

sealed class PlatformPreferences {
    public bool Combine { get; set; } = true;
    public bool Strip { get; set; }
    public Dictionary<string, string> Last { get; set; } = [];

    public static PlatformPreferences Load(string path) {
        try {
            return JsonSerializer.Deserialize<PlatformPreferences>(File.ReadAllText(path)) is { Last: not null } prefs ? prefs : new();
        } catch (Exception e) when (e is IOException or UnauthorizedAccessException or JsonException) {
            return new();
        }
    }

    public void Save(string path) {
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        File.WriteAllText(path, JsonSerializer.Serialize(this));
    }
}
