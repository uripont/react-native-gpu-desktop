# Embedding the host in an application

Use the [stock shell](your-app.md) for ordinary apps. To add native modules or draw into [`GPUViewport`](../package/js/components/GPUViewport.tsx), link `rngpu-shell` into your Rust binary and register your modules or scene provider before `rngpu_shell::run()`.

## Installing the host

Use Node 24 or later. Pin a Git tag or commit in `package.json`. There is no npm release.

```json
"devDependencies": {
  "react-native-gpu-desktop": "git+https://github.com/uripont/react-native-gpu-desktop.git#v0.1.0"
}
```

The application's crate refers to the installed copy:

```toml
[dependencies]
rngpu-shell = { path = "../node_modules/react-native-gpu-desktop/package/shell" }
serde_json = "1"   # the SceneProvider trait uses serde_json::Value
```

The app imports the viewport component from the installed copy:

```tsx
import GPUViewport from 'react-native-gpu-desktop/GPUViewport';
```

Fetch the pinned Hermes source into `~/.cache/rngpu` (or `RNGPU_HERMES_CACHE`) and point the Rust build at it.

```sh
export RNGPU_HERMES_SRC="$(node_modules/react-native-gpu-desktop/package/tools/ensure-hermes.sh)"
```

This fetches only source. `build-hermes.sh` compiles it. Without `RNGPU_HERMES_SRC`, `build.rs` looks in `$RNGPU_REFERENCES_DIR/hermes` (default `~/.cache/rngpu/hermes`).

## Native modules in Rust

Register the name JavaScript requests. This can replace a [built-in module](../package/shell/src/native/).

```rust
use rngpu_shell::native_module::{register, serde_json::json, Module};

fn main() {
    register("Battery", |host| {
        let host = host.clone();
        Module::new()
            .constant("unit", "percent")
            .method("level", |_args| Ok(json!(80)))
            .promise("refresh", move |_args, promise| {
                let host = host.clone();
                std::thread::spawn(move || {
                    host.emit("batteryChanged", json!({ "level": 79 }));
                    promise.resolve(79);
                });
            })
    });
    rngpu_shell::run();
}
```

JavaScript finds it as any other native module:

```js
import { NativeEventEmitter, TurboModuleRegistry } from 'react-native';

const Battery = TurboModuleRegistry.getEnforcing('Battery');
Battery.getConstants().unit;   // 'percent'
Battery.level();               // 80
new NativeEventEmitter(Battery).addListener('batteryChanged', ({ level }) => {});
await Battery.refresh();       // 79
```

Arguments, results and events use JSON. JavaScript throws on `Err(message)` and receives a rejected promise on `promise.reject(message)`. No codegen checks TypeScript types.

Methods run on the main thread during the JavaScript call. Move slow work to a worker thread. It can keep both `Host` and `Promise`, which wake the window when used. See [`primes.rs`](../examples/sample-app/desktop/src/primes.rs) and [its caller](../examples/sample-app/index.desktop-platform.js).

## A scene provider

```rust
use rngpu_shell::scene_provider::{self as scenes, wgpu};

fn main() {
    scenes::register(scenes::Registration {
        device_requirements: |adapter| scenes::DeviceRequirements {
            features: wgpu::Features::empty(),
            limits: adapter.limits(),
        },
        create: || Box::new(MyScenes::default()),
        headless: None,
    });
    rngpu_shell::run();
}
```

Implement the three required [`SceneProvider` methods](../package/shell/src/viewport/scene_provider.rs). Use the re-exported `wgpu` to match the host. This skeleton leaves drawing to you.

```rust
use rngpu_shell::scene_provider::{
    wgpu, GpuContext, SceneProvider, SceneTextures, SceneView,
};
use serde_json::Value;

#[derive(Default)]
struct MyScenes {
    gpu: Option<GpuContext>,
    events: Vec<Value>,
}

impl SceneProvider for MyScenes {
    // Keep the host's device and queue. Textures must come from this device.
    fn install(&mut self, gpu: GpuContext) {
        self.gpu = Some(gpu);
    }

    // Called once per painted frame with every mounted viewport that has a
    // `scene`. Render each one, then publish it:
    //   textures.put(device, view.tag, &texture);
    // and call textures.remove(view.tag) when the viewport goes away.
    // Return true when something was drawn. The host keeps painting while a
    // scene viewport has a non-zero size, whatever this returns.
    fn render(
        &mut self,
        device: &wgpu::Device,
        textures: &mut SceneTextures,
        views: &[SceneView],
        scale: f32,
    ) -> bool {
        false
    }

    // Each item is {"tag": i32, "message": Value}. The host sends it to JS
    // as the RNGPUSceneMessage event.
    fn take_events(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.events)
    }
}
```

`SceneView` supplies the viewport's `tag`, logical-pixel `rect`, unchanged `scene` string each frame and latest `command` string. The component passes `command` through unchanged, so you can send JSON with `command={JSON.stringify({ yaw })}`. A viewport without a scene or provider drawing it stays empty. The compositor samples published textures as sRGB.

The [sample binary](../examples/sample-app/desktop) registers both a module and a provider. Its `cube.rs` draws `<GPUViewport scene="cube">` and reads `animated` and `yaw` from the command JSON. The optional `diagnostics` and `diagnostic_command` methods have defaults for headless runs.

**Sharing the GPU queue.** If your provider submits from its own threads, hold `scene_provider::gpu_submit_lock()` around each submission. The window holds this lock during `Surface::configure`, which fails if another thread submits while it waits for the device to idle.

With a provider, the window queues two drawables ahead from the start. See [`RNGPU_FRAME_LATENCY`](configuration.md#environment-variables) to change this.

## Linking your binary

Cargo applies `rustc-link-arg` only to the declaring package's binaries. Re-emit the shell's arguments in your `build.rs`.

```rust
fn main() {
    if let Ok(args) = std::env::var("DEP_RNGPU_SHELL_LINK_ARGS") {
        for arg in args.split('\u{1f}').filter(|a| !a.is_empty()) {
            println!("cargo:rustc-link-arg={arg}");
        }
    }
}
```

**Profiles.** Cargo ignores a dependency workspace's profiles, so copy `fast`, `release` and `dev` from `package/Cargo.toml` into the embedder's workspace.

## Packaging

```sh
npx rngpu-build-app --platform macos \
  --name MyApp --id dev.example.myapp --out dist \
  --cargo-manifest desktop/Cargo.toml --cargo-bin my-app-desktop
```

Only the stock shell automatically selects [optional features](configuration.md#desktop-in-an-apps-packagejson). Your crate defaults to `networking`, `intl`, `secrets` and `svg`. Override them in `Cargo.toml`.

```toml
rngpu-shell = { path = "../node_modules/react-native-gpu-desktop/package/shell", default-features = false, features = ["networking"] }
```

On macOS the first build compiles Hermes and glog in `~/.cache/rngpu` (override with `RNGPU_REFERENCES_DIR`). Fabric builds in the app's `.rngpu/` and your crate uses its own target directory.

For `--platform linux` and `--platform windows`, check the [prerequisites](development.md) and update `Cargo.lock`. Both build with `--locked`. The Linux container mounts your workspace and path dependencies read-only. Include any linked system libraries in the [image](../package/tools/linux/Dockerfile).

### Licences of what is linked in

A packaged app contains Hermes, React Native, folly, glog, the Rust crates and your JavaScript dependencies. Most of their licences ask for a notice in what you distribute. The packager does not write one. Collect the texts (`cargo about` or `cargo bundle-licenses` can do this for the crates) and add them with `--resources`. The Linux package includes the licence texts for folly, glog, gflags, fmt, double-conversion and any bundled shared libraries in `lib/licenses/`. `lib/BUNDLED.txt` gives their versions and the system requirements.

## App identity and icon

The packager reads the name, iOS or Android identifier, version, scheme and icon from `app.json` or its `expo` section. It ignores `app.config.js`. Use [packaging flags](configuration.md#packaging-scripts) to override defaults, especially the fallback ID `com.example.<name>`. The ID identifies the window and names the data folder.

The packager prefers `--icon`, then `assets/icon.icns` (macOS) or `assets/icon.png`, then `icon` or `expo.icon`. macOS converts PNG to `AppIcon.icns`. Linux and Windows use the PNG as the window icon.

Windows registers URL schemes after the first launch. macOS records them in `Info.plist` and Linux in `<id>.desktop`.

## What the package contains

- **macOS**: `<out>/<name>.app`, with the binary in `Contents/MacOS`, the bytecode, fonts and assets in `Contents/Resources`, and `Info.plist`.
- **Linux**: `<out>/<slug>/` with `bin/<slug>`, `Resources/`, `lib/` (the libraries it needs beyond the system's) and `<id>.desktop`, plus `<out>/<slug>-linux-<arch>.tar.gz`. Built in Docker.
- **Windows**: `<out>/<name>/` with `<name>.exe` and `Resources/` beside it, plus `<out>/<name>-windows-x64.zip`. The exe needs only DLLs that Windows ships, and the build checks that.
- **Linux and Windows** also write `<out>/screenshot.png`, a headless render of the package, as the build's check.

The macOS build ad-hoc signs the `.app` (`codesign --sign -`) and does not notarize it, so distributing it needs your own signing. Windows builds are unsigned. Sign them before distribution.

## Development loop with `rngpu-start`

`npx rngpu-start` builds the shell with `dev` in the fast profile and starts Metro. Expo uses `expo start` unless you pass `--entry`. Linux builds in Docker.

Component edits preserve state. Reload with Cmd+R on macOS or Ctrl+R elsewhere. After a bundle error, edit again or press Enter in the terminal. Close the window or press Ctrl+C to stop.

With [`--cargo-manifest`](configuration.md#development-loop-rngpu-start), your binary needs a `dev` feature that enables `rngpu-shell/dev`.

## Developing the host and the application together

Install a local checkout in place of the pinned commit without touching the lockfile, and return to the pin with a normal install:

```sh
npm install --no-save ../react-native-gpu-desktop   # symlinks node_modules/react-native-gpu-desktop
npm install                                          # back to the locked commit
```
