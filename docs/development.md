# Desktop host development

Run commands from the repository root. Rust tests need the app's native libraries but no GPU. See [Configuration](configuration.md) for flags and paths.

## macOS

Install the [macOS prerequisites](getting-started.md) including Xcode 26.x, Node 24, rustup, git and the listed Homebrew packages. Run `npm run setup`, then `dev/build-desktop-macos.sh` or `npm run build:macos` for `PROFILE=fast`. The build stops after ad-hoc signing `dist/macos/RNGpuDesktop.app`.

Run `npm test`, `npm run lint`, `npm run test:platform` and `npm run test:acceptance`. For rendering changes, check that the packaged app's GPU viewport test prints `ALL PASS`.

## Checks

| Command | Coverage |
| --- | --- |
| `bash dev/check.sh lint` | On macOS and Windows (Git Bash), check sample types, `cargo fmt --check` and clippy with `-D warnings`. |
| `bash dev/check.sh test` | Check sample types and run Rust tests on the same systems. |
| `dev/acceptance-macos.sh` | Build and test the fast macOS app. |
| `node dev/platform-check.mjs [binary]` | Check networking, WebSocket, images, device APIs and native modules headless. Pass the exe on Windows. |
| `node dev/libraries-check.mjs <binary> [bundle]` | Open each libraries screen by link and exercise it headless. |
| `node dev/dev-loop-check.mjs [--port 8091]` | Check state across edits, syntax errors, reload and shutdown on all three systems. |
| `dev/try-template.sh expo\|expo-router\|react-native <dir> [--bundle-only]` | Build a new template on macOS or stop after Metro on any system with `--bundle-only`. |
| `node dev/gestures-check.mjs <app> <binary>` | Exercise gesture-handler and Reanimated with the mouse through `dev/try-template.sh expo-router` on macOS. |

### How window-check runs

`node dev/window-check.mjs <binary> [bundle]` takes over the mouse. Use an idle machine. It checks drawing, clicks, text, clipboard, scrolling, resizing, links from a second instance, closing and the Windows file dialog.

- On Windows run `node dev/window-check.mjs dist\windows\RNGpuDesktop\RNGpuDesktop.exe`.
- On Linux run `node dev/window-check.mjs dist/linux/rngpudesktop/bin/rngpudesktop`. X11 needs `xdotool` and ImageMagick (`import`). Without `DISPLAY`, the check starts Xvfb on `:97` and openbox.
- On sway, use the Linux command with `SWAYSOCK` and `WAYLAND_DISPLAY` set. Install `swaymsg`, `wtype` and `grim`. The check adds a virtual pointer if needed. Both typing checks fail under Xwayland (`RNGPU_CHECK_XWAYLAND=1`).
- On macOS run `node dev/window-check.mjs <binary>` with the screen unlocked. Grant the terminal Accessibility and Screen Recording access. Keep the app in front and under the pointer. Clipboard and link checks are skipped.

## Continuous integration

[CI](../.github/workflows/ci.yml) runs on pushes to `main` and every pull request. Windows tests, gestures, the development loop and window checks are manual.

- Apple Silicon runs lint, tests, acceptance, platform and libraries checks and uploads acceptance screenshots.
- Linux checks sample types, builds the sample and libraries packages and runs `node dev/check-linux.mjs`. It also runs `dev/try-template.sh --bundle-only` for all three templates at Expo SDK 58 with React Native 0.89.1 and SDK 57 with 0.86.2.

[Sample downloads](../.github/workflows/release.yml) runs on version tags. It packages the sample for macOS (arm64), Linux (x64 and arm64) and Windows (x64), renders each one headlessly, and publishes them as a GitHub release with checksums and build attestations. Run it by hand to test the builds without publishing. [Pages](../.github/workflows/pages.yml) publishes the sample's web build on every push to `main`.

## Reproducible builds

Path remapping with `--remap-path-prefix` and `-ffile-prefix-map` gives identical bundles and binaries across checkout paths with the same pinned Rust toolchain, Hermes and glog revisions and both `Cargo.lock` files. Linux runs `cargo build --locked`. macOS does not. The scripts preserve flags appended to `RUSTFLAGS`, `CFLAGS` and `CXXFLAGS`.

## Hermes source for embedders and worktrees

Even `cargo check` needs the pinned Hermes headers. The build looks in `RNGPU_HERMES_SRC`, then `$RNGPU_REFERENCES_DIR/hermes`, then `references/hermes` (`~/.cache/rngpu/hermes` when installed). Linking also needs the VM built by `package/tools/build-hermes.sh` in `RNGPU_HERMES_BUILD`.

The following command caches source only in `~/.cache/rngpu/hermes-<revision>` (override with `RNGPU_HERMES_CACHE`). Worktrees can run it concurrently. Installed apps use `node_modules/react-native-gpu-desktop/package/tools/ensure-hermes.sh`.

```sh
export RNGPU_HERMES_SRC="$(package/tools/ensure-hermes.sh)"
```

## Linux (Docker)

Build on Linux or macOS for the host architecture. Install Docker, Cargo and the sample dependencies on the host, where Metro runs. Linux has no setup script. Build both packages before running the container checks for clippy, Rust, platform and libraries.

```sh
npm --prefix examples/sample-app ci
PROFILE=fast dev/build-desktop-linux.sh
npm --prefix examples/libraries ci
npm --prefix examples/libraries run package -- --platform linux
node dev/check-linux.mjs
```

The sample build produces `dist/linux/rngpudesktop/`, a tarball and `screenshot.png`. Mesa's software Vulkan needs no display or GPU. The screenshot does not verify GPU rendering.

The x86_64 dashboard requires glibc 2.39+ and libstdc++ with `GLIBCXX_3.4.31` or later. Check `lib/BUNDLED.txt` for each build's requirements. Bundled library licenses are in `lib/licenses/`. The system supplies the Vulkan loader, Wayland, X11 and libxkbcommon-x11.

### Windowed runs in a Linux VM on macOS

Install Homebrew's QEMU and build with `dev/build-desktop-linux.sh` first. VM files live in `references/vm/`. The Fedora aarch64 guest uses Mesa software rendering without GPU passthrough. Its CPU numbers include that work.

```sh
dev/linux-vm.sh setup   # download the Fedora Cloud image and a cloud-init seed (once)
dev/linux-vm.sh boot    # boot headless, with SSH on localhost:2222
dev/linux-vm.sh push    # copy dist/linux into the guest
dev/linux-vm.sh bench   # run the package windowed under cage; reports fps, CPU and RSS
dev/linux-vm.sh ssh     # interactive shell in the guest
```

## Windows (MSVC)

Build on Windows for x64. Windows on Arm runs the exe under emulation. The vcpkg folly port refuses arm64-windows. Even with `--allow-unsupported`, MSVC rejects `<immintrin.h>` in two folly files on ARM64. Static linking removes the need for a Visual C++ redistributable.

Install these prerequisites before setup.

- Visual Studio 2022 or Build Tools with C++ x64 tools, Windows SDK, CMake and Ninja from VS.
- Rust via rustup (1.97.1 installs on first use). On ARM64 run `rustup target add x86_64-pc-windows-msvc`.
- Node 24, npm and Git for Windows including Git Bash. Allow GitHub access for vcpkg and Hermes.

MSVC uses about 1 GB per job. On small VMs set `CMAKE_BUILD_PARALLEL_LEVEL` and `CARGO_BUILD_JOBS` to two or three.

Run setup and build in `cmd`. Setup installs `x64-windows-static-release` libraries and builds Hermes for x64. It reuses an existing `C:\vcpkg` as is and skips completed steps on retry.

```bat
node package/tools/setup-windows.mjs
npm --prefix examples/sample-app ci
node package/tools/build-app.mjs --root examples/sample-app --platform windows --name RNGpuDesktop --id dev.rngpu.desktop.poc --out dist\windows --profile fast ^
  --cargo-manifest examples/sample-app/desktop/Cargo.toml --cargo-bin rngpu-sample-desktop
```

The build writes `RNGpuDesktop\RNGpuDesktop.exe`, `RNGpuDesktop-windows-x64.zip` and `screenshot.png` under `dist\windows`. Keep `Resources\` beside the exe. The headless screenshot checks WARP only.

Run checks in Git Bash. Adjust paths if you moved the build folders. Set `CARGO_TARGET_DIR` to reuse compiled dependencies.

```sh
export RNGPU_HERMES_SRC=C:/build/rngpu/hermes
export RNGPU_HERMES_BUILD=C:/build/rngpu/hermes-x64
export RNGPU_FABRIC_BUILD=C:/build/rngpu/fabric-x64
export RNGPU_HERMESC=C:/build/rngpu/hermes-x64/bin/hermesc.exe  # the bundle step of platform-check
export CARGO_TARGET_DIR=C:/build/rngpu/target
bash dev/check.sh lint
bash dev/check.sh test
node dev/platform-check.mjs dist/windows/RNGpuDesktop/RNGpuDesktop.exe
```

For the [window check](#how-window-check-runs) in Git Bash, run `node dev/window-check.mjs dist/windows/RNGpuDesktop/RNGpuDesktop.exe`.

Defender quarantined unsigned `Libraries.exe` as `Worm:Win32/Brontok!pz`, probably a false positive. Sign Windows apps before distribution. On small screens the window may open partly behind the taskbar.

## What has been checked

| System | Checked | Unchecked |
| --- | --- | --- |
| macOS | Apple Silicon, Retina, real window with mouse and keyboard | See [macOS prerequisites](getting-started.md). |
| Linux x86_64 | Real window on sway (Wayland, AMD GPU via Vulkan), Xwayland and X11 | GNOME, KDE, desktop file dialog and secrets |
| Linux arm64 | Docker build and checks | Windowed runs |
| Windows x86_64 | Real window in a VM without a GPU (WARP), mouse, keyboard, clipboard and file dialog | Physical GPU, direct GPU buffer writes (require shared system memory), minimising, app-defined window size, `expo start` and `examples/libraries` (quarantined by Defender) |

Scaled displays and arm64 windowed runs remain unchecked on Linux and Windows. Non-US keyboard layouts and touch remain unchecked.

## Desktop entries in `examples/sample-app/`

Use `build-app.mjs --entry` with `index.desktop.js` for the sample, `index.desktop-gallery.js` for renderer regression checks in plain React Native without React Strict DOM, or `index.desktop-platform.js` for platform checks. Expo uses `index.ts` for web and mobile.
