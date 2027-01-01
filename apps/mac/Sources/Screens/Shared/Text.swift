import Foundation

extension String {
    var lowercasedFirst: String { prefix(1).lowercased() + dropFirst() }
}

extension String {
    var capitalizedFirst: String { prefix(1).uppercased() + dropFirst() }

    /// Each word with a capital. Unlike `capitalized`, it keeps the capitals
    /// inside a word, so `iconSize` is "IconSize".
    var capitalizedWords: String {
        var starts = true
        return reduce(into: "") { words, letter in
            words += starts ? letter.uppercased() : String(letter)
            starts = !(letter.isLetter || letter.isNumber || letter == "'" || letter == "’")
        }
    }
}

/// "1 token", "3 tokens".
func counted(_ n: Int, _ noun: String) -> String { "\(n) \(noun)\(n == 1 ? "" : "s")" }
