<p align="center">
  <img src="docs/media/banner.png" alt="One renderer for React Native on the desktop. Its own WebGPU-based pipeline draws the whole interface, instead of native views or a full browser engine. A cube with a face for each system: macOS on Metal, Windows on DirectX 12, Linux on Vulkan." width="100%">
</p>

*react-native-gpu-desktop* gives React Native one renderer of its own on the desktop. On macOS, Windows and Linux, a WebGPU-based pipeline written in Rust with [wgpu](https://github.com/gfx-rs/wgpu) draws the app's interface, instead of each system's native views or a full browser engine.

Try the sample app [in your browser](https://uripont.github.io/react-native-gpu-desktop/), or [download it](https://github.com/uripont/react-native-gpu-desktop/releases/latest) for macOS, Windows or Linux. GitHub Actions builds both from the source in this repository. The downloads are not signed or notarized, so your system will warn you: run them at your own risk.

## What's this

Let's assume you want to build an app for every platform (web, mobile, and desktop) from a single codebase. One of the most popular approaches has been [React Native](https://github.com/facebook/react-native). Its main idea is to control native interfaces with web technologies. It started on phones, as a way to build apps like a web app: you write JavaScript in [React](https://github.com/facebook/react), and the app gets each platform's own views and features. You keep React's familiar way of building interfaces, and much of its developer experience, such as seeing an edit in the running app right away, or being able to send Over-the-air (OTA) updates. And, because of its popularity, it comes with a wide ecosystem of libraries that wrap native features, from cameras to payments.

Mobile and the web are well covered. React Native itself runs on iOS and Android, and [React Strict DOM](https://github.com/facebook/react-strict-dom) (or [react-native-web](https://github.com/necolas/react-native-web)) brings the same code to the browser. [Expo](https://github.com/expo/expo) makes it easy to target all three from one project, with the tooling, native modules and builds taken care of. The desktop is arguably the one big missing platform. There are ways to run a React Native app on the desktop, but each comes with its own trade-offs. They fall into two main groups, and a newer third one.

**1. Browser-based.** The app is the web build, running in a browser engine.

| | Pros | Cons |
| --- | --- | --- |
| [Electron](https://github.com/electron/electron) | Ships the same Chromium everywhere, so an app looks and behaves the same on each OS. Largest ecosystem, and proven in production | Every app carries its own browser engine, which costs disk space, memory and startup time |
| [Tauri](https://github.com/tauri-apps/tauri) | Uses the webview already in the OS, so apps are only a few megabytes. Rust backend | A different engine on each OS, so rendering and features vary, with Linux the weakest. Each window still runs a browser engine |

[Electrobun](https://github.com/blackboardsh/electrobun) and [Wails](https://github.com/wailsapp/wails) make a similar trade to [Tauri](https://github.com/tauri-apps/tauri), with TypeScript and Go backends.

**2. Native-based.** React Native mounts each OS's own views and OS looks.

| | Pros | Cons |
| --- | --- | --- |
| [react-native-macos](https://github.com/microsoft/react-native-macos) | Real macOS controls, text input and accessibility, with no browser. Maintained by Microsoft | macOS only, and several versions behind React Native. Most libraries with native code target only iOS and Android |
| [react-native-windows](https://github.com/microsoft/react-native-windows) | The same for Windows, and used in parts of Office | Windows only, with the same version and library gaps. Looks different from the macOS version |

[Expo Desktop](https://github.com/shirakaba/expo-desktop), a community project, brings Expo's tooling to these two. [Legend Spark](https://github.com/LegendApp/legend-spark) builds on it, and adds the desktop features that React Native lacks, such as windows, menus and file access, and a prebuilt app to start without Xcode. It is experimental, and for now it targets macOS, with Windows in preview. Linux has no official equivalent. [Basalt](https://github.com/vincentvella/basalt), an early project, covers all three with native widgets (GTK on Linux).

There is also the question of whether a "native" look is what you want on the desktop. On phones it often is: iOS and Android each have a distinct feel, and people expect apps to follow it. Desktop systems are more fragmented, and years of web apps shipped as desktop apps have made people used to apps with their own look. Many teams would rather have one design for desktop, and one set of bugs, than three. That is a big part of why shipping the same browser engine everywhere is so popular: the app feels native on iOS, on Android and on the web, and as native as Chromium on all three desktops.

**3. Another cross-platform renderer.** The framework draws its own interface, so an app looks much the same everywhere, but none of these were originally made for React.

| | Pros | Cons |
| --- | --- | --- |
| [Flutter](https://github.com/flutter/flutter) | Mature, with a large community, and one codebase for phones, web and desktop | Written in Dart, so no React code carries over. Its controls imitate the native ones |
| [Compose Multiplatform](https://github.com/JetBrains/compose-multiplatform) | Backed by JetBrains, and shares code with Android's Jetpack Compose | Written in Kotlin, so no React code carries over. Desktop apps bundle a Java runtime |
| [GPUI](https://github.com/zed-industries/gpui) | Very fast and light. The Rust framework behind the [Zed](https://github.com/zed-industries/zed) editor, with its own GPU drawing primitives | Written in Rust, so no React code carries over. Before 1.0, so its API still changes |

Connecting React Native to one of these renderers is tricky, but in the last few months it has started to happen. [react-native-gpui](https://github.com/streetwriters/react-native-gpui) does it for GPUI. It is in alpha, but it is the most complete project of this kind. Others draw with [Skia](https://github.com/google/skia) (react-native-linux) or with Flutter's Impeller ([react-native-impeller-platform](https://github.com/blbaker/react-native-impeller-platform)). The [ecosystem page](docs/ecosystem.md) compares them all.

This repository makes a bet similar to [react-native-gpui](https://github.com/streetwriters/react-native-gpui)'s: a fast Rust host that draws everything itself. [GPUI](https://github.com/zed-industries/gpui) is a complete UI framework, with its own elements, layout, state and text. Apps describe their interface in those terms, and GPUI turns it into a small set of primitives, such as rectangles, shadows and glyphs, that it draws on the GPU. It was built for the [Zed](https://github.com/zed-industries/zed) editor, first on macOS, and has grown one platform at a time: Linux in [2024](https://zed.dev/blog/zed-on-linux), Windows in [2025](https://zed.dev/blog/zed-for-windows-is-here), and the browser [in 2026](https://github.com/zed-industries/zed/pull/50228). It only moved out of Zed's repository [in December 2026](https://github.com/zed-industries/zed/pull/68052), and it is still changing quickly. Its approach is to implement the same primitives again on what suits each platform, which gives it close control of each platform, but it means several renderers and sets of shaders to keep in step, and small differences between systems, mostly in text.

Instead, in this repository, there is no UI framework in between, and only one renderer. The changes that React Native produces become drawing commands for [wgpu](https://github.com/gfx-rs/wgpu), the mature Rust library that implements the WebGPU API on top of Metal, DirectX 12 and Vulkan. One painter, one set of shaders and one text engine, written once against that API, draw all three desktops, keeping their looks the same.

<p align="center">
  <img src="docs/media/overview.png" alt="A React Native app, running React, Fabric and Hermes unmodified, flows into the Rust + WebGPU host, which draws the same app on macOS (Metal), Windows (DX12) and Linux (Vulkan)." width="100%">
</p>

The [benchmarks](docs/benchmarks.md) run the same four React apps on representatives of all three groups, and measure each one the same way. One command, `bench/run.sh`, reproduces them.

<p align="center">
  <img src="docs/media/performance.png" alt="Bringing React to the desktop. Bar charts of the same four apps (the React Native template, the Expo template, an animated dashboard and a stress test), from the same source, on Electron, Tauri, Electrobun, React Native for macOS, Windows and Linux, react-native-gpui and react-native-gpu-desktop, best first and colored by group: browser engine, native views or own renderer. Size, startup and memory are averages of the four apps, and the sizes of Tauri, Electrobun and React Native for Windows leave out the browser engine or the Windows App SDK installed on the system, which they use. An outline adds it to their bars: with it, Tauri takes 168 MB on macOS, 953 on Windows and 135 on Linux, Electrobun 254, 1065 and 266, and React Native for Windows 152. react-native-gpu-desktop on macOS: size 9 MB, against 6 to 253 for the others; startup 235 ms, against 248 to 707 for the others; memory 72 MB, against 51 to 167 for the others; slowest stress scene 117 frames per second on the screen, against 60 to 21 for the others. On Windows, on a virtual machine without a GPU: size 11 MB, against 8 to 358 for the others; startup 155 ms, against 117 to 1094 for the others; memory 73 MB, against 70 to 295 for the others; slowest stress scene 20 frames per second on the screen, against 29 to 10 for the others. On Linux: size 15 MB, against 7 to 274 for the others; startup 58 ms, against 88 to 323 for the others; memory 102 MB, against 151 to 446 for the others; slowest stress scene 60 updates per second, against 60 to 36 for the others." width="100%">
</p>

Most of the difference comes from the group. On all three systems, every browser-based option takes longer to start and uses more memory than every other one, and it is also larger once the browser engine is counted. The stress test is more mixed, and depends on the system and on each project.

If you want each system's own controls, the native-based group is the one to pick. But if you would rather have one app that looks the same on every desktop, drawing the interface yourself gives you that without the cost of a browser engine. That makes the third group a promising one for React Native, though it is still very new.

## Status

**It's a proof of concept.** Published to be read, run and borrowed, and not in active development. Apps install it from git: it has tagged versions, but no npm package or support commitment.

It exists to give that third group, arguably the most promising one, one more option. [react-native-gpui](https://github.com/streetwriters/react-native-gpui) builds on [GPUI](https://github.com/zed-industries/gpui), a whole UI framework already proven in the [Zed](https://github.com/zed-industries/zed) editor. This repository builds on [wgpu](https://github.com/gfx-rs/wgpu), a mature graphics library that follows the WebGPU standard, but everything above it, from text editing to scrolling, is written here and is much younger. Both are experimental.

## Start with Expo

The recommended start is a normal [Expo](https://github.com/expo/expo) app. It already runs on iOS, Android and the web, and adding this package makes the same code run on macOS, Windows and Linux too:

```sh
npx create-expo-app@latest my-app --template blank-typescript@sdk-58
cd my-app
npm install --save-dev github:uripont/react-native-gpu-desktop

npx rngpu-start       # run it on the desktop, with live edits
npx rngpu-build-app   # build the desktop app, into dist/desktop
```

There is nothing to configure: the app's name, icon and version come from its `app.json`, and its phone and web builds don't change. Each platform keeps one command:

| Platform | Build | Where |
| --- | --- | --- |
| iOS, Android | `npx expo run:ios`, `npx expo run:android`, or [EAS Build](https://docs.expo.dev/build/introduction/) | as in any Expo app |
| Web | `npx expo export --platform web`, once `npx expo install react-dom react-native-web` has added the web packages | any system |
| macOS | `npx rngpu-build-app` | a Mac |
| Windows | `npx rngpu-build-app` | a Windows PC |
| Linux | `npx rngpu-build-app --platform linux` | a Mac or Linux PC with Docker |

The desktop builds compile native code on your machine, so the first one takes several minutes and needs [a few tools](docs/your-app.md#before-the-first-build). ["Your app on the desktop"](docs/your-app.md) covers those, existing apps, and what works.

## Documentation

| | |
| --- | --- |
| [Getting started](docs/getting-started.md) | Build and run the sample on macOS, check it, and package your own app |
| [Your app on the desktop](docs/your-app.md) | What an app needs, starting from a template, what works, and native libraries |
| [Scope](docs/scope.md) | Goals, non-goals, and what works today |
| [Ecosystem](docs/ecosystem.md) | Every option for one React codebase on desktop, and which to pick |
| [Architecture](docs/architecture.md) | How a React update becomes pixels: the data flow and the module map |
| [Configuration](docs/configuration.md) | Every flag and environment variable |
| [Embedding](docs/embedding.md) | Add native modules in Rust, and draw your own wgpu scene next to React Native UI |
| [Benchmarks](docs/benchmarks.md) | The same app on each way to bring React to the desktop, and one command to measure them |
| [Development](docs/development.md) | Linux, Windows and reproducible builds |

Issues and pull requests are welcome, though replies may be slow ([CONTRIBUTING.md](CONTRIBUTING.md)).

## License

[MIT](LICENSE). Third-party material is listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). React, React Native, Apple, Windows, Linux and the other names and logos shown are trademarks of their owners. This project is not affiliated with or endorsed by Meta or the React Foundation.
