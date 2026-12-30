import Foundation

/// A language the project has a string file for.
struct ProjectLocale: Decodable, Identifiable, Equatable {
    let locale: String
    /// The language the design is written in.
    let source: Bool
    /// Arabic, Hebrew and others, which every screen is mirrored for.
    let rightToLeft: Bool
    var id: String { locale }
}

/// Made from the source text, accented and longer, to show what a translation
/// would break. The core generates it.
let testLocale = "en-XA"

/// The source text as it is, laid out right to left.
let rightToLeftTestLocale = "ar-XB"

/// A language in the Mac's own language, such as "Portuguese (Brazil)".
func languageName(_ locale: String) -> String {
    if locale == testLocale { return "Test Language" }
    if locale == rightToLeftTestLocale { return "Right-to-Left Test" }
    return Locale.current.localizedString(forIdentifier: locale) ?? locale
}

extension DocumentModel {
    /// Languages with a string file, the source first.
    var locales: [ProjectLocale] { project?.locales ?? [] }

    /// The language the design is written in, by name.
    var sourceLanguage: String { languageName(project?.sourceLocale ?? "en") }

    /// Shows every screen in a language, or the source language for nil. Kept
    /// for this project, not saved in it.
    func setViewLocale(_ locale: String?) {
        guard locale != localeChoice else { return }
        localeChoice = locale
        var all = UserDefaults.standard.dictionary(forKey: "viewLocales") as? [String: String] ?? [:]
        if let key = viewModesKey { all[key] = locale }
        UserDefaults.standard.set(all, forKey: "viewLocales")
        showViewLocale()
        let direction = reply?.screen.rightToLeft == true ? ", right to left" : ""
        announce("Showing \(locale.map(languageName) ?? sourceLanguage)\(direction), not saved in the design")
    }

    /// Reads this project's choice, when it opens.
    func loadViewLocale() {
        let all = UserDefaults.standard.dictionary(forKey: "viewLocales") as? [String: String] ?? [:]
        localeChoice = viewModesKey.flatMap { all[$0] }
        showViewLocale(reloading: false)
    }

    /// Works out what to show after the project changes: a language can be
    /// removed, and comes back if its file does.
    func showViewLocale(reloading: Bool = true) {
        let known = [testLocale, rightToLeftTestLocale].contains(localeChoice) || locales.contains { $0.locale == localeChoice && !$0.source }
        let locale = known ? localeChoice : nil
        guard locale != viewLocale else { return }
        viewLocale = locale
        if reloading { reload() }
    }
}
