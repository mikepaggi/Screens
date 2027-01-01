import SwiftUI

/// Every language the screens can be shown in, for the Design tab and the View menu
/// on the Mac, and the View panel on iPad.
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
