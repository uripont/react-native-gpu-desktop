import Combine
import Foundation
import SwiftUI

// The benchmark screen from bench/WORKLOAD.md, as a native SwiftUI window.

extension Color {
    init(hex: UInt32) {
        self.init(
            red: Double((hex >> 16) & 0xFF) / 255,
            green: Double((hex >> 8) & 0xFF) / 255,
            blue: Double(hex & 0xFF) / 255
        )
    }
}

private let benchBackground = Color(hex: 0xF4F5F7)
private let ink = Color(hex: 0x1B1F24)
private let accent = Color(hex: 0x3B6FE0)
private let track = Color(hex: 0xDDE1E7)

struct FeedRow: Identifiable {
    let id: Int
    let date: Date
}

final class BenchModel: ObservableObject {
    @Published var paused = false
    @Published var feed: [FeedRow] = []
    @Published var events = 0
    @Published var uptime = 0
    @Published var peakPercent = 0

    // Written from the per-frame closure; not published, so no re-render per frame.
    var peakRaw = 0.0
    // Per-frame meter updates while running (one per distinct TimelineView date).
    var frames = 0
    private var lastFrameDate: Date?

    let ticker = Timer.publish(every: 1, on: .main, in: .common).autoconnect()

    private var started = false
    private static let timeFormat: DateFormatter = {
        let f = DateFormatter()
        f.dateFormat = "HH:mm:ss"
        return f
    }()

    // Called from .onAppear: the marker goes out on the next main run loop turn,
    // after the first frame has been presented.
    func firstFrameShown() {
        guard !started else { return }
        started = true
        DispatchQueue.main.async {
            print("bench-ready")
            fflush(stdout)
            // The model lives for the whole app run, so a strong capture is fine.
            DispatchQueue.main.asyncAfter(deadline: .now() + 30) {
                print("bench-paused frames=\(self.frames)")
                fflush(stdout)
                self.paused = true
            }
        }
    }

    func recordFrame(_ value: Double, at date: Date) {
        if value > peakRaw { peakRaw = value }
        // Re-evaluations of the body with the same date (e.g. a feed tick) are not new frames.
        guard !paused, date != lastFrameDate else { return }
        lastFrameDate = date
        frames += 1
    }

    func tick(at date: Date) {
        guard !paused else { return }
        events += 1
        uptime += 1
        feed.insert(FeedRow(id: events, date: date), at: 0)
        if feed.count > 12 { feed.removeLast(feed.count - 12) }
        peakPercent = Int((peakRaw * 100).rounded())
    }

    static func time(_ date: Date) -> String {
        timeFormat.string(from: date)
    }
}

struct ContentView: View {
    @ObservedObject var model: BenchModel

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            header
            statCards
            meter
            feed
        }
        .padding(24)
        .frame(width: 800, height: 600, alignment: .topLeading)
        .background(benchBackground.ignoresSafeArea())
        .foregroundColor(ink)
        .onAppear { model.firstFrameShown() }
        .onReceive(model.ticker) { date in model.tick(at: date) }
    }

    private var header: some View {
        HStack {
            Text("Dashboard")
                .font(.system(size: 24, weight: .bold))
            Spacer()
            Button(model.paused ? "Resume" : "Pause") {
                model.paused.toggle()
            }
        }
        .frame(height: 32)
    }

    private var statCards: some View {
        HStack(spacing: 16) {
            card("Events", "\(model.events)")
            card("Rate", String(format: "%.1f", model.uptime > 0 ? Double(model.events) / Double(model.uptime) : 0))
            card("Peak", "\(model.peakPercent)%")
            card("Uptime", "\(model.uptime) s")
        }
    }

    private func card(_ label: String, _ value: String) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(label)
                .font(.system(size: 12))
            Text(value)
                .font(.system(size: 20, weight: .bold))
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(12)
        .background(Color.white, in: RoundedRectangle(cornerRadius: 8))
    }

    // Recomputed every frame from the frame date; stops when paused.
    private var meter: some View {
        TimelineView(.animation(paused: model.paused)) { context in
            let t = context.date.timeIntervalSinceReferenceDate
            let fraction = 0.5 + 0.5 * sin(t * 2 * Double.pi / 2)
            let _ = model.recordFrame(fraction, at: context.date)
            VStack(alignment: .leading, spacing: 6) {
                GeometryReader { geo in
                    ZStack(alignment: .leading) {
                        RoundedRectangle(cornerRadius: 6).fill(track)
                        RoundedRectangle(cornerRadius: 6)
                            .fill(accent)
                            .frame(width: geo.size.width * fraction)
                    }
                }
                .frame(height: 12)
                Text("\(Int((fraction * 100).rounded()))%")
                    .font(.system(size: 14))
            }
        }
    }

    private var feed: some View {
        VStack(alignment: .leading, spacing: 4) {
            ForEach(model.feed) { row in
                Text("Event \(row.id) · \(BenchModel.time(row.date))")
                    .font(.system(size: 14))
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(8)
                    .background(Color.white, in: RoundedRectangle(cornerRadius: 6))
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        .clipped()
    }
}

@main
struct BenchSwiftUIApp: App {
    @StateObject private var model = BenchModel()

    var body: some Scene {
        WindowGroup("Bench") {
            ContentView(model: model)
                .frame(width: 800, height: 600)
        }
        .windowResizability(.contentSize)
    }
}
