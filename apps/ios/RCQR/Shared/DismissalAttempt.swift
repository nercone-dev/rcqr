import SwiftUI

extension View {
    /// Calls `action` when a sheet is swiped down that `interactiveDismissDisabled` keeps open, as the
    /// guidelines ask for a confirmation then. SwiftUI itself does not tell.
    func onDismissalAttempt(_ action: @escaping () -> Void) -> some View {
        background(DismissalAttempt(action: action).accessibilityHidden(true))
    }
}

private struct DismissalAttempt: UIViewControllerRepresentable {
    let action: () -> Void

    func makeUIViewController(context: Context) -> Observer { Observer() }

    func updateUIViewController(_ observer: Observer, context: Context) {
        observer.action = action
    }

    /// Takes the place of the delegate of the sheet, and passes on everything that it is told.
    final class Observer: UIViewController, UIAdaptivePresentationControllerDelegate {
        var action: () -> Void = {}
        private weak var original: (any UIAdaptivePresentationControllerDelegate)?

        override func viewIsAppearing(_ animated: Bool) {
            super.viewIsAppearing(animated)
            guard let sheet = parent?.presentationController, sheet.delegate !== self else { return }
            original = sheet.delegate
            sheet.delegate = self
        }

        func presentationControllerDidAttemptToDismiss(_ sheet: UIPresentationController) {
            original?.presentationControllerDidAttemptToDismiss?(sheet)
            action()
        }

        func presentationControllerShouldDismiss(_ sheet: UIPresentationController) -> Bool {
            original?.presentationControllerShouldDismiss?(sheet) ?? true
        }

        func presentationControllerWillDismiss(_ sheet: UIPresentationController) {
            original?.presentationControllerWillDismiss?(sheet)
        }

        func presentationControllerDidDismiss(_ sheet: UIPresentationController) {
            original?.presentationControllerDidDismiss?(sheet)
        }

        func adaptivePresentationStyle(
            for sheet: UIPresentationController, traitCollection: UITraitCollection
        ) -> UIModalPresentationStyle {
            original?.adaptivePresentationStyle?(for: sheet, traitCollection: traitCollection)
                ?? sheet.presentedViewController.modalPresentationStyle
        }
    }
}
