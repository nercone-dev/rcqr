import SwiftUI

/// A short message that is shown for a moment.
struct Notice: Identifiable {
    enum Kind {
        case success, failure
    }

    let id: UUID = UUID()
    let kind: Kind
    let text: LocalizedStringResource

    static func success(_ text: LocalizedStringResource) -> Notice { Notice(kind: .success, text: text) }
    static func failure(_ text: LocalizedStringResource) -> Notice { Notice(kind: .failure, text: text) }
}

/// Shows notices: successes for a moment, and says them to those who do not see them. Failures stay
/// until they were read.
struct NoticeOverlay: ViewModifier {
    @Binding var notice: Notice?

    private var success: Notice? { notice.flatMap { $0.kind == .success ? $0 : nil } }
    private var failure: Notice? { notice.flatMap { $0.kind == .failure ? $0 : nil } }

    func body(content: Content) -> some View {
        content
            .overlay(alignment: .bottom) {
                if let success {
                    Label { Text(success.text) } icon: { Image(systemName: "checkmark.circle") }
                        .font(.subheadline.weight(.medium))
                        .padding(.horizontal, 20)
                        .padding(.vertical, 12)
                        .background(.regularMaterial, in: .capsule)
                        .shadow(radius: 8, y: 2)
                        .padding()
                        .transition(.opacity)
                }
            }
            .animation(.default, value: success?.id)
            // Another notice starts anew, and ends the wait for this one.
            .task(id: success?.id) {
                guard let success else { return }
                AccessibilityNotification.Announcement(String(localized: success.text)).post()
                guard (try? await Task.sleep(for: .seconds(2))) != nil else { return }
                notice = nil
            }
            .alert(
                failure.map { Text($0.text) } ?? Text(verbatim: ""),
                isPresented: Binding { failure != nil } set: { if !$0 { notice = nil } }
            ) {
                Button("OK") {}
            }
            .sensoryFeedback(trigger: notice?.id) { _, _ in
                notice.map { $0.kind == .success ? .success : .error }
            }
    }
}

extension View {
    func notice(_ notice: Binding<Notice?>) -> some View {
        modifier(NoticeOverlay(notice: notice))
    }
}
