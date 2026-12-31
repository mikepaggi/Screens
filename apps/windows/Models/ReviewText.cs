using System.Text.Json.Nodes;

namespace Screens.Models;

static class ReviewText {
    public static string Agent(string screen, JsonNode thread) {
        var pin = thread["node"] is JsonNode node ? $"layer {node}" : $"point ({thread["x"]}, {thread["y"]})";
        if (thread["w"] != null) pin += $" · area {thread["w"]} × {thread["h"]}";
        string Message(JsonNode message) => $"{message["author"] ?? "Reviewer"} · {message["text"]}";
        var lines = new List<string> { $"Please address comment {thread["id"]} on screen {screen}, {pin}.", Message(thread) };
        foreach (var reply in thread["replies"]?.AsArray() ?? []) lines.Add(Message(reply!));
        return string.Join("\n", lines);
    }
}
