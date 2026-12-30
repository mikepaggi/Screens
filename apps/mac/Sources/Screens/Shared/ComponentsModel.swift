import Foundation

extension DocumentModel {
    /// Leaves the library for a layer on a screen that uses what it showed, at
    /// a breakpoint that shows it, or for the screen itself without a layer.
    func show(layer: String?, named title: String, on screen: String, at breakpoint: String?) {
        libraryItem = nil
        screenID = screen
        // These say what they show by themselves.
        let said = layer == nil && (showAllScreens || self.breakpoint != breakpoint)
        // Selecting a layer closes All Screens, but there may be none.
        if layer == nil { showAllScreens = false }
        canvasBreakpoint = .one(breakpoint)
        // A state could hide it.
        state = nil
        guard let layer else {
            selection = nil
            if !said { announce("Showing \(title)") }
            return
        }
        if reply?.screen.node(layer) != nil {
            // Already selected layers would not be announced again.
            selection = layer
        } else {
            selection = nil
            announce("\(title) is hidden on this screen")
        }
    }

    /// Goes back from the library to the screen that was open.
    func closeLibraryItem() {
        guard libraryItem != nil else { return }
        libraryItem = nil
        if let name = reply?.screen.name { announce("Showing \(name)") }
    }
}
