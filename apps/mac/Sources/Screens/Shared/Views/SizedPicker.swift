import SwiftUI

/// A pop-up menu whose value follows the text size, which AppKit's own
/// doesn't by itself. `value` is the title of what is chosen.
struct SizedPicker<Value: Hashable, Options: View>: View {
    let title: String
    @Binding var selection: Value
    let value: String
    @ViewBuilder let options: Options

    init(_ title: String, selection: Binding<Value>, value: String, @ViewBuilder options: () -> Options) {
        self.title = title
        _selection = selection
        self.value = value
        self.options = options()
    }

    var body: some View {
        Picker(selection: $selection) {
            options
        } label: {
            Text(title)
        } currentValueLabel: {
            Text(value).font(.control())
                #if os(macOS)
                .lineLimit(1)
                #endif
        }
    }
}
