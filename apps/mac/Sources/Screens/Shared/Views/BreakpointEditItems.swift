import SwiftUI

/// Adds the design system's breakpoints to the open screen, and removes the one shown.
struct BreakpointEditItems: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        if model.systemBreakpoints.contains(where: \.isDefault) {
            Text("Default breakpoints: the design system defines none")
        }
        if model.addableBreakpoints.isEmpty {
            Text("This screen uses every breakpoint in the design system")
        }
        ForEach(model.addableBreakpoints) { bp in
            Button("Add \(bp.name) (\(formatted(bp.minWidth)) pt and wider)") { model.addBreakpoint(bp.name) }
        }
        if let current = model.breakpoint {
            Divider()
            Button("Remove \(current) and Its Changes", role: .destructive) { model.removeBreakpoint(current) }
        }
    }
}
