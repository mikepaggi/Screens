namespace Screens.Models;

/// One row of the project's screen list, as the `project` command says.
public sealed class ScreenRow {
    public required string Id { get; init; }
    public required string Name { get; init; }
    public override string ToString() => Name;
}
