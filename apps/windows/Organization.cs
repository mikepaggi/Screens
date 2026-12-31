using System.Text.Json.Nodes;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media.Imaging;
using Screens.Models;
using Windows.Storage.Streams;

namespace Screens;

public partial class MainWindow {
    JsonArray sections = [];

    static TextBox Entry(string key, string title, string? value = null) {
        var box = new TextBox { Header = title, Text = value ?? "", TextWrapping = TextWrapping.Wrap };
        AutomationProperties.SetName(box, title);
        AutomationProperties.SetAutomationId(box, key);
        return box;
    }

    Task Jump(string screen, string? look = null, string? width = null, string? layer = null) {
        var row = screens.FirstOrDefault(r => r.Id == screen)
            ?? throw new ArgumentException($"Screen {screen} is unavailable.");
        binding = true;
        LayersTab.IsChecked = true;
        SectionList.SelectedIndex = 0;
        ScreenList.ItemsSource = screens;
        ScreenList.SelectedItem = row;
        ScreenList.ScrollIntoView(row);
        Choose(Breakpoints, row.Breakpoints(), width);
        breakpoint = Selected(Breakpoints);
        state = look == "default" ? null : look;
        layerId = layer;
        binding = false;
        ResetView();
        motionClock.Restart();
        ScreenList.UpdateLayout();
        if (ScreenList.ContainerFromItem(row) is ListViewItem item) item.Focus(FocusState.Keyboard);
        else ScreenList.Focus(FocusState.Keyboard);
        LoadDesign();
        return Task.CompletedTask;
    }

    void Organize(object sender, RoutedEventArgs e) => RunAction(() =>
        Browse("Organize project", Panel(), add => {
            add("AddPlatform", "Add platform…", AddPlatform);
            add("NewSection", "New section…", () => EditSection(null));
            if (ScreenList.SelectedItem is ScreenRow row) {
                add("MoveScreen", $"Move {row.Name}…", () => MoveScreen(row));
                if (!row.IsExploration) {
                    add("ExploreCopy", $"Explore a copy of {row.Name}", async () => {
                        var result = await WriteAsync(new { cmd = "new_screen", from = row.Id, area = "exploration" });
                        if (result != null) await Jump(result["id"]!.ToString());
                    });
                } else {
                    if (row.Production is string target)
                        add("Production", $"Open production · {target}", () => Jump(target));
                    add("Promote", $"Review promotion of {row.Name}…", () => Promote(row, row.Production == null));
                    if (row.Production != null)
                        add("PromoteNew", "Review as a separate production screen…", () => Promote(row, true));
                }
            }
            foreach (var section in sections)
                add($"Section.{section!["id"]}", $"Edit {section["name"]} · order and notes…", () => SectionActions(section));
        }));

    async Task<Image> Thumbnail(string screen, double scale) {
        var png = (await SessionAsync(new { cmd = "render", screen, scale }))["png"]!;
        using var stream = new InMemoryRandomAccessStream();
        using var writer = new DataWriter(stream);
        writer.WriteBytes(Convert.FromBase64String(png.ToString()));
        await writer.StoreAsync();
        stream.Seek(0);
        var bitmap = new BitmapImage();
        await bitmap.SetSourceAsync(stream);
        return new Image { Source = bitmap, MaxHeight = 260 };
    }

    async Task Promote(ScreenRow row, bool asNew) {
        var screen = row.Id;
        var check = await SessionAsync(new { cmd = "promote", screen, asNew, check = true });
        var target = check["screen"]!.ToString();
        var panel = Panel(Note(check["replaces"]!.GetValue<bool>()
            ? $"Replace production {target} with {screen}. The exploration will be removed."
            : $"Make {target} a production screen."));
        if (check["replacedChanged"]!.GetValue<bool>())
            panel.Children.Add(Note("Production changed since this copy was made. Those edits will be lost."));
        if (check["replaces"]!.GetValue<bool>()) {
            var comparison = new Grid { ColumnSpacing = 12 };
            comparison.ColumnDefinitions.Add(new ColumnDefinition());
            comparison.ColumnDefinitions.Add(new ColumnDefinition());
            foreach (var id in new[] { target, screen }) {
                var version = id == target ? "Production" : "Exploration";
                var doc = (await SessionAsync(new { cmd = "document", screen = id }))["document"]!;
                var states = doc["states"]?.AsObject().Select(s => s.Key) ?? [];
                var size = Math.Max(CanvasDocument.Number(doc, "width"), CanvasDocument.Number(doc, "height"));
                var side = Panel(Note($"{version} · {doc["name"]}\n{doc["width"]} × {doc["height"]}"),
                    await Thumbnail(id, Math.Min(1, 512 / size)), Note($"States · {string.Join(", ", states)}"));
                Grid.SetColumn(side, id == target ? 0 : 1);
                comparison.Children.Add(side);
            }
            panel.Children.Add(comparison);
        }
        foreach (var item in check["diagnostics"]!.AsArray()) panel.Children.Add(Note(item!["message"]!.ToString()));
        if (await ConfirmAsync("Review promotion", panel, check["ready"]!.GetValue<bool>() ? "Promote" : null)
            && await WriteAsync(new { cmd = "promote", screen, asNew }) != null) await Jump(target);
    }

    async Task EditSection(JsonNode? item) {
        var name = Entry("SectionName", "Section name", item?["name"]?.ToString());
        var columns = Entry("Columns", "Screens per row · blank for automatic", item?["columns"]?.ToString());
        if (!await ConfirmAsync(item == null ? "New section" : "Edit section", Panel(name, columns), "Save")) return;
        int? count = string.IsNullOrWhiteSpace(columns.Text) ? null : int.Parse(columns.Text);
        await WriteAsync(new { cmd = item == null ? "new_section" : "set_section",
            section = item?["id"], name = name.Text.Trim(), columns = count });
    }

    Task SectionActions(JsonNode item) {
        var section = item["id"]!.ToString();
        var ids = item["screens"]!.AsArray().Select(s => s!.ToString()).ToHashSet();
        return Browse(item["name"]!.ToString(), Panel(), add => {
            add("EditSection", "Rename or change screens per row…", () => EditSection(item));
            if (ids.Count > 0) add("ReorderSection", "Move section…", async () => {
                var position = Position(screens.Where(s => !s.IsExploration && !ids.Contains(s.Id)));
                if (await ConfirmAsync("Move section", position, "Move"))
                    await WriteAsync(new { cmd = "reorder_section", section, index = position.SelectedIndex });
            });
            add("AddNote", "Add note…", () => EditNote(item, null));
            foreach (var note in item["notes"]!.AsArray())
                add($"Note.{note!["id"]}", $"Edit or move · {note["text"]}", () => EditNote(item, note));
        });
    }

    static ComboBox Position(IEnumerable<ScreenRow> rows) =>
        Options("Position", [.. rows.Select(r => $"Before {r.Name}"), "At the end"]);

    async Task MoveScreen(ScreenRow row) {
        var destination = Picker("Destination", "Destination", new[] { new Choice(null, "Unsectioned") }
            .Concat(sections.Select(s => new Choice(s!["id"]!.ToString(), s["name"]!.ToString()))), row.Section);
        if (!await ConfirmAsync("Move screen", destination, "Continue")) return;
        var section = Selected(destination);
        if (row.IsExploration) {
            if (await WriteAsync(new { cmd = "place_screen", screen = row.Id, section, index = 0 }) != null)
                await Jump(row.Id);
            return;
        }
        var rows = screens.Where(s => !s.IsExploration && s.Id != row.Id);
        var position = section == null ? Options("Position", [.. rows.DistinctBy(s => s.Section ?? s.Id)
            .Select(s => $"Before {s.Section ?? s.Name}"), "At the end"]) : Position(rows.Where(s => s.Section == section));
        if (await ConfirmAsync("Place screen", position, "Move") &&
            await WriteAsync(new { cmd = "place_screen", screen = row.Id, section, index = position.SelectedIndex }) != null)
            await Jump(row.Id);
    }

    async Task EditNote(JsonNode item, JsonNode? note) {
        var section = item["id"]!.ToString();
        var text = Entry("NoteText", "Note text", note?["text"]?.ToString());
        text.AcceptsReturn = true;
        var place = Picker("NotePosition", "Position", new[] { new Choice(null, "Before first screen") }
            .Concat(item["screens"]!.AsArray().Select(s => new Choice(s!.ToString(), $"After {s}"))), note?["after"]?.ToString());
        if (!await ConfirmAsync("Section note", Panel(text, place), "Save")) return;
        var change = new { text = text.Text.Trim(), after = Selected(place) };
        if (note == null) await WriteAsync(new { cmd = "set_section", section, addNote = change });
        else await WriteAsync(new { cmd = "set_section", section,
            notes = new Dictionary<string, object> { [note["id"]!.ToString()] = change } });
    }

    void Overview(object sender, RoutedEventArgs e) => RunAction(async () => {
        var map = await SessionAsync(new { cmd = "all_screens" });
        var canvas = new Canvas { Width = 0, Height = 0 };
        var dialog = new ContentDialog { XamlRoot = Content.XamlRoot, Title = "All Screens", CloseButtonText = "Close",
            Content = new ScrollViewer { Content = canvas, MaxHeight = Content.XamlRoot.Size.Height * .6,
                HorizontalScrollMode = ScrollMode.Enabled, HorizontalScrollBarVisibility = ScrollBarVisibility.Auto } };
        const double scale = .32;
        double At(JsonNode item, string field) => CanvasDocument.Number(item, field) * scale;
        var places = new[] { "sections", "screens", "notes" }.SelectMany(k => map[k]!.AsArray()).ToList();
        double left = places.Select(i => At(i!, "x")).DefaultIfEmpty().Min();
        Func<Task>? next = null;
        void Tile(JsonNode item, string key, string title, Func<Task> open, Image? image = null) {
            double x = At(item, "x") - left, y = At(item, "y");
            var label = new TextBlock { Text = title, TextWrapping = TextWrapping.Wrap };
            var tile = new Button { Width = Math.Max(40, At(item, "width")), Height = image == null && key.StartsWith("Arrange.")
                ? 32 : Math.Max(32, At(item, "height")), Content = image == null ? label : Panel(label, image),
                VerticalContentAlignment = VerticalAlignment.Top, Padding = new Thickness(3) };
            AutomationProperties.SetName(tile, title);
            AutomationProperties.SetAutomationId(tile, key);
            tile.Click += (_, _) => { next = open; dialog.Hide(); };
            tile.GotFocus += (_, _) => tile.StartBringIntoView();
            Canvas.SetLeft(tile, x);
            Canvas.SetTop(tile, y);
            canvas.Children.Add(tile);
            canvas.Width = Math.Max(canvas.Width, x + tile.Width);
            canvas.Height = Math.Max(canvas.Height, y + tile.Height);
        }
        JsonNode Section(string id) => sections.Single(s => s!["id"]!.ToString() == id)!;
        foreach (var area in map["sections"]!.AsArray()) {
            var section = Section(area!["id"]!.ToString());
            Tile(area, $"Arrange.{area["id"]}", $"{section["name"]} · Arrange", () => SectionActions(section));
        }
        var previews = new List<(Image image, string id, double scale)>();
        foreach (var item in map["screens"]!.AsArray()) {
            var id = item!["id"]!.ToString();
            var image = new Image { MaxHeight = Math.Max(1, At(item, "height") - 48) };
            Tile(item, $"Open.{id}", screens.Single(s => s.Id == id).Label, () => Jump(id), image);
            previews.Add((image, id, Math.Min(scale, 512 / Math.Max(CanvasDocument.Number(item, "width"), CanvasDocument.Number(item, "height")))));
        }
        foreach (var item in map["notes"]!.AsArray()) {
            var section = Section(item!["section"]!.ToString());
            var note = section["notes"]!.AsArray().Single(n => n!["id"]!.ToString() == item["id"]!.ToString())!;
            Tile(item, $"Read.{item["section"]}.{item["id"]}", note["text"]!.ToString(), () => EditNote(section, note));
        }
        var showing = dialog.ShowAsync();
        foreach (var preview in previews) {
            if (closed || showing.Status != Windows.Foundation.AsyncStatus.Started) break;
            try {
                preview.image.Source = (await Thumbnail(preview.id, preview.scale)).Source;
            } catch (CoreException error) { Status.Text = error.Message; }
        }
        await showing;
        if (!closed && next != null) await next();
    });
}
