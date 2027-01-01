using System.Text.Json.Nodes;

namespace Screens.Models;

static class ReviewText {
    public static bool IsOpen(JsonNode thread) => thread["resolved"]?.GetValue<bool>() != true;

    public static string OpenThreads(string screen, JsonArray threads) =>
        "Use screens_get_screen and the Screens edit tools. Follow the design system, reply with " +
        "screens_reply_comment and resolve completed threads with screens_resolve_comment.\n\n" +
        string.Join("\n\n", threads.OfType<JsonObject>().Where(IsOpen).Select(t => Agent(screen, t)));

    public static string Agent(string screen, JsonNode thread) {
        var pin = thread["node"] is JsonNode node ? $"layer {node}" : $"point ({thread["x"]}, {thread["y"]})";
        if (thread["w"] != null) pin += $" · area {thread["w"]} × {thread["h"]}";
        string Message(JsonNode message) => $"{message["author"] ?? "Reviewer"} · {message["text"]}";
        var lines = new List<string> { $"Please address comment {thread["id"]} on screen {screen}, {pin}.", Message(thread) };
        foreach (var reply in thread["replies"]?.AsArray() ?? []) lines.Add(Message(reply!));
        return string.Join("\n", lines);
    }
}
