namespace Screens.Models;

/// One row of the project's screen list, as the `project` command says.
public sealed class ScreenRow {
    public required string Id { get; init; }
    public required string Name { get; init; }
    /// The screen's base size in document points, for fitting the canvas to it.
    public required double Width { get; init; }
    public required double Height { get; init; }
    public override string ToString() => Name;
}
