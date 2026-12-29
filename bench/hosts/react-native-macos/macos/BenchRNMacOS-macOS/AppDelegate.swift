// [macOS]

import SwiftUI
import React
import React_RCTAppDelegate
import ReactAppDependencyProvider

@main
struct BenchRNMacOSApp: App {
  @NSApplicationDelegateAdaptor(AppDelegate.self) var appDelegate

  var body: some Scene {
    // The benchmark window: 800 x 600 points, titled Bench, not resizable.
    Window("Bench", id: "main") {
      ReactNativeView(factory: appDelegate.reactNativeFactory)
        .frame(width: 800, height: 600)
    }
    .defaultSize(width: 800, height: 600)
    .windowResizability(.contentSize)
  }
}

// MARK: - App Delegate

class AppDelegate: NSObject, NSApplicationDelegate {
  private let reactNativeDelegate: ReactNativeDelegate
  let reactNativeFactory: RCTReactNativeFactory

  override init() {
    let delegate = ReactNativeDelegate()
    let factory = RCTReactNativeFactory(delegate: delegate)
    delegate.dependencyProvider = RCTAppDependencyProvider()

    reactNativeDelegate = delegate
    reactNativeFactory = factory
    super.init()
  }
}

// MARK: - React Native Delegate

class ReactNativeDelegate: RCTDefaultReactNativeFactoryDelegate {
  override func sourceURL(for bridge: RCTBridge) -> URL? {
    bundleURL()
  }

  override func bundleURL() -> URL? {
#if DEBUG
    RCTBundleURLProvider.sharedSettings().jsBundleURL(forBundleRoot: "index")
#else
    // Release: the bundle is embedded by the "Bundle React Native code and images" build phase.
    Bundle.main.url(forResource: "main", withExtension: "jsbundle")
#endif
  }
}

// MARK: - React Native SwiftUI View

struct ReactNativeView: NSViewRepresentable {
  let factory: RCTReactNativeFactory

  func makeNSView(context: Context) -> NSView {
    factory.rootViewFactory.view(withModuleName: "BenchRNMacOS")
  }

  func updateNSView(_ nsView: NSView, context: Context) {}
}
