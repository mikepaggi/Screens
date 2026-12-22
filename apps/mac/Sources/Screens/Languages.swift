import SwiftUI

// The language every screen is shown in, from the project's string files. Like
// the token modes in view it is the designer's own way of looking: chosen on
// the Design tab or in the View menu, kept by the app, never in a file.

/// A language the project has a string file for.
struct ProjectLocale: Decodable, Identifiable, Equatable {
    let locale: String
    /// The language the design is written in.
    let source: Bool
    /// Arabic, Hebrew and others, which can't be laid out yet.
    let rightToLeft: Bool
    var id: String { locale }
}

/// Made from the source text, accented and longer, to show what a translation
/// would break. The core generates it.
let testLocale = "en-XA"

/// A language in the Mac's own language, such as "Portuguese (Brazil)".
func languageName(_ locale: String) -> String {
    if locale == testLocale { return "Test Language" }
    return Locale.current.localizedString(forIdentifier: locale) ?? locale
}

extension DocumentModel {
    /// Languages with a string file, the source first.
    var locales: [ProjectLocale] { project?.locales ?? [] }

    /// The language the design is written in, by name.
    var sourceLanguage: String { languageName(project?.sourceLocale ?? "en") }

    /// Why some languages can't be chosen, or nil when all can.
    var unavailableLanguages: String? {
        let names = locales.filter(\.rightToLeft).map { languageName($0.locale) }
        guard !names.isEmpty else { return nil }
        let list = names.formatted(.list(type: .and))
        return "\(list) can’t be shown yet: right-to-left layout is still to come."
    }

    /// Shows every screen in a language, or the source language for nil. Kept
    /// for this project, not saved in it.
    func setViewLocale(_ locale: String?) {
        guard locale != localeChoice else { return }
        localeChoice = locale
        var all = UserDefaults.standard.dictionary(forKey: "viewLocales") as? [String: String] ?? [:]
        if let key = viewModesKey { all[key] = locale }
        UserDefaults.standard.set(all, forKey: "viewLocales")
        showViewLocale()
        announce("Showing \(locale.map(languageName) ?? sourceLanguage), not saved in the design")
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
        let known = localeChoice == testLocale || locales.contains { $0.locale == localeChoice && !$0.rightToLeft && !$0.source }
        let locale = known ? localeChoice : nil
        guard locale != viewLocale else { return }
        viewLocale = locale
        if reloading { reload() }
    }
}

/// Every language, for the Design tab and the View menu.
struct LanguagePicker: View {
    @ObservedObject var model: DocumentModel

    private var source: String { "\(model.sourceLanguage) (Source)" }

    var body: some View {
        SizedPicker("Language", selection: Binding(
            get: { model.viewLocale ?? "" },
            set: { model.setViewLocale($0.isEmpty ? nil : $0) }), value: model.viewLocale.map(languageName) ?? source) {
            Text(source).tag("")
            Divider()
            ForEach(model.locales.filter { !$0.source }) { l in
                Text(l.rightToLeft ? "\(languageName(l.locale)) (Not Available Yet)" : languageName(l.locale))
                    .tag(l.locale)
                    .selectionDisabled(l.rightToLeft)
            }
            Divider()
            Text(languageName(testLocale)).tag(testLocale)
        }
    }
}

/// The language on the Design tab, with what needs explaining about it.
struct LanguageRow: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        LanguagePicker(model: model)
            .help("The language every screen is shown in")
            .accessibilityHint("Changes only what you see. Nothing is saved in the design.")
        if model.viewLocale == testLocale {
            note("Made from your text, longer and with accents, to show what a translation would break."
                + (model.locales.isEmpty ? "" : " Text without accents can’t be translated yet."))
        }
        if let why = model.unavailableLanguages { note(why) }
    }

    private func note(_ text: String) -> some View {
        Text(text).font(.ui(.caption1)).foregroundStyle(.secondary)
    }
}
