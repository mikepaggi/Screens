using System.Text.Json.Nodes;
using Microsoft.UI.Xaml.Controls;
using Screens.Models;

namespace Screens;

public partial class MainWindow {
    string? locale;
    string sourceLanguage = "";

    void ChooseLanguages(JsonNode project) {
        sourceLanguage = project["sourceLocale"]!.ToString();
        var choices = new List<Choice> { new(null, $"Source · {sourceLanguage}") };
        foreach (var item in project["locales"]!.AsArray()) {
            if (item!["source"]!.GetValue<bool>()) continue;
            var tag = item["locale"]!.ToString();
            choices.Add(new(tag, item["rightToLeft"]!.GetValue<bool>() ? tag + " · RTL" : tag));
        }
        choices.Add(new("en-XA", "Test · expanded"));
        choices.Add(new("ar-XB", "Test · RTL"));
        Choose(Languages, choices, locale);
        locale = Selected(Languages);
    }

    void LanguageChanged(object sender, SelectionChangedEventArgs e) {
        if (binding || Languages.SelectedItem == null) return;
        locale = Selected(Languages);
        LoadDesign();
    }

    static string? StringId(JsonNode source) {
        string text = source["text"]?.ToString() ?? "";
        return text.StartsWith("{strings.") && text.EndsWith('}') ? text[9..^1] : null;
    }

    void TextActions(LayerRow layer, JsonNode source) {
        if (locale is "ar-XB" or "en-XA") return;
        var id = StringId(source);
        var screen = document!.Screen;
        var node = layer.Id;
        if (id != null) {
            ActionRow(Fields, "Translate", $"Edit string · {id}…", () => RunAction(() => EditTranslation(id, locale)));
        } else if (locale == null) {
            ActionRow(Fields, "Extract", "Create localized string…", () => RunAction(async () => {
                int pending = revision;
                var name = new TextBox { Header = "String ID", Text = node.Replace('-', '_') };
                if (await ConfirmAsync("Create localized string", name, "Create") && pending == revision)
                    await WriteAsync(new { cmd = "extract_strings", screen, strings = new[] { new { node, field = "text", id = name.Text.Trim() } } });
            }));
        }
        if (locale != null && id == null) return;
        ActionRow(Fields, "Span", "Style or link a range…", () => RunAction(async () => {
            int pending = revision;
            var input = new TextBox { Header = "Select words", IsReadOnly = true, AcceptsReturn = true,
                TextWrapping = Microsoft.UI.Xaml.TextWrapping.Wrap, Text = layer.Node["text"]!["content"]!.ToString() };
            var style = Options("Style", "Bold", "Italic", "Underline", "Link");
            if (!await ConfirmAsync("Style selected text", Panel(input, style), "Apply") || pending != revision) return;
            var words = input.SelectedText;
            if (string.IsNullOrWhiteSpace(words)) throw new CoreException("Select words to format.");
            int nth = input.Text[..input.SelectionStart].Split(words, StringSplitOptions.None).Length - 1;
            object span = style.SelectedIndex switch {
                0 => new { style = new { fontWeight = 700 } },
                1 => new { style = new { fontStyle = "italic" } },
                2 => new { style = new { underline = true } },
                _ => new { link = true, style = new { underline = true } },
            };
            await WriteAsync(new { cmd = "add_span", screen, node, words, nth, span, stringsLocale = locale });
        }));
        if (source["spans"] is JsonObject spans)
            foreach (var name in spans.Select(pair => pair.Key))
                ActionRow(Fields, "RemoveSpan." + name, "Remove style in all languages · " + name,
                    () => RunAction(() => WriteAsync(new { cmd = "remove_span", screen, node, name })));
    }

    async Task EditTranslation(string id, string? language) {
        int pending = revision;
        var tag = new TextBox { Header = "Language tag", Text = language ?? sourceLanguage, PlaceholderText = "ar" };
        if (!await ConfirmAsync(id, Panel(Note($"Source language · {sourceLanguage}. Enter a new language tag to translate."), tag), "Continue")) return;
        string target = tag.Text.Trim();
        if (target.Length == 0) throw new CoreException("Enter a language tag.");
        bool source = string.Equals(target, sourceLanguage, StringComparison.OrdinalIgnoreCase);
        var reply = await SessionAsync(new { cmd = "strings", locale = source ? null : target });
        var entry = reply["strings"]!.AsArray().Single(s => s!["id"]!.ToString() == id)!;
        var words = new TextBox { Header = source ? "Source text" : "Translation", AcceptsReturn = true,
            TextWrapping = Microsoft.UI.Xaml.TextWrapping.Wrap, Text = entry[source ? "text" : "translation"]?.ToString() ?? "" };
        if (!await ConfirmAsync($"{id} · {target}", Panel(Note($"Source · {entry["text"]}"), words), "Save") || pending != revision) return;
        if (string.IsNullOrWhiteSpace(words.Text)) throw new CoreException("Enter text to save.");
        await WriteAsync(new { cmd = "set_strings", locale = source ? null : target, strings = new Dictionary<string, string> { [id] = words.Text } });
    }
}
