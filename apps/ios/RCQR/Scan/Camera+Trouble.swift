import SwiftUI

extension Camera.Trouble {
    var text: LocalizedStringKey {
        switch self {
        case .inUse: "Another app is using the camera. It comes back when that app is closed."
        case .disabled: "The camera is turned off on this device, by a setting or by whoever manages it."
        case .overloaded: "The camera is paused, as the device is too hot or too busy. It comes back by itself."
        case .failed: "The camera reports a failure. Try again, or restart the device if that does not help."
        }
    }
}
