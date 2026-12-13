import CoreGraphics
import Foundation
let args = CommandLine.arguments
let x = Double(args[1])!, y = Double(args[2])!, text = args[3]
let src = CGEventSource(stateID: .hidSystemState)
let p = CGPoint(x: x, y: y)
for type in [CGEventType.leftMouseDown, .leftMouseUp] {
    CGEvent(mouseEventSource: src, mouseType: type, mouseCursorPosition: p, mouseButton: .left)!.post(tap: .cghidEventTap)
    usleep(80_000)
}
usleep(300_000)
for ch in text {
    let units = Array(String(ch).utf16)
    for down in [true, false] {
        let e = CGEvent(keyboardEventSource: src, virtualKey: 0, keyDown: down)!
        e.keyboardSetUnicodeString(stringLength: units.count, unicodeString: units)
        e.post(tap: .cghidEventTap)
        usleep(30_000)
    }
}
