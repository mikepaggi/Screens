using System.Text.Json.Nodes;

namespace Screens.Models;

static class GitReview {
    public static object Resolution(JsonNode conflicts, IEnumerable<(string Path, string Key, int Side)> picks) {
        var choices = new JsonObject();
        foreach (var (path, key, side) in picks) {
            var file = choices[path] ??= new JsonObject();
            file[key] = side switch {
                0 => "mine", 1 => "theirs",
                _ => throw new ArgumentException("Choose a side for every conflict."),
            };
        }
        return new { cmd = "git_pull", resolve = new { mine = conflicts["mine"], theirs = conflicts["theirs"], choices } };
    }

    public static JsonObject Comparison(string cmd, JsonNode? commits, string? path = null, JsonNode? layout = null) {
        var request = new JsonObject { ["cmd"] = cmd };
        if (commits != null) request["commits"] = new JsonObject {
            ["before"] = commits["before"]!.ToString(), ["after"] = commits["after"]!.ToString(),
        };
        if (path != null) request["path"] = path;
        if (layout != null) {
            request["breakpoint"] = layout["breakpoint"]?.ToString();
            request["state"] = layout["screenState"]?.ToString();
        }
        return request;
    }
}
