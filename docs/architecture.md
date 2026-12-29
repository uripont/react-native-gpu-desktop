# Architecture

## What this repository implements

[`package/`](../package/) supplies the desktop mounting layer and native modules for React Native. Fabric still owns the shadow tree, Yoga layout and the diff between commits. The Rust shell turns those diffs into a retained tree, draws it with wgpu and routes window input back through Fabric's event emitters.

The host builds Fabric from the app's own `react-native` package without the iOS or Android code. Fabric and Hermes's JSI require C++ subclasses and template instantiations. [The Fabric host](../package/fabric/src/) and [the Hermes shim](../package/shell/src/hermes/shim.cpp) handle those and expose a C ABI to Rust.

[`metro-overrides.js`](../package/js/metro-overrides.js) redirects imports to [desktop implementations](../package/js/libraries/). Unlisted libraries bundle as for iOS. [`turbo_modules.cpp`](../package/fabric/src/turbo_modules.cpp) handles NativeAnimated and microtasks in C++ and passes other module names to [`prelude.js`](../package/js/prelude.js) and the Rust modules. The prelude stubs out mobile services such as the status bar.

## Data flow

1. **Bundle.** [`bundle-metro.mjs`](../package/js/bundle-metro.mjs) runs Metro over the app's entry, then `hermesc` compiles the result to Hermes bytecode (`app-fabric.hbc`). Metro also reports which optional parts of the shell the app's modules use ([`uses.js`](../package/js/uses.js)), and the packager leaves out the rest ([configuration](configuration.md#desktop-in-an-apps-packagejson)). The source positions are in `app-fabric.hbc.map`, beside the bytecode and not in the app, so a release build's stack traces show addresses. The Linux build compiles the bytecode in Docker, without that map.
2. **Startup.** The window and screenshot runners share [`app/boot.rs`](../package/shell/src/app/boot.rs). It creates `JsRuntime` without evaluating the bundle, starts `FabricHost` to install the UI manager, then sets the dimensions and script URL.
3. **Evaluation.** Hermes runs the host prelude before React Native's JavaScript. Calls to Rust native modules arrive as JSON. After evaluation, the runner starts the surface and drains microtasks. `wait_mount` pumps the runtime for up to 5 seconds while waiting for the first mount.
4. **Fabric C++ core.** [`fabric_host.cpp`](../package/fabric/src/fabric_host.cpp) keeps React Native's shadow tree, runs Yoga layout, and diffs each commit into mounting mutations. [`mount.cpp`](../package/fabric/src/mount.cpp) turns those into flat records. Text and image sizes come back through [`TextLayoutManager.cpp`](../package/fabric/src/TextLayoutManager.cpp) and [`ImageManager.cpp`](../package/fabric/src/ImageManager.cpp).
5. **C ABI.** The mutations cross [`rngpu_fabric.h`](../package/fabric/src/rngpu_fabric.h) into [`fabric/ffi.rs`](../package/shell/src/fabric/ffi.rs). [`fabric/wire.rs`](../package/shell/src/fabric/wire.rs) decodes each `RnGpuMutation` into an owned value from [`fabric/mutation.rs`](../package/shell/src/fabric/mutation.rs).
6. **Retained tree.** [`fabric/mod.rs`](../package/shell/src/fabric/mod.rs) (`FabricState`) applies the mutations to a node arena keyed by tag. It also holds input and focus state.
7. **Flatten.** [`scene/flatten.rs`](../package/shell/src/scene/flatten.rs) walks the arena into a `PaintList` ([`scene/paint.rs`](../package/shell/src/scene/paint.rs)). The list holds quads, shaped text, images, hit rects, webview slots and GPU viewport slots. Gradients and opacity groups are worked out in [`scene/gradient.rs`](../package/shell/src/scene/gradient.rs) and [`scene/groups.rs`](../package/shell/src/scene/groups.rs). Text shaping and its cache are in [`text/cache.rs`](../package/shell/src/text/cache.rs). Steady-state animation patches only the leaves in place.
8. **Paint.** [`paint/painter.rs`](../package/shell/src/paint/painter.rs) records the wgpu work. The quad, image and glyph pipelines share transforms and rounded clips in [`common.wgsl`](../package/shell/src/paint/common.wgsl). [`paint/groups.rs`](../package/shell/src/paint/groups.rs) composites opacity groups and [`viewport/compositor.rs`](../package/shell/src/viewport/compositor.rs) composites viewport textures.
9. **Surface.** wgpu (Metal, DX12 or Vulkan) presents to the window surface. [`app/window.rs`](../package/shell/src/app/window.rs) runs this loop with Fifo presentation. [`paint/capture.rs`](../package/shell/src/paint/capture.rs) reads pixels back for the headless PNG path.

**Events flow back.** A winit event reaches [`app/window.rs`](../package/shell/src/app/window.rs). [`input/winit_events.rs`](../package/shell/src/input/winit_events.rs) translates keys and wheel deltas into the runner's own vocabulary. The runner hit-tests the last frame's `HitRect`s ([`input/hit.rs`](../package/shell/src/input/hit.rs)), then calls `FabricHost::dispatch_touch`, `dispatch_text`, `dispatch_component_event` or `dispatch_scroll` in `ffi.rs`. Those enter the Fabric event emitters in C++, which call the JS handlers. The runner then drains microtasks. Any state change that follows shows up as mutations on the next commit.

### Rendering rules

**Measurement and painting share the same fonts.** The shell tries the app's fonts in `Resources/fonts` first. If the app supplies none, macOS uses San Francisco, Windows uses Segoe UI and Linux packages include [Inter](../package/assets/fonts/). On macOS, both shaping and painting use the requested weight on the variable font's `wght` axis. The shell scans installed fonts only for missing characters or families, or when it cannot load a default font.

**Colour and opacity.** The painter takes sRGB colours with straight alpha. Its target is `Bgra8Unorm`, so translucent colours blend in sRGB. For a view with overlapping children, the painter draws the group into a separate texture with premultiplied alpha, then applies the group's opacity once. Masked views also use groups. All groups in a frame share one texture.

**Text and images.** [`glyphs.rs`](../package/shell/src/paint/glyphs.rs) uses swash to rasterise glyphs into separate atlases for shapes and colour emoji. For react-native-svg, [`fabric/svg.rs`](../package/shell/src/fabric/svg.rs) keeps individual elements in the retained tree. The outer `<svg>` paints as one image. [`paint/images/svg.rs`](../package/shell/src/paint/images/svg.rs) parses the markup once with usvg and rasterises it at the displayed size with resvg.

## Module map

### `package/shell/src/` (crate `rngpu-shell`)

Files named `*_off.rs` stand in for disabled features alongside the implementations they replace.

| Folder | Responsibility |
| --- | --- |
| [Root](../package/shell/src/) | `lib.rs` loads the bundle and selects the window or screenshot runner. The root also holds the stock binary, CLI, asset paths, accessibility tree, development loop and webview interface. |
| [`app/`](../package/shell/src/app/) | Both runners share startup and the frame loop. `frame.rs` runs host animations and JavaScript frame callbacks before painting. |
| [`fabric/`](../package/shell/src/fabric/) | The shell decodes and applies mutations here. Component commands and NativeAnimated updates also change the retained tree here. |
| [`hermes/`](../package/shell/src/hermes/) | `JsRuntime` wraps the Hermes backend. ICU4X supplies Unicode operations for JavaScript's `String` and `Date`. |
| [`input/`](../package/shell/src/input/) | Input handlers manage hit testing, activation, focus, scrolling, text editing, undo history, input methods and selection. Hover tracking stays in React Native's C++ `PointerEventsProcessor`. |
| [`native/`](../package/shell/src/native/) | `mod.rs` defines the module interface and callback queue. Implementations cover system APIs, networking, files, storage, secrets and SQLite. |
| [`native/intl/`](../package/shell/src/native/intl/) | [`intl.js`](../package/js/intl.js) reads the options. ICU4X handles numbers, dates, plurals, lists and collation here. |
| [`paint/`](../package/shell/src/paint/) | The painter selects the GPU, prepares pipelines and buffers, draws layers with WGSL shaders and reads back pixels for capture. |
| [`paint/images/`](../package/shell/src/paint/images/) | The image pipeline resolves URIs, downloads and decodes images, rasterises SVG and evicts least recently used textures over budget. |
| [`platform/`](../package/shell/src/platform/) | `mod.rs` exports the OS-specific functions. macOS and Linux share `unix.rs`. Windows and Linux share window creation and link forwarding in `window.rs` and `instance.rs`. |
| [`platform/macos/`](../package/shell/src/platform/macos/) | AppKit handles window creation, accessibility, input methods and incoming links. This folder also holds the WKWebView provider. |
| [`scene/`](../package/shell/src/scene/) | The scene builder determines paint order, gradients and opacity groups. `widgets.rs` draws Switch, ActivityIndicator, scrollbars, the caret, selection and focus ring. |
| [`testing/`](../package/shell/src/testing/) | The binary includes a headless driver, the `--click` helper, environment variable hooks and an opt-in window probe. |
| [`text/`](../package/shell/src/text/) | The host loads fonts, shapes and measures paragraphs with cosmic-text and caches them across commits. |
| [`viewport/`](../package/shell/src/viewport/) | The compositor draws textures supplied by the registered scene provider. An unclaimed viewport draws nothing. |

### `package/fabric/src/`

| Folder | Responsibility |
| --- | --- |
| [Root](../package/fabric/src/) | `fabric_host.cpp` starts the scheduler on JSI. [`components.cpp`](../package/fabric/src/components.cpp) registers component descriptors and falls back to View for unknown native components. `c_api.cpp` implements the C ABI. `fabric_host_internal.h` is private to the C++ host. |
| [`include/react/renderer/textlayoutmanager/`](../package/fabric/src/include/react/renderer/textlayoutmanager/) | The host's `TextLayoutManager.h` comes first on the include path and replaces React Native's header. |

[`CMakeLists.txt`](../package/fabric/CMakeLists.txt) substitutes the host's text and image managers for React Native's. Layout uses the same text shaper as painting, and Rust reads natural image dimensions from the image header. [`package/shell/build.rs`](../package/shell/build.rs) links Hermes, Fabric and glog.

On Windows, CMake uses the static runtime (`/MT`) and disables two-phase lookup (`/Zc:twoPhase-`) for `TextInputShadowNode.cpp` and the five host sources that include its types. It strips `#pragma mark` lines from copies of `NativeDOM.h` and `NativeDOM.cpp` because MSVC rejects a backtick in them (C2018).

### Top-level folders

| Folder | Responsibility |
| --- | --- |
| [`package/`](../package/) | Apps install this library. Alongside `shell/` and `fabric/`, `js/` contains the JavaScript bindings, `tools/` builds and packages apps, and `assets/` supplies Inter. |
| [`examples/`](../examples/) | `sample-app/` includes the embedder in `desktop/`. `libraries/` exercises integrations and `webgpu-cube/` draws the same cube in a browser. |
| [`bench/`](../bench/) | `run.sh` runs the [benchmarks](benchmarks.md) across hosts. |
| [`dev/`](../dev/) | Scripts set up the repository, build desktop apps and run the [checks](#testing). |
| [`docs/`](./) | Documentation and images live here. |
| `references/` | Build scripts populate this uncommitted directory with Hermes and glog sources and builds. |

## Threading and ownership

Hermes, Fabric, layout, mounting and painting run on the main thread. During startup on macOS and Windows, a worker can open the GPU device while the app loads. With a scene provider, GPU setup stays on the main thread. On macOS, AppKit opens the window during launch while the shell prepares Metal pipelines and fonts.

Requests, sockets and image downloads run on worker threads. They send results through [one queue](../package/shell/src/native/mod.rs) that wakes the window. The main thread drains it.

**Release every borrow of `FabricState` before calling the host.** The Fabric executor runs work immediately and pulls mounts within the same `rngpu_*` call. Callbacks borrow the state mutably, so an outstanding borrow causes a panic.

- `Shared` in `app/boot.rs` owns the `FabricHost`, the `JsRuntime`, the `Painter`, and the wgpu device and queue. Its field order is the drop order, so the host stops before the Hermes runtime is destroyed.
- `JsRuntime` in [`hermes/mod.rs`](../package/shell/src/hermes/mod.rs) owns the Hermes backend ([`hermes/backend.rs`](../package/shell/src/hermes/backend.rs)). `FabricHost` in `fabric/ffi.rs` holds the C++ host's handle and an `Rc` to `FabricState`. Neither `JsRuntime` nor `FabricHost` is `Send` or `Sync`.

## Extension seams

The [sample embedder](../examples/sample-app/desktop/) registers native modules and a scene provider before calling `run`. See [embedding](embedding.md) for the application code.

- **Native modules.** [`native_module::register`](../package/shell/src/native/mod.rs) adds a Rust module or replaces a built-in one. JavaScript looks it up with `TurboModuleRegistry.get`.
- **Scene providers.** A [`SceneProvider`](../package/shell/src/viewport/scene_provider.rs) draws into `GPUViewport` on the host's wgpu device. Provider messages reach JavaScript as `RNGPUSceneMessage`. Key, wheel and blur events arrive as `RNGPUSceneInput`.
- **Webviews.** [`WebContentProvider`](../package/shell/src/webview.rs) has one implementation, [WKWebView](../package/shell/src/platform/macos/wkwebview.rs). The macOS packager enables `webview-system` when needed. The overlay sits above the wgpu surface, so the host cannot draw over it. Other platforms and plain `cargo build` show only the background.

## Testing

- **Unit tests.** `npm test` typechecks the sample, checks feature detection and runs the shell and sample Rust tests. Fabric, scene and input tests need no GPU, window or Hermes.
- **Headless rendering.** `shell app.hbc --screenshot out.png` uses the window's paint path. The runner waits for remote images and supports clicks, typing and wheel input.
- **Integration.** `npm run test:platform` exercises networking, remote images, device APIs and the sample's native module from JavaScript. Other [development checks](development.md#checks) cover libraries, gestures, Fast Refresh and real windows.
- **Viewport acceptance.** [`dev/acceptance-macos.sh`](../dev/acceptance-macos.sh) runs the sample binary. Its [`acceptance.rs`](../examples/sample-app/desktop/src/acceptance.rs) reads `RNGPU_VIEWPORT_TEST=1` and uses `Registration::headless` to drive Fabric input and check GPU pixels. The shell itself ignores that variable. The script requires `ALL PASS` in the log.
- **CI.** [Continuous integration](development.md#continuous-integration) covers macOS and Linux. Windows checks run manually in a VM.

## Known limits

See [scope](scope.md) for platform coverage and non-goals.

- **Intl.** `Intl.Segmenter` and `Intl.DisplayNames` are missing. See [app compatibility](your-app.md#what-is-missing).
- **Images.** The decoder supports PNG, JPEG, WebP and GIF. An animated GIF falls back to its first frame if it exceeds the byte cap. SVG requires the `svg` feature, which the packager enables for apps that use it. An `<image>` inside an SVG can only load a `data:` URI.
- **Hermes.** The default build links the lean VM, which evaluates only bytecode. Evaluating plain JavaScript requires `RNGPU_HERMES_FULL` at build time ([`build.rs`](../package/shell/build.rs)).
- **Redraws.** Even when the scene builder patches only a few leaves, the [painter](../package/shell/src/paint/painter.rs) redraws the whole frame because it has to fill the window texture again.
- **Window size.** The single window opens at the size in the app's `package.json` or at 1024×720 and follows resizes and scale changes. The [options](../package/shell/src/cli.rs) `--size`, `--scale` and `--click` apply only to `--screenshot`.
