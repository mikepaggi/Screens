import SwiftUI

// The language every screen is shown in, from the project's string files. Like
// the token modes in view it is the designer's own way of looking: chosen on
// the Design tab or in the View menu, kept by the app, never in a file.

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
                Text(languageName(l.locale)).tag(l.locale)
            }
            Divider()
            Text(languageName(testLocale)).tag(testLocale)
            Text(languageName(rightToLeftTestLocale)).tag(rightToLeftTestLocale)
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
        if model.viewLocale == rightToLeftTestLocale {
            note("Your own text, with the layout mirrored as it is for Arabic and Hebrew.")
        }
    }

    private func note(_ text: String) -> some View {
        Text(text).font(.ui(.caption1)).foregroundStyle(.secondary)
    }
}
