# Scope

## Status

This proof of concept is not in active development. It has tagged versions but no npm package, support commitment or roadmap. Fixes may land on `main`.

## Why it exists

Can one React codebase run on the web, phones and desktops, look the same everywhere and still be small and fast?

The project treats macOS, Linux and Windows as one desktop target. It uses a single GPU renderer across all three. The [ecosystem comparison](ecosystem.md) covers the trade-offs of other approaches.

## Goals

1. **Keep React Native's contract.** The host uses React Native 0.86 to 0.89 from npm. The sample runs both React Strict DOM and plain React Native on Fabric. Metro swaps a few JavaScript modules at bundle time. On Windows the build removes `#pragma mark` lines that MSVC rejects from copies of two files.
2. **Draw the same pixels on every desktop.** One renderer handles text, images, styling and scrolling. The comparison remains incomplete because Windows has only been checked with software rendering.
3. **Keep startup, size and idle costs low.** The host draws only when something changes and paces frames on vsync. On an M1 Pro, the [benchmark](benchmarks.md) dashboard started in 246 ms, occupied 9.4 MB and used no measurable CPU while idle. SwiftUI and GPUI started sooner and cost less per frame.
4. **Draw React Native UI over an app's own GPU content.** The [sample app](../examples/sample-app/desktop/) draws a cube and checks the pixels in its acceptance test. The app supplies the scene through a `SceneProvider` that renders into `GPUViewport` on the host's wgpu device.

![Fabric sends mounting transactions to the Rust host. The host draws the UI and the app's GPU scene together and sends events back to Fabric.](media/architecture.png)

## Non-goals

- A complete desktop platform is out of scope. Apps have one window, without menus, a tray or drag and drop. Third-party native modules have no autolinking or codegen.
- The project leaves out Skia, Lottie, maps, camera, video, audio and push notifications.
- It keeps Fabric and leaves the existing iOS and Android mounting layers alone.
- It does not provide a browser. Apps can embed web content on macOS only.

## What exists today

| Area | State |
| --- | --- |
| Components | The host supports [most core components](your-app.md#what-works), `GPUViewport` and, on macOS, `WebView`. |
| Styling | The renderer supports borders, shadows, rounded clipping, opacity, 2D transforms and app fonts. |
| Input | Apps receive pointer, touch, wheel and keyboard input. The host supports input methods and keyboard focus traversal. |
| Accessibility | AccessKit exposes React Native accessibility props. This was checked through the macOS AX API. |
| Runtime | Hermes runs React Native's JavaScript environment from bytecode compiled at build time. |
| Native modules | Apps can [add Rust modules](embedding.md#native-modules-in-rust) alongside networking, remote images and device APIs. |
| Testing | [Checks](architecture.md#testing) cover host logic, headless rendering, native APIs and real windows. There is no Windows CI. |
| macOS | Builds and runs have been verified on Apple Silicon. |
| Linux | Docker builds cover x86_64 and arm64. Windowed runs cover sway (Wayland, AMD GPU) and X11. GNOME and KDE are untested. |
| Windows | The MSVC x64 build ran in a VM on WARP, the software renderer. It has not run on a physical GPU. |
