# Configuration

Paths are relative to the repository root.

## Runtime: the `shell` binary

### Command line

```
usage: shell [app-fabric.hbc] [--screenshot out.png [--size WxH] [--scale N] [step]...]
```

| Flag | Effect | Default |
| --- | --- | --- |
| `app-fabric.hbc` (positional) | Run this Hermes bytecode bundle. | `Resources/app-fabric.hbc` beside the executable (`../Resources` outside Windows) |
| `--screenshot P` | Render one headless frame to PNG and exit. | window mode |
| `--size WxH` | Set logical screenshot dimensions. | `1024x720` |
| `--scale N` | Set screenshot device pixel ratio. | `2` |
| `--url URL` | Supply `Linking.getInitialURL` and stop option parsing. Linux and Windows forward links to a running instance. | none |
| `--click x,y` | Click at logical coordinates `(x, y)`. | none |
| `--hover x,y` | Move the pointer to `(x, y)`. | none |
| `--hold x,y,ms` | Press at `(x, y)` for `ms` milliseconds. | none |
| `--drag x,y,x2,y2` | Press at `(x, y)` and release at `(x2, y2)`. | none |
| `--key KEY` | Press a W3C key such as `Enter` or `Shift+Tab`. | none |
| `--wait MS` | Let the app run for `MS` milliseconds. | none |
| `-h`, `--help` | Print usage and exit. | |

Window mode ignores size, scale and input steps. The resizable window opens at the [app's configured size](#desktop-in-an-apps-packagejson) or 1024×720 (`SIZE` in [app/boot.rs](../package/shell/src/app/boot.rs)). Screenshot steps run in order before capture. Without `--wait`, animated images stay on their first frame.

Unknown options produce a warning and are skipped. A second bundle is an error. Missing values fail with `<flag> needs a value`, except that a bare `--url` is ignored. Invalid values print usage and exit with status 2.

### Environment variables

| Name | Effect | Default |
| --- | --- | --- |
| `RUST_LOG` | Filter `env_logger` output on stderr. | `rngpu_shell=warn` |
| `RNGPU_FONTS` | Search this folder before `Resources/fonts` and platform fonts. | unset |
| `RNGPU_DATA_DIR` | Store app data here. | system data folder under the app's `id` |
| `RNGPU_WEBVIEW` | `""` or `system` selects WKWebView (macOS with `webview-system` only). `none` disables webviews. Other values disable them with a warning. | `""` (system if available, otherwise none) |
| `RNGPU_FRAME_LATENCY` | Limit queued drawables. Backends clamp values (Metal 1–2). Invalid input fixes latency at the initial default. | `2` with a scene provider, otherwise `1` rising to `2` if the display keeps waiting |
| `RNGPU_PROFILE` | Log JS, commit, acquire, paint and present timings to stderr (`frame:`, `paint:`). | unset (off) |
| `RNGPU_WINDOW_PROBE` | Load a JSON plan (see `window_probe.rs`). Unreadable or invalid plans terminate the process. Logs initial layout and, on macOS, native windows. | unset (off) |
| `RNGPU_DEV_SERVER` | Use this bundle URL for assets and updates in dev builds. | unset |
| `RNGPU_TYPE` | Type into the focused headless input. Newline sends Enter. Tab, escape and backspace send those keys. | unset |
| `RNGPU_WHEEL` | Scroll the headless ScrollView at `x,y` with `x,y,dy`. | unset |

The window runner writes `first-frame-ready` to stderr after the first frame.

## Build time: `build.rs` and cargo

Set these before `cargo build` or packaging.

| Name | Effect | Default |
| --- | --- | --- |
| `RNGPU_REFERENCES_DIR` | Build Hermes and glog here. | `references/` in checkout, `~/.cache/rngpu` when installed in `node_modules` |
| `RNGPU_HERMES_SRC` | Hermes checkout containing the required `API/hermes/hermes.h`. | `$RNGPU_REFERENCES_DIR/hermes` |
| `RNGPU_HERMES_BUILD` | Hermes build tree with `lib/`. | `$RNGPU_REFERENCES_DIR/hermes-build` |
| `RNGPU_HERMES_FULL` | Any value links full Hermes for plain JavaScript. | unset (lean bytecode-only VM when available) |
| `RNGPU_FABRIC_BUILD` | Fabric core CMake build tree. | `package/fabric/build` |
| `RNGPU_GLOG_STATIC` | Static `libglog.a` for macOS links. | `$RNGPU_REFERENCES_DIR/glog-build/libglog.a` |
| `RNGPU_HOMEBREW_PREFIX` | Override both Homebrew lookups for macOS dependencies. | unset |
| `HOMEBREW_PREFIX` | Fabric checks this before `brew --prefix`, the shell afterwards. | unset |
| `RNGPU_VCPKG_INSTALLED` | Windows vcpkg installation for the target triplet. | `C:/vcpkg/installed/<triplet>` |

Cargo supplies `CARGO_MANIFEST_DIR`, `CARGO_CFG_TARGET_OS`, `CARGO_CFG_TARGET_FEATURE` and `CARGO_CFG_TARGET_ARCH` to `build.rs`. Windows requires `-C target-feature=+crt-static`, set in [config.toml](../package/.cargo/config.toml). [Embedders](embedding.md#a-scene-provider) read `DEP_RNGPU_SHELL_LINK_ARGS` in their build script.

### Cargo features

These [`rngpu-shell` defaults](../package/shell/Cargo.toml) apply to embedded crates. The packager [detects features](#desktop-in-an-apps-packagejson) for the stock shell.

| Feature | Effect | Default |
| --- | --- | --- |
| `networking` | Enable TLS, `fetch`, `XMLHttpRequest`, `WebSocket` and remote images. Without it only `data:` and file URLs work. Other requests report a connection failure and log why. | on |
| `intl` | Enable `Intl`, locale methods on `Date`, `Number` and `String`, and `collation`. Embedded ICU4X data (3.6 MB) needs no system ICU. Without it `Intl` is undefined. Supported APIs include `Collator`, `DateTimeFormat`, `ListFormat`, `Locale`, `NumberFormat`, `PluralRules`, `RelativeTimeFormat` and `getCanonicalLocales`. `Intl.Segmenter` and `Intl.DisplayNames` are unavailable. | on |
| `collation` | Use language order for `a.localeCompare(b)`. Otherwise comparisons use character codes. | with `intl` |
| `secrets` | Register `RNGPUSecrets` with Keychain, Credential Manager or Linux Secret Service. | on |
| `svg` | Support SVG in `<Image>` (0.9 MB). | on |
| `sqlite` | SQLite for `expo-sqlite`, compiled in (1.8 MB). | off |
| `dev` | Enable server bundles, updates and reload for `rngpu-start`. Release builds omit these. | off |
| `webview-system` | Enable WKWebView for `react-native-webview` on macOS only. | off |

[Cargo profiles](../package/Cargo.toml) include `release` (fat LTO, one codegen unit, stripped), `fast` (incremental without LTO) and `dev`.

## Packaging scripts

Packaging and setup also use the [build-time settings](#build-time-buildrs-and-cargo) for Hermes, glog and Fabric.

| Name | Effect | Default |
| --- | --- | --- |
| `PROFILE` | Pass `release` or `fast` as `--profile` through wrappers. | `release` |
| `ARCH`, `BINARY`, `DEV_SHELL` | Linux sets the tarball architecture suffix, crate binary and development shell switch (`1`). | |
| `RNGPU_HERMES_CACHE` | Cache source fetched by `ensure-hermes.sh`. | `~/.cache/rngpu` |
| `HOME` | Base for Hermes cache, installed references and `~/.cargo`. | the user's home |
| `RNGPU_CARGO_FEATURES` | Replace stock feature detection with a complete list such as `networking,secrets`. Custom crates get no extra features. | what the app uses |
| `RNGPU_USES_FILE` | Record Metro's detected features here. | `dist-desktop/app-fabric.uses.json` |
| `RNGPU_FABRIC_BUILD` | Pass this Fabric tree to Cargo. | macOS uses `package/fabric/build` or installed `<app>/.rngpu/fabric`. Windows builds under `RNGPU_WINDOWS_BUILD`. |
| `RNGPU_REACT_NATIVE_ROOT` | Build Fabric against this package. Matching versions reuse builds. | the app's `react-native` |
| `RNGPU_HERMESC` | Compile bundles and development updates. Windows builds and `rngpu-start` set this. | `$RNGPU_REFERENCES_DIR/hermes-build/bin/hermesc` |
| `CARGO_HOME` | Cargo home, used for source maps. | `~/.cargo` |
| `CARGO_TARGET_DIR` | Resolve relative target paths against the crate. | macOS uses `package/target`, installed `<app>/.rngpu/target` or the crate's target with `--cargo-manifest`. Windows builds under `RNGPU_WINDOWS_BUILD`. |
| `RNGPU_WINDOWS_BUILD` | Build Hermes, Fabric and shell here on Windows. | `C:\build\rngpu` |
| `RNGPU_VCPKG_ROOT` | Windows vcpkg root. | `C:\vcpkg` |
| `RNGPU_VCPKG_INSTALLED` | The packager sets this for the shell build. | derived |
| `SystemRoot`, `ComSpec`, `PROCESSOR_ARCHITECTURE`, `PROCESSOR_ARCHITEW6432` | Windows uses these for System32, child commands and host architecture. | `C:\Windows`, `cmd.exe` |

Run `npx rngpu-build-app` in an app or `node package/tools/build-app.mjs` in this repository. Unknown flags fail.

| Flag | Effect | Default |
| --- | --- | --- |
| `--root DIR` | The React Native app to package. | the current directory |
| `--platform P` | Target `macos`, `linux` or `windows`. | host OS |
| `--name NAME` | Name the app and package. Include an ASCII letter or digit and no path separators. Linux lowercases the folder slug. | `displayName` or `name` in `app.json` (`expo.name`), else in `package.json` |
| `--id ID` | Use letters, digits, dots and hyphens for the bundle identifier. | `ios.bundleIdentifier` or `android.package` in `app.json`, else `com.example.<name>` |
| `--out DIR` | Output folder. | `dist/desktop` in the app |
| `--profile P` | Choose `release`, `fast` or, on macOS only, `dev`. | `release` |
| `--entry FILE` | Select the app's JS entry. | `index.desktop` if present, otherwise the mobile entry |
| `--version V` | Set the packaged `app.json` and macOS bundle version. | `version` (or `expo.version`) in `app.json`, else in `package.json` |
| `--scheme S` | Register a URL scheme. Repeat for multiple schemes. | `scheme` (or `expo.scheme`) in `app.json` |
| `--clean` | Delete the app's `dist-desktop/` before bundling. | off |
| `--icon FILE` | Use `.png` everywhere or `.icns` on macOS. | `assets/icon.icns` or `assets/icon.png`, else the app's `icon` (`expo.icon`) |
| `--resources DIR` | Copy the folder under its own name into `Resources`. Repeat for more folders. | none |
| `--cargo-manifest PATH`, `--cargo-bin NAME` | Supply both to build a [custom Rust binary](embedding.md). | the stock `shell` |
| `--fabric-only` | Build Fabric for `cargo test`. Requires only `--platform macos` and `--root`. | off |

## `desktop` in an app's `package.json`

```json
"desktop": {
  "window": { "width": 800, "height": 600 },
  "features": { "networking": true, "intl": false }
}
```

`window` and `features` are optional. Supply both `width` and `height` for the opening size. Use `features` to override [detection](../package/js/uses.js) across bundled modules. The packager reports omitted features.

| Feature | Detected in app or library code |
| --- | --- |
| `networking` | `fetch`, `XMLHttpRequest`, `WebSocket`, `EventSource`, `prefetch`, `expo-file-system`, `expo-network` or a web address in the app's own code |
| `svg` | an `.svg` file, `<svg` markup or `react-native-svg` |
| `intl` | `Intl`, `toLocaleString`, `toLocaleDateString`, `toLocaleTimeString`, or `localeCompare` with a locale |
| `collation` | `localeCompare` |
| `secrets` | `expo-secure-store` or `react-native-keychain` |
| `sqlite` | `expo-sqlite` |
| `webview-system` | `react-native-webview` (macOS only) |

Name matches can include unused features and miss URLs entered at runtime. Set `"networking": true` for user-supplied image URLs if nothing else enables networking. The development shell includes everything except SQLite, which requires `expo-sqlite` in the app. Custom crates choose features in `Cargo.toml`.

## Testing and benchmark

| Name | Effect | Default |
| --- | --- | --- |
| `RNGPU_ACCEPTANCE_DIR` | Save acceptance logs, screenshot and per-gate PNGs. | `$PWD/dist/acceptance` |
| `RNGPU_VIEWPORT_TEST=1` | The acceptance script enables the sample binary's viewport test. The shell ignores it. | unset |
| `RNGPU_PROFILE` | Set to `1` by [`linux-vm.sh`](../dev/linux-vm.sh) for in-VM benchmark runs. Frame timing log. | unset |
| `RNGPU_CHECK_XWAYLAND` | Set to `1` for Xwayland in [`dev/window-check.mjs`](../dev/window-check.mjs) on sway. | unset |

The [benchmark runner](../bench/measure.py) accepts these flags.

| Flag | Effect | Default |
| --- | --- | --- |
| `--marker REGEX` | Match the first-frame log line. | `(?m)bench-ready\r?$` |
| `--window NAME=START:END` | Sample seconds `START` to `END` after the marker. Repeatable. | `animating=5:25` and `static=35:55` |
| `--timeout S` | Limit on waiting for the marker. | `30` |
| `--log PATH` | Keep the app's captured output. | none |
| `--foreground` | Activate the app by PID before the settled sample. | off |

## Development loop: `rngpu-start`

```
rngpu-start [--root DIR] [--entry FILE] [--port 8081]
            [--cargo-manifest PATH --cargo-bin NAME]
            [-- shell arguments]
```

See [Embedding](embedding.md#development-loop-with-rngpu-start) for the development workflow.

| Flag | Effect | Default |
| --- | --- | --- |
| `--root DIR` | The app's folder. | the current directory |
| `--entry FILE` | The entry to serve. Without it, an Expo app runs under `expo start`. | the same default as `rngpu-build-app` |
| `--port N` | Port of the dev server. | `8081` |
| `--cargo-manifest PATH`, `--cargo-bin NAME` | Build the app's own binary, with its `dev` feature, instead of the stock shell. Give both. | the stock shell |
| `-- ...` | Everything after `--` is passed to the shell. | none |

`rngpu-start` sets `RNGPU_DEV_SERVER` and `RNGPU_HERMESC`. It sets `RNGPU_FONTS` to the app's fonts unless already set.
