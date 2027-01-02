import UIKit

/// Tab and Shift-Tab between the text fields of a list. iPadOS does this by itself
/// for fields of one line, but in one that wraps it types a tab.
@MainActor
enum FieldOrder {
    static let mover = FieldMover(move: { move(forward: $0) }, leave: { focused?.resignFirstResponder() })

    /// Goes to the next field, or the one before. Past the last one, the keyboard goes.
    static func move(forward: Bool) {
        guard let field = focused else { return }
        guard let cell = field.ancestor(UICollectionViewCell.self), let list = cell.ancestor(UICollectionView.self),
              let here = list.indexPath(for: cell) else {
            field.resignFirstResponder()
            return
        }
        let start = list.contentOffset
        let rows = (0..<list.numberOfSections).flatMap { s in (0..<list.numberOfItems(inSection: s)).map { IndexPath(item: $0, section: s) } }
        for row in forward ? rows.filter({ $0 > here }) : rows.filter({ $0 < here }).reversed() {
            if list.cellForItem(at: row) == nil {
                // The list makes a row once it is near.
                list.scrollToItem(at: row, at: .centeredVertically, animated: false)
                list.layoutIfNeeded()
            }
            if let next = list.cellForItem(at: row).flatMap(input(in:)) {
                next.becomeFirstResponder()
                return
            }
        }
        list.contentOffset = start
        field.resignFirstResponder()
    }

    private static var focused: UIView? {
        let windows = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.flatMap(\.windows)
        return windows.first(where: \.isKeyWindow).flatMap { first(in: $0, where: \.isFirstResponder) }
    }

    private static func input(in view: UIView) -> UIView? {
        first(in: view) { ($0 as? UITextField)?.isEnabled == true || ($0 as? UITextView)?.isEditable == true }
    }

    /// Looks at each view once. `lazy.compactMap(…).first` looks twice at every
    /// level, which takes minutes in a view tree this deep.
    private static func first(in view: UIView, where isIt: (UIView) -> Bool) -> UIView? {
        if isIt(view) { return view }
        for inner in view.subviews {
            if let found = first(in: inner, where: isIt) { return found }
        }
        return nil
    }
}

private extension UIView {
    func ancestor<T: UIView>(_ type: T.Type) -> T? { superview.flatMap { $0 as? T ?? $0.ancestor(type) } }
}
