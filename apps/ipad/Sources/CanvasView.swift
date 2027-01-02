import SwiftUI

struct CanvasView: UIViewRepresentable {
    @ObservedObject var model: DocumentModel
    @ObservedObject var comments: CommentPanel
    let canvas: CanvasRef

    func makeUIView(context: Context) -> CanvasUIView {
        let view = CanvasUIView(model)
        view.onZoomChange = { [weak canvas] zoom in
            // Layout can cause this during a SwiftUI update, so publish afterwards.
            DispatchQueue.main.async { if canvas?.zoom != zoom { canvas?.zoom = zoom } }
        }
        view.onMotionChange = { [weak canvas] motion in
            DispatchQueue.main.async { if canvas?.motion != motion { canvas?.motion = motion } }
        }
        view.onTypingChange = { [weak canvas] typing in
            DispatchQueue.main.async { if canvas?.typing != typing { canvas?.typing = typing } }
        }
        view.comments = comments
        view.barRoom = canvas.barRoom
        canvas.view = view
        return view
    }

    func updateUIView(_ view: CanvasUIView, context: Context) {
        if context.coordinator.fitRequest != model.fitRequest {
            context.coordinator.fitRequest = model.fitRequest
            view.fit()
        }
        view.cover(model.showsLibraryItem)
        view.documentChanged()
        if let row = canvas.wanted {
            canvas.wanted = nil
            view.show(row)
        }
    }

    func makeCoordinator() -> Coordinator { Coordinator() }
    final class Coordinator { var fitRequest = -1 }
}

/// Lets the commands and the buttons over the canvas reach it.
final class CanvasRef: ObservableObject {
    weak var view: CanvasUIView?
    @Published var zoom: CGFloat = 1
    @Published var motion = CanvasMotion.none
    @Published var typing: Typing?
    /// How much of the bottom the buttons over the canvas cover.
    var barRoom: CGFloat = 84 { didSet { view?.barRoom = barRoom } }
    /// A section or note to bring into view the next time the canvas updates.
    var wanted: SectionRow?
}

extension CanvasRef: CanvasHolder {}
