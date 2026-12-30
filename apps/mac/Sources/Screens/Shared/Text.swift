import Foundation

extension String {
    var lowercasedFirst: String { prefix(1).lowercased() + dropFirst() }
}

extension String {
    var capitalizedFirst: String { prefix(1).uppercased() + dropFirst() }
}

/// "1 token", "3 tokens".
func counted(_ n: Int, _ noun: String) -> String { "\(n) \(noun)\(n == 1 ? "" : "s")" }
