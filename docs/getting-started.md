# Getting started

The sample app opens on **GPU viewport**: drag or press **Rotate**, pause the cube, resize it, or unmount and remount it. **Activity** exercises React updates, images, text input and scrolling with a sample feed.

<p align="center">
  <img src="media/screenshots/viewport.png" alt="The GPU viewport tab: a cube rendered by the application on the compositor's device, next to React Native controls" width="49%">
  <img src="media/screenshots/activity.png" alt="The Activity tab: stat cards, a text input and a feed, all React Native components painted by the host" width="49%">
</p>

This page covers macOS, the reference platform. For Linux and Windows, see [Development](development.md).

## Prerequisites (macOS)

Verified on Apple Silicon with macOS 26 and Xcode 26.2. Intel Macs and non-default Homebrew prefixes are untested. The scripts find Homebrew through `brew --prefix`, and `RNGPU_HOMEBREW_PREFIX` overrides that.

Install Xcode 26.x, Node.js 24 (`.nvmrc`), git and [rustup](https://rustup.rs). The first `cargo` invocation installs Rust 1.97.1, rustfmt and clippy. Xcode's command-line tools alone are untested.

Install CMake 3.24+ and the other build dependencies with Homebrew.

```sh
brew install cmake ninja folly boost double-conversion fmt
```

## Set up

Run setup from the root of a fresh clone.

```sh
npm run setup
```

[`dev/setup.sh`](../dev/setup.sh) reports missing prerequisites but checks only Node's version. It installs the sample's dependencies, builds Hermes and glog in `references/` and builds Fabric in `package/fabric/build/`. Reruns skip completed steps.

Compiling Hermes from source takes time. Set `CMAKE_BUILD_PARALLEL_LEVEL` to limit parallel jobs or `RNGPU_REFERENCES_DIR` before setup to share Hermes and glog across checkouts.

If you already built Hermes on macOS with 4 MiB heap segments, run `package/tools/build-hermes.sh` once to get the smaller heap, using the same `RNGPU_REFERENCES_DIR`. The next app build links the updated VM.

## Build and run

```sh
npm run build:macos
open dist/macos/RNGpuDesktop.app
```

The build bundles `examples/sample-app/` with Metro and `hermesc`. The sample uses [its own Rust binary](embedding.md) and is signed ad hoc. The build uses `PROFILE=fast`, which skips fat LTO and produces a larger binary. For a release build, run [`dev/build-desktop-macos.sh`](../dev/build-desktop-macos.sh) without `PROFILE`.

## Check it works

```sh
npm test                 # app typecheck, packager tests, cargo test
npm run lint             # app typecheck, cargo fmt --check, clippy with -D warnings
npm run test:acceptance  # build, then the GPU viewport test on the packaged app
npm run test:platform    # networking, device APIs and native modules, on that app
```

`npm test` and `npm run lint` require setup but need no GPU or window. To rebuild only Fabric, run `node package/tools/build-app.mjs --root examples/sample-app --platform macos --fabric-only`.

[`dev/acceptance-macos.sh`](../dev/acceptance-macos.sh) drives Fabric input and checks GPU pixels. Look in `dist/acceptance/` for the log and diagnostic images. The script fails unless the log contains `ALL PASS`.

The acceptance run sets `RNGPU_VIEWPORT_TEST=1` and checks animation, pause, rotation, resize, transform, unmount and remount.

Run `npm run test:platform` after acceptance. It checks the packaged app headlessly against a local server. See [Architecture](architecture.md#testing) for test coverage.

Use the [screenshot flags](configuration.md) to render a frame without a window.

```sh
dist/macos/RNGpuDesktop.app/Contents/MacOS/RNGpuDesktop \
  --screenshot /tmp/rngpu-showcase.png --size 1024x720 --scale 1
```

## Bring your own app

After setup, you can package an [existing app](your-app.md) without installing the host in it.

```sh
node package/tools/build-app.mjs --root /path/to/app --platform macos \
  --name MyApp --id dev.example.myapp --out dist/macos --profile fast
```

## Checking the official templates

[`dev/try-template.sh`](../dev/try-template.sh) creates a template app, installs this package in it and packages it. The official templates run unmodified.

```sh
dev/try-template.sh expo /tmp/my-expo-app              # create-expo-app, blank-typescript
dev/try-template.sh expo-router /tmp/my-router-app     # create-expo-app, tabs and routes
dev/try-template.sh react-native /tmp/my-rn-app        # @react-native-community/cli init
```

Each writes `<dir>/dist/<Name>.app` and a headless screenshot. `EXPO_SDK` and `REACT_NATIVE_VERSION` choose other versions. `--bundle-only` stops after Metro, which needs no native toolchain.

<p align="center">
  <img src="media/screenshots/template-expo.png" alt="The blank Expo template on the desktop host" width="49%">
  <img src="media/screenshots/template-react-native.png" alt="The React Native CLI template on the desktop host, version 0.86.2" width="49%">
</p>

## The libraries example

[`examples/libraries`](../examples/libraries) has screens for controls, graphics, lists, motion, pages and storage. Its native libraries are listed in [Your app on the desktop](your-app.md#native-libraries). After setup, package it and run the headless check.

```sh
npm --prefix examples/libraries ci
npm --prefix examples/libraries run package -- --platform macos
node dev/libraries-check.mjs examples/libraries/dist/Libraries.app/Contents/MacOS/Libraries
```

[`dev/libraries-check.mjs`](../dev/libraries-check.mjs) opens each screen, uses it headless and compares what the screens reported. `npm --prefix examples/libraries run desktop` starts it with live edits.
