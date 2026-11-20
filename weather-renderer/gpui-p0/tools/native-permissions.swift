// Read-only permission probe: deliberately does not request or change permissions.
import AppKit
import ApplicationServices
import CoreGraphics
let report: [String: Any] = [
    "accessibilityTrusted": AXIsProcessTrusted(),
    "screenCaptureAllowed": CGPreflightScreenCaptureAccess(),
    "screens": NSScreen.screens.map { ["width": $0.frame.width, "height": $0.frame.height, "scale": $0.backingScaleFactor] },
    "note": "False permissions block native automation/capture; no permission prompt was requested."
]
let data = try JSONSerialization.data(withJSONObject: report, options: [.prettyPrinted, .sortedKeys])
print(String(data: data, encoding: .utf8)!)
