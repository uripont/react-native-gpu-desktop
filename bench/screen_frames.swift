// Counts the frames of an app that reach the screen, from outside the app.
//
//   xcrun swiftc -O bench/screen_frames.swift -o /tmp/screen_frames
//   /tmp/screen_frames <pid>... [--display]    prints one line per new frame of the app's window: its time, Unix seconds
//
// ScreenCaptureKit hands over the window's frames, at most at the display's
// rate. Some apps present the same image again, so only one that differs from
// the one before it counts. Needs the permission to record the screen.
import CoreGraphics
import CoreMedia
import Foundation
import ScreenCaptureKit

final class Counter: NSObject, SCStreamOutput {
    private var last = 0

    func stream(_ stream: SCStream, didOutputSampleBuffer sample: CMSampleBuffer, of type: SCStreamOutputType) {
        let all = CMSampleBufferGetSampleAttachmentsArray(sample, createIfNecessary: false) as? [[SCStreamFrameInfo: Any]]
        guard let info = all?.first, let raw = info[.status] as? Int, raw == SCFrameStatus.complete.rawValue else { return }
        guard let image = CMSampleBufferGetImageBuffer(sample) else { return }
        CVPixelBufferLockBaseAddress(image, .readOnly)
        defer { CVPixelBufferUnlockBaseAddress(image, .readOnly) }
        var hash = Hasher()
        for row in 0..<CVPixelBufferGetHeight(image) {
            let start = CVPixelBufferGetBaseAddress(image)! + row * CVPixelBufferGetBytesPerRow(image)
            hash.combine(bytes: UnsafeRawBufferPointer(start: start, count: CVPixelBufferGetWidth(image) * 4))
        }
        let seen = hash.finalize()
        if seen == last { return }
        last = seen
        print(String(format: "%.4f", Date().timeIntervalSince1970))
    }
}

_ = CGMainDisplayID() // connects to the window system, which a command-line tool does not do by itself
setvbuf(stdout, nil, _IOLBF, 0)
// The app's processes: some toolkits show the window from a helper.
let pids = CommandLine.arguments.dropFirst().compactMap { pid_t($0) }
let wholeDisplay = CommandLine.arguments.contains("--display")
let counter = Counter()
var running: SCStream?
Task {
    do {
        var window: SCWindow?
        var display: SCDisplay?
        while window == nil {
            let content = try await SCShareableContent.excludingDesktopWindows(true, onScreenWindowsOnly: true)
            window = content.windows.first { pids.contains($0.owningApplication?.processID ?? 0) && $0.frame.width >= 700 }
            display = content.displays.first
            if window == nil { try await Task.sleep(nanoseconds: 200_000_000) }
        }
        let settings = SCStreamConfiguration()
        settings.width = 800
        settings.height = 600
        settings.pixelFormat = kCVPixelFormatType_32BGRA
        settings.minimumFrameInterval = CMTime(value: 1, timescale: 240)
        settings.queueDepth = 8
        settings.showsCursor = false
        var filter = SCContentFilter(desktopIndependentWindow: window!)
        if wholeDisplay, let display {
            // The same window, but cut out of what the display shows.
            filter = SCContentFilter(display: display, including: [window!])
            settings.sourceRect = window!.frame
        }
        let stream = SCStream(filter: filter, configuration: settings, delegate: nil)
        try stream.addStreamOutput(counter, type: .screen, sampleHandlerQueue: DispatchQueue(label: "frames"))
        try await stream.startCapture()
        running = stream
    } catch {
        FileHandle.standardError.write("\(error)\n".data(using: .utf8)!)
        exit(1)
    }
}
RunLoop.main.run()
