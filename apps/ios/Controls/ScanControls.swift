import SwiftUI
import WidgetKit

/// What the application offers outside of itself.
@main
struct ScanControls: WidgetBundle {
    var body: some Widget {
        ScanControl()
    }
}

/// Opens the camera to scan, from Control Center, the Lock Screen or the Action button.
struct ScanControl: ControlWidget {
    var body: some ControlWidgetConfiguration {
        StaticControlConfiguration(kind: "dev.nercone.rcqr.scan") {
            ControlWidgetButton(action: ScanIntent()) {
                Label("Scan", systemImage: "qrcode.viewfinder")
            }
        }
        .displayName("Scan")
        .description("Scan with the camera")
    }
}
