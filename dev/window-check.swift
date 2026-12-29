// The mouse, the keyboard and the window of dev/window-check.mjs on macOS:
//   window-check <process id> <step>...
// It is the system's own input, so each event is sent only while the app is in
// front and, for the mouse, while its window is what the pointer is over. It
// needs the Accessibility and Screen Recording permissions.
import AppKit

let arguments = CommandLine.arguments
let pid = pid_t(arguments[1])!
func fail(_ message: String) -> Never {
  FileHandle.standardError.write(Data("\(message)\n".utf8))
  exit(1)
}

let listed = CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as! [[String: Any]]
let own = listed.filter { $0[kCGWindowOwnerPID as String] as? pid_t == pid && $0[kCGWindowLayer as String] as? Int == 0 }
let frames = own.map { ($0[kCGWindowNumber as String] as! Int, CGRect(dictionaryRepresentation: $0[kCGWindowBounds as String] as! CFDictionary)!) }
guard let (window, frame) = frames.max(by: { $0.1.width * $0.1.height < $1.1.width * $1.1.height }) else { fail("no window") }
let titleBar = NSWindow.frameRect(forContentRect: .zero, styleMask: [.titled]).height

let app = AXUIElementCreateApplication(pid)
func attribute(_ element: AXUIElement, _ name: String) -> AXUIElement {
  var value: CFTypeRef?
  let status = AXUIElementCopyAttributeValue(element, name as CFString, &value)
  guard status == .success, let value else { fail("no \(name): \(status.rawValue)") }
  return value as! AXUIElement
}
var main: AXUIElement { attribute(app, kAXMainWindowAttribute) }

let source = CGEventSource(stateID: .hidSystemState)
var pointer = CGPoint.zero

/// Brings the app to the front, and ends the check if it does not get there.
func front() {
  for _ in 0..<40 {
    if NSWorkspace.shared.frontmostApplication?.processIdentifier == pid { return }
    AXUIElementSetAttributeValue(app, kAXFrontmostAttribute as CFString, kCFBooleanTrue)
    RunLoop.current.run(until: Date() + 0.05)
  }
  fail("the app does not come to the front")
}
/// Ends the check unless the pointer is over the app. The window list cannot
/// tell: the Dock has an invisible window over the whole screen.
func over() {
  var element: AXUIElement?
  var owner: pid_t = 0
  AXUIElementCopyElementAtPosition(AXUIElementCreateSystemWide(), Float(pointer.x), Float(pointer.y), &element)
  if let element { AXUIElementGetPid(element, &owner) }
  guard owner == pid else {
    fail("another app is under the pointer: \(NSRunningApplication(processIdentifier: owner)?.localizedName ?? "none")")
  }
}
func mouse(_ type: CGEventType, clicks: Int64 = 0) {
  front()
  over()
  let event = CGEvent(mouseEventSource: source, mouseType: type, mouseCursorPosition: pointer, mouseButton: .left)!
  event.setIntegerValueField(.mouseEventClickState, value: clicks)
  event.post(tap: .cghidEventTap)
}
func type(_ text: String) {
  for down in [true, false] {
    front()
    let event = CGEvent(keyboardEventSource: source, virtualKey: 0, keyDown: down)!
    event.flags = []
    event.keyboardSetUnicodeString(stringLength: text.utf16.count, unicodeString: Array(text.utf16))
    event.post(tap: .cghidEventTap)
  }
}

var clicks: Int64 = 0
for step in arguments.dropFirst(2) {
  let words = step.split(separator: " ", maxSplits: 1).map(String.init)
  let rest = words.count > 1 ? words[1] : ""
  let numbers = rest.split(separator: " ").compactMap { Double($0) }
  switch words[0] {
  case "move":
    pointer = CGPoint(x: frame.minX + numbers[0], y: frame.minY + titleBar + numbers[1])
    clicks = 0
    mouse(.mouseMoved)
  case "click":
    clicks += 1
    mouse(.leftMouseDown, clicks: clicks)
    mouse(.leftMouseUp, clicks: clicks)
  case "wheel":
    let event = CGEvent(scrollWheelEvent2Source: source, units: .line, wheelCount: 1, wheel1: -3, wheel2: 0, wheel3: 0)!
    front()
    over()
    event.post(tap: .cghidEventTap)
  case "type":
    for character in rest {
      type(String(character))
      usleep(30_000)
    }
  case "resize":
    var size = CGSize(width: numbers[0], height: numbers[1] + titleBar)
    AXUIElementSetAttributeValue(main, kAXSizeAttribute as CFString, AXValueCreate(.cgSize, &size)!)
  case "color":
    let file = NSTemporaryDirectory() + "window-check-\(pid).png"
    let capture = try! Process.run(URL(fileURLWithPath: "/usr/sbin/screencapture"), arguments: ["-x", "-o", "-l\(window)", file])
    capture.waitUntilExit()
    guard let data = FileManager.default.contents(atPath: file), let image = NSBitmapImageRep(data: data)?.cgImage else { fail("no picture of the window") }
    try? FileManager.default.removeItem(atPath: file)
    let scale = Double(image.width) / frame.width
    let at = CGPoint(x: numbers[0] * scale, y: (titleBar + numbers[1]) * scale)
    // The picture is in the display's colours: drawing its pixel converts it.
    var pixel = [UInt8](repeating: 0, count: 4)
    let context = CGContext(
      data: &pixel, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 4,
      space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    context.draw(image.cropping(to: CGRect(origin: at, size: CGSize(width: 1, height: 1)))!, in: CGRect(x: 0, y: 0, width: 1, height: 1))
    print(pixel[0..<3].map(String.init).joined(separator: ","))
  case "close":
    AXUIElementPerformAction(attribute(main, kAXCloseButtonAttribute), kAXPressAction as CFString)
  default:
    fail("unknown step \(step)")
  }
  usleep(60_000)
}
