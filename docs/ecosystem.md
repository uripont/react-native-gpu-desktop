# The ecosystem: options for shipping one React codebase on desktop

As of December 2026, most teams shipping a product should choose another host. Consider how much code you can share, how closely the desktops need to match and what you can spend on downloads, startup time, memory and idle CPU.

## Which should I pick?

- For a **web-first product** shipping soon, choose Electron for consistent rendering or Tauri if size and memory matter more and you can accept webview differences.
- For an **existing React Native app**, try react-native-gpui first. It is the most complete of the new hosts, though still in alpha. For a single OS, react-native-macos and react-native-windows have the longest track records.
- For **native widgets**, choose react-native-macos, react-native-windows or Basalt.
- If you can **leave React**, consider Flutter or Compose Multiplatform for consistency, or a Rust toolkit such as GPUI, Slint or Dioxus for the smallest footprint.
- To **study a compositor or embed one in Rust**, start with this repo. Expect to do the platform work yourself.

## Web runtimes

`react-native-web` or React Strict DOM maps React Native components to the DOM. [Electron](https://www.electronjs.org/) bundles Chromium and Node, giving it the largest download and ecosystem. [Tauri](https://tauri.app/) uses Rust and each system's webview (WKWebView, WebView2 or WebKitGTK). Linux is its weakest platform.

[Electrobun](https://github.com/blackboardsh/electrobun) and [Wails](https://wails.io/) pair system webviews with TypeScript and Go respectively. Electrobun can bundle CEF for consistent rendering, bringing its size closer to Electron's.

## React Native hosts

Microsoft's [react-native-macos](https://github.com/microsoft/react-native-macos) and [react-native-windows](https://github.com/microsoft/react-native-windows) give you native text, input and accessibility. Each has its own renderer. Most React Native libraries target iOS and Android.

[Expo Desktop](https://github.com/shirakaba/expo-desktop) generates both native projects. [Legend Spark](https://github.com/LegendApp/legend-spark) adds windows, menus, shortcuts, files, updates, library patches and a prebuilt runner that starts new apps without Xcode. It supports Apple Silicon Macs. Windows is in preview and Linux is unsupported.

Newer hosts keep Fabric and Hermes but replace the mounting layer.

- [react-native-gpui](https://github.com/streetwriters/react-native-gpui) uses Zed's GPUI and aims to provide a CLI, multiple windows, menus, a tray and native modules.
- [Basalt](https://github.com/vincentvella/basalt) uses AppKit, GTK4 and Win32 with Direct2D. Widgets look different across systems.
- [react-native-linux](https://github.com/react-native-linux/react-native-linux) draws through Skia and Vulkan on Wayland.
- [react-native-impeller-platform](https://github.com/blbaker/react-native-impeller-platform) uses Flutter's Impeller.

## Beyond React Native

[GPUIX](https://github.com/remorses/gpuix) runs React on GPUI with its own elements. You can reuse logic, but React Native components and libraries do not carry over. Flutter uses Dart and Compose Multiplatform uses Kotlin. Neither they nor the Rust toolkits reuse React code.

## Comparison

"Keeps from RN" means what is React Native's own code. Maturity is a rough read of each project's README and release history.

| Option | Keeps from RN | Who draws | Desktops | Maturity |
| --- | --- | --- | --- | --- |
| Electron + react-native-web | nothing (DOM) | Chromium | all | production |
| Tauri + react-native-web | nothing (DOM) | each OS's webview | all | production |
| Electrobun, Wails | nothing (DOM) | system webview or CEF | all | v1 (Electrobun), v3 (Wails) |
| react-native-macos | Hermes, Fabric | AppKit views | macOS | maintained by Microsoft |
| react-native-windows | Hermes, Fabric | Windows composition + Direct2D | Windows | maintained by Microsoft, used in parts of Office |
| Expo Desktop, Legend Spark | Hermes, Fabric (react-native-macos and -windows) | as the two above | macOS, Windows | community; Legend Spark is experimental, with Windows in preview |
| Basalt | Hermes, Fabric | native widgets | macOS, Windows, Linux | early |
| react-native-gpui | Hermes, Fabric | GPUI | macOS, Windows, Linux | alpha |
| react-native-linux | Hermes, Fabric | Skia | Linux | pre-alpha |
| react-native-impeller-platform | Hermes, Fabric | Impeller | macOS, Windows, Linux | 0.0.1 |
| **react-native-gpu-desktop** | Hermes, Fabric, unmodified | own wgpu compositor | macOS, Windows, Linux; Windows tested only without a GPU | proof of concept |
| GPUIX | nothing (React reconciler) | GPUI | GPUI's | experimental |
| Flutter, Compose Multiplatform | nothing | own engine (Impeller, Skia) | all | production |

## Where this repo fits

This proof of concept pairs [unmodified Fabric](scope.md) with a Rust compositor. [App scenes](embedding.md#a-scene-provider) share its wgpu device, so the host can compose a 3D view and the UI in one pass. Headless screenshots follow the same paint path as the window. See the [benchmarks](benchmarks.md) for startup, size and idle CPU measurements.

Check [missing desktop features](your-app.md#what-is-missing) and [native library support](your-app.md#native-libraries) before committing to it. [Testing](development.md#what-has-been-checked) covered one Linux desktop with an AMD GPU and a Windows VM without a GPU. The project has no npm release, active development or commitment to fixes.
