import AppKit
import CoreGraphics

let processes = Set(NSRunningApplication.runningApplications(withBundleIdentifier: "org.quickref.desktop")
    .map(\.processIdentifier))
let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID)
    as? [[String: Any]] ?? []
// Match the main window even when permissions prevent reading another app's title.
for window in windows {
    guard let pid = window[kCGWindowOwnerPID as String] as? pid_t, processes.contains(pid),
          window[kCGWindowLayer as String] as? Int == 0,
          let bounds = window[kCGWindowBounds as String] as? NSDictionary,
          let rect = CGRect(dictionaryRepresentation: bounds as CFDictionary),
          rect.width >= 700, rect.height >= 480,
          let number = window[kCGWindowNumber as String] as? Int else { continue }
    print(number)
    exit(0)
}
exit(1)
