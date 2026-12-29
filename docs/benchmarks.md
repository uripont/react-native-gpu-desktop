# Benchmarks

The [four apps](../bench/WORKLOAD.md) are the React Native CLI starter, the blank Expo template, a dashboard that animates for 30 seconds before resting, and a stress test of views, text, scrolling and layers.

## What is compared

The [React hosts](../bench/hosts/) run the same React source. Two dashboard implementations without React, `swiftui` (macOS) and `gpui`, serve as references.

| Host | Group | macOS | Windows | Linux |
| --- | --- | --- | --- | --- |
| `electron`: react-native-web in Electron | browser-based | measured | measured | measured |
| `tauri`: react-native-web in Tauri | browser-based | measured | measured | measured |
| `electrobun`: react-native-web in Electrobun | browser-based | measured | measured | measured |
| `react-native-macos` | native-based | measured | | |
| `react-native-windows` | native-based | | measured | |
| `react-native-linux`: Skia | another renderer | | | measured |
| `react-native-gpui`: GPUI | another renderer | measured | measured | measured |
| `react-native-gpu-desktop`: this repository, wgpu | another renderer | measured | measured | measured |

## Results

Compare hosts within each column. Hardware and memory accounting differ by system. **The Windows VM had no GPU.** Every host rendered in software, so startup, memory, CPU and frame rates may differ on a PC with a GPU.

The [comparison picture](media/performance.png) and tables give each app equal weight using geometric means for size, startup and memory. The slowest stress scene uses [displayed frames](#frames-on-the-screen) on macOS and Windows and callbacks on Linux (60 Hz). [compare.py](../bench/compare.py) summarizes the latest [results by system](#results-by-system).

| Host | Group | Size, macOS | Size, Windows | Size, Linux | Startup, macOS | Startup, Windows | Startup, Linux |
|---|---|---:|---:|---:|---:|---:|---:|
| electron | browser-based | 253 MB | 358 MB | 274 MB | 521 ms | 266 ms | 238 ms |
| tauri | browser-based | 6 MB | 8 MB | 7 MB | 595 ms | 1094 ms | 249 ms |
| electrobun | browser-based | 92 MB | 120 MB | 138 MB | 707 ms | 979 ms | 323 ms |
| react-native-macos | native-based | 17 MB | – | – | 260 ms | – | – |
| react-native-windows | native-based | – | 51 MB | – | – | 117 ms | – |
| react-native-linux | another renderer | – | – | 54 MB | – | – | 190 ms |
| react-native-gpui | another renderer | 30 MB | 36 MB | 58 MB | 248 ms | 143 ms | 88 ms |
| **react-native-gpu-desktop** | another renderer | 9 MB | 11 MB | 15 MB | 235 ms | 155 ms | 58 ms |

| Host | Group | Memory, macOS | Memory, Windows | Memory, Linux | Slowest scene, macOS | Slowest scene, Windows | Slowest scene, Linux |
|---|---|---:|---:|---:|---:|---:|---:|
| electron | browser-based | 167 MB | 112 MB | 446 MB | 21 fps | 29 fps | 60 fps |
| tauri | browser-based | 128 MB | 119 MB | 386 MB | 60 fps | 27 fps | 60 fps |
| electrobun | browser-based | 146 MB | 295 MB | 415 MB | 60 fps | 27 fps | 60 fps |
| react-native-macos | native-based | 51 MB | – | – | 31 fps | – | – |
| react-native-windows | native-based | – | 86 MB | – | – | 10 fps | – |
| react-native-linux | another renderer | – | – | 151 MB | – | – | 36 fps |
| react-native-gpui | another renderer | 120 MB | 70 MB | 168 MB | 23 fps | 13 fps | 60 fps |
| **react-native-gpu-desktop** | another renderer | 72 MB | 73 MB | 102 MB | 117 fps | 20 fps | 60 fps |

### Size with what the system provides

Size counts only what ships with the app. The picture outlines shared components installed once per system. Totals use uncompressed files measured on 28 December 2026 and exclude system frameworks and transitive dependencies.

| Host | System | The app | Used from the system | Total |
|---|---|---:|---|---:|
| tauri | macOS | 6 MB | WebKit, 162 MB | 168 MB |
| electrobun | macOS | 92 MB | WebKit, 162 MB | 254 MB |
| tauri | Windows | 8 MB | WebView2 159.0, 945 MB | 953 MB |
| electrobun | Windows | 120 MB | WebView2 159.0, 945 MB | 1065 MB |
| react-native-windows | Windows | 51 MB | Windows App SDK 1.8, 101 MB | 152 MB |
| tauri | Linux | 7 MB | WebKitGTK 2.54.3, 129 MB | 135 MB |
| electrobun | Linux | 138 MB | WebKitGTK 2.54.3, 129 MB | 266 MB |

WebKit excludes the inspector and shared symbols. WebView2 excludes its installer and shares large files with matching Edge versions. WebKitGTK excludes development files and translations.

react-native-windows requires the [Windows App SDK 1.8 runtime](https://learn.microsoft.com/en-us/windows/apps/windows-app-sdk/downloads-archive) (107 MB download). Bundling it saved 3 to 8 ms at startup with similar memory use.

### Frames on the screen

Each cell gives displayed frames per second for views, text, scroll and layers, in that order, over seconds 2 to 8. On macOS, only react-native-gpu-desktop averaged at least 117 fps in every scene.

| Host | macOS (120 Hz) | Windows (64 Hz) |
|---|---:|---:|
| electron | 97 / 112 / 120 / 21 | 42 / 33 / 41 / 29 |
| tauri | 60 / 60 / 60 / 60 | 39 / 40 / 40 / 27 |
| electrobun | 60 / 60 / 60 / 60 | 36 / 36 / 34 / 27 |
| react-native-macos | 60 / 31 / 42 / 120 | – |
| react-native-windows | – | 15 / 36 / 31 / 10 |
| react-native-gpui | 45 / 43 / 23 / 43 | 29 / 29 / 13 / 18 |
| react-native-gpu-desktop | 119 / 117 / 120 / 119 | 42 / 31 / 41 / 20 |

Counting adds overhead, so [screen measurements](../bench/results/2026-12-28-screen-frames.json) ran separately from `bench/run.sh` on 28 December 2026.

- On macOS, [screen_frames.swift](../bench/screen_frames.swift) discarded duplicate window images. Medians cover three launches, except for one missing layers sample for this host.
- On Windows, PresentMon counted compositor presentations. Load varied across two launches per host. Electron and Tauri text rates each differed by a third between launches. react-native-windows ran three times later under lighter load. Its list setup took over 2 seconds, overlapping the scroll sample and sometimes outlasting the scene under load.
- On Linux, other programs occupied about 10 of 16 threads during capture. These counts of distinct sway frames illustrate missed updates but cannot rank hosts.

| Host, on the busy Linux machine | On the screen | Callbacks |
|---|---:|---:|
| electron | 58 / 61 / 61 / 47 | 61 / 61 / 61 / 47 |
| tauri | 57 / 59 / 59 / 46 | 60 / 60 / 60 / 46 |
| electrobun | 60 / 58 / 56 / 46 | 60 / 59 / 59 / 46 |
| react-native-linux | 49 / 56 / 18 / 30 | 61 / 60 / 19 / 30 |
| react-native-gpui | 20 / 25 / 8 / 24 | 46 / 59 / 59 / 61 |
| react-native-gpu-desktop | 49 / 61 / 61 / 61 | 57 / 61 / 61 / 61 |

## How to run

Follow [development](development.md) to set up the repository with `dev/setup.sh` or its platform equivalent. Install Python 3.10 or later as `python3`, Node, Rust and rustup for the pinned GPUI toolchains.

- macOS requires Apple Silicon, Xcode with Metal and CocoaPods.
- Windows requires Visual Studio or its Build Tools with C++ desktop tools, Windows SDK 10.0.26100, `bash` on the path (Git for Windows) and Windows App SDK runtime 1.8.
- Linux requires Clang, CMake, WebKitGTK 4.1 development files and the libraries listed by react-native-linux's `scripts/doctor`.

```sh
bench/run.sh --build-only   # build everything, and check that each app starts
bench/run.sh --skip-build   # measure it, on an idle machine
```

`bench/run.sh` does both steps. It builds into `bench/build/`, discards one warm-up per pair and alternates hosts for five measured launches per app. Use `--hosts react-native-gpu-desktop,tauri` and `--apps dashboard` to select a subset or `--runs N` to change the count.

The runner reports build and startup failures and continues with other apps. It records retries in `failed_launches` and omits an app after three failures. Runs append launches and medians to `bench/results/<date>-<model>.json` and write tables to `<date>-<model>.md`.

## What each column means

[measure.py](../bench/measure.py) reports medians unless noted. CPU percentages cover the process tree relative to one core. For disk and memory, 1 MB is 2²⁰ bytes.

| Column | What it is |
| --- | --- |
| On disk | One bundle measured with `du` or, on Windows, the sum of file sizes. |
| Startup | Time from process spawn to `bench-ready`, emitted two animation frames after React mounts. |
| Memory | Process-tree memory 5 s after readiness. macOS uses `phys_footprint`, Linux uses proportional set size plus GPU buffers (shared buffers counted once), and Windows uses private bytes. |
| Frames/s | The dashboard's `bench-paused frames=N` count divided by 30 seconds, or `n/a` if missing. |
| CPU animating | CPU usage from 5 to 25 s after the dashboard's first frame. |
| CPU per 100 frames | CPU animating divided by frames/s and multiplied by 100. |
| Instructions per frame | Process-tree instructions during animation sampling divided by frames drawn. |
| On performance cores | The share of sampled CPU time spent on performance cores. |
| CPU power animating | Average process-tree CPU power during sampling, excluding GPU power. |
| CPU static | CPU usage from 35 to 55 s after the dashboard's first frame. |
| Wakeups/s static | Idle and interrupt wakeups per second during static sampling. |
| Processes | Peak process count during animation sampling across launches. |

Templates use seconds 5 to 15 after readiness for memory and static measurements. Stress samples seconds 2 to 8 per scene, reports the highest scene memory and measures static CPU over seconds 45 to 55.

| Column | What it is |
| --- | --- |
| Callbacks/s | App updates per second. |
| Slowest 1% | The 99th percentile of intervals between callbacks. Long gaps indicate stutter. |
| CPU | Average CPU usage during the scene sample. |

Frames/s and Callbacks/s show the display rate with the actual count alongside when callbacks exceed it by more than 5%. All CPU time still counts.

Only macOS reports instructions, core distribution, power and wakeups. Compare work using instructions per frame. CPU percentages, power and cycles depend on clock speed and require similar shares of performance-core time.

## Fairness

- Hosts use different React Native versions. Browser hosts substitute react-native-web and adapt the React Native template's version and link handling. The native hosts and react-native-gpui substitute safe-area support. Neither animated app uses these adaptations.
- Frame timing can explain startup gaps under about 40 ms. react-native-macos and react-native-windows use 0 ms timers for `requestAnimationFrame`, inflating callbacks and CPU work. WKWebView caps updates at 60 Hz. On macOS, react-native-gpui waits at least 1/60 s after each update. Its timer also limits Windows stress updates to 31 or 32 per second. These timers do not limit `useNativeDriver` animations.
- Release builds use each toolkit's defaults, including [optional feature removal](#where-the-cost-is-and-what-was-traded) here. This host approximates blurred shadows with soft edges.
- Launches use warm disk caches with minutes between turns. Immediate relaunches are faster, especially for Electron. App windows measure 800 × 600 inside. On Windows, Electron measures 800 × 652 with its menu and Electrobun 784 × 561.
- macOS counts newly launched WebKit helpers for Tauri and Electrobun. It excludes WindowServer compositing and memory outside app processes.
- The react-native-macos 0.83.2 benchmark includes an [app-only clipping fix](../bench/hosts/react-native-macos/macos/BenchRNMacOS-macOS/TextClipping.m). Without it AppKit redraws all 3,000 list texts while scrolling. Displayed rates without the fix were 4 fps scrolling and 60 fps for layers.

## Results by system

All systems ran react-native-gpu-desktop 0.1.0 on 27 December 2026. Each app ran alone with its window visible.

### macOS

The [Mac](../bench/results/2026-12-27-MacBookPro18-3.json) ran macOS 27.2.1 on an M1 Pro with 16 GB and a 120 Hz display, plugged in. Only react-native-macos uses the [28 December rerun](../bench/results/2026-12-28-MacBookPro18-3.json) with the clipping fix. Electron startup rose from 521 to 763 ms on the same build for unknown reasons. The tables retain the faster original run.

#### Dashboard

| Host | Group | On disk | Startup | Memory | Frames/s | CPU animating | CPU per 100 frames | Instructions per frame | On performance cores | CPU power animating | CPU static | Wakeups/s static | Processes |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| electron | browser-based | 252 MB | 528 ms | 146 MB | 120 | 58.2% | 48.5% | 5.3 M | 21% | 81 mW | 0.4% | 1 | 4 |
| tauri | browser-based | 6 MB | 608 ms | 114 MB | 60 | 36.8% | 61.4% | 7.9 M | 23% | 69 mW | 0.0% | 1 | 4 |
| electrobun | browser-based | 92 MB | 713 ms | 128 MB | 60 | 36.7% | 61.2% | 7.7 M | 22% | 66 mW | 0.3% | 69 | 5 |
| react-native-macos | native-based | 17 MB | 254 ms | 38 MB | 120 (1423 callbacks) | 107.8% | 89.8% | 102.2 M | 100% | 3882 mW | 0.0% | 0 | 1 |
| react-native-gpui | another renderer | 30 MB | 260 ms | 74 MB | 47 | 25.4% | 54.5% | 6.6 M | 6% | 32 mW | 0.0% | 0 | 1 |
| react-native-gpu-desktop | another renderer | 9 MB | 246 ms | 52 MB | 120 | 34.1% | 28.6% | 5.2 M | 43% | 106 mW | 0.0% | 0 | 1 |
| swiftui | not React | 180 KB | 241 ms | 25 MB | 119 | 27.4% | 23.0% | 2.1 M | 9% | 29 mW | 0.1% | 1 | 1 |
| gpui | not React | 6 MB | 207 ms | 52 MB | 120 | 18.9% | 15.8% | 1.4 M | 5% | 17 mW | 0.0% | 1 | 1 |

#### React Native template

| Host | Group | On disk | Startup | Memory | CPU static | Wakeups/s static | Processes |
|---|---|---:|---:|---:|---:|---:|---:|
| electron | browser-based | 253 MB | 527 ms | 110 MB | 0.1% | 2 | 4 |
| tauri | browser-based | 6 MB | 585 ms | 101 MB | 0.2% | 8 | 4 |
| electrobun | browser-based | 92 MB | 699 ms | 117 MB | 0.7% | 85 | 5 |
| react-native-macos | native-based | 17 MB | 263 ms | 34 MB | 0.0% | 0 | 1 |
| react-native-gpui | another renderer | 30 MB | 243 ms | 66 MB | 0.0% | 1 | 1 |
| react-native-gpu-desktop | another renderer | 9 MB | 227 ms | 54 MB | 0.0% | 1 | 1 |

#### Expo template

| Host | Group | On disk | Startup | Memory | CPU static | Wakeups/s static | Processes |
|---|---|---:|---:|---:|---:|---:|---:|
| electron | browser-based | 252 MB | 510 ms | 93 MB | 0.1% | 2 | 4 |
| tauri | browser-based | 6 MB | 587 ms | 76 MB | 0.2% | 7 | 4 |
| electrobun | browser-based | 92 MB | 696 ms | 90 MB | 0.7% | 84 | 5 |
| react-native-macos | native-based | 17 MB | 250 ms | 27 MB | 0.0% | 0 | 1 |
| react-native-gpui | another renderer | 30 MB | 241 ms | 49 MB | 0.0% | 1 | 1 |
| react-native-gpu-desktop | another renderer | 9 MB | 218 ms | 47 MB | 0.0% | 1 | 1 |

#### Stress

| Host | Group | views: callbacks/s | views: slowest 1% | views: CPU | text: callbacks/s | text: slowest 1% | text: CPU | scroll: callbacks/s | scroll: slowest 1% | scroll: CPU | layers: callbacks/s | layers: slowest 1% | layers: CPU | Memory | CPU static |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| electron | browser-based | 120 | 10 ms | 76% | 120 | 10 ms | 76% | 120 | 10 ms | 42% | 21 | 52 ms | 93% | 528 MB | 0.6% |
| tauri | browser-based | 60 | 19 ms | 50% | 60 | 19 ms | 54% | 60 | 18 ms | 41% | 60 | 23 ms | 172% | 311 MB | 0.1% |
| electrobun | browser-based | 60 | 19 ms | 50% | 60 | 19 ms | 55% | 60 | 18 ms | 41% | 60 | 23 ms | 172% | 337 MB | 0.4% |
| react-native-macos | native-based | 93 | 13 ms | 115% | 120 (131 callbacks) | 10 ms | 200% | 120 (224 callbacks) | 6 ms | 198% | 120 (397 callbacks) | 4 ms | 118% | 189 MB | 0.0% |
| react-native-gpui | another renderer | 42 | 24 ms | 55% | 43 | 24 ms | 82% | 42 | 24 ms | 116% | 42 | 24 ms | 55% | 863 MB | 0.0% |
| react-native-gpu-desktop | another renderer | 120 | 9 ms | 91% | 120 | 9 ms | 76% | 120 | 9 ms | 48% | 120 | 9 ms | 50% | 203 MB | 0.0% |

| Host | Group | views: instructions per frame | views: CPU power | text: instructions per frame | text: CPU power | scroll: instructions per frame | scroll: CPU power | layers: instructions per frame | layers: CPU power |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| electron | browser-based | 59 M | 1.5 W | 53 M | 1.4 W | 19 M | 0.5 W | 344 M | 2.1 W |
| tauri | browser-based | 66 M | 0.7 W | 72 M | 0.9 W | 60 M | 0.7 W | 191 M | 4.0 W |
| electrobun | browser-based | 66 M | 0.7 W | 73 M | 1.0 W | 59 M | 0.7 W | 192 M | 4.0 W |
| react-native-macos | native-based | 153 M | 4.0 W | 159 M | 6.0 W | 165 M | 6.0 W | 110 M | 3.9 W |
| react-native-gpui | another renderer | 132 M | 1.6 W | 208 M | 2.6 W | 246 M | 3.5 W | 66 M | 0.7 W |
| react-native-gpu-desktop | another renderer | 94 M | 3.3 W | 68 M | 2.6 W | 32 M | 0.8 W | 23 M | 0.6 W |

Chromium repainted blurred shadows every frame. In a Chrome copy, removing shadows or rounded corners or adding `will-change: transform` raised layers from 21 to 60 fps.

### Linux

The [Linux machine](../bench/results/2026-12-27-linux-x86_64.json) used a Ryzen 7 8845HS, integrated Radeon 780M, 28 GB and a virtual 60 Hz display. It was quiet during standard measurements. [Individual launches](../bench/results/2026-12-27-linux-x86_64-load.md) occasionally took 1 to 3 seconds for Electron, Electrobun and react-native-linux.

Both GPUI hosts rendered bold text at regular weight because a fallback font was missing. Electron kept its menu bar.

#### Dashboard

| Host | Group | On disk | Startup | Memory | Frames/s | CPU animating | CPU per 100 frames | CPU static | Processes |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| electron | browser-based | 274 MB | 241 ms | 328 MB | 61 | 12.4% | 20.7% | 0.1% | 7 |
| tauri | browser-based | 7 MB | 241 ms | 346 MB | 60 | 13.9% | 23.2% | 0.1% | 3 |
| electrobun | browser-based | 138 MB | 317 ms | 371 MB | 61 | 14.9% | 24.8% | 0.6% | 4 |
| react-native-linux | another renderer | 54 MB | 184 ms | 115 MB | 61 | 11.4% | 19.1% | 0.5% | 1 |
| react-native-gpui | another renderer | 58 MB | 87 ms | 128 MB | 61 | 9.1% | 15.1% | 0.0% | 1 |
| react-native-gpu-desktop | another renderer | 15 MB | 47 ms | 85 MB | 61 | 7.5% | 12.6% | 0.0% | 1 |
| gpui | not React | 21 MB | 88 ms | 125 MB | 29 | 2.2% | 7.9% | 0.0% | 1 |

The `gpui` reference ran at half refresh throughout, limiting CPU comparisons. react-native-linux ships minified JavaScript instead of Hermes bytecode, affecting startup.

#### React Native template

| Host | Group | On disk | Startup | Memory | CPU static | Processes |
|---|---|---:|---:|---:|---:|---:|
| electron | browser-based | 275 MB | 236 ms | 365 MB | 0.0% | 7 |
| tauri | browser-based | 7 MB | 266 ms | 372 MB | 0.1% | 3 |
| electrobun | browser-based | 138 MB | 328 ms | 395 MB | 0.9% | 4 |
| react-native-linux | another renderer | 54 MB | 225 ms | 135 MB | 0.5% | 1 |
| react-native-gpui | another renderer | 58 MB | 77 ms | 126 MB | 0.0% | 1 |
| react-native-gpu-desktop | another renderer | 15 MB | 72 ms | 83 MB | 0.0% | 1 |

#### Expo template

| Host | Group | On disk | Startup | Memory | CPU static | Processes |
|---|---|---:|---:|---:|---:|---:|
| electron | browser-based | 274 MB | 235 ms | 307 MB | 0.0% | 7 |
| tauri | browser-based | 7 MB | 236 ms | 315 MB | 0.1% | 3 |
| electrobun | browser-based | 138 MB | 307 ms | 339 MB | 0.8% | 4 |
| react-native-linux | another renderer | 54 MB | 163 ms | 108 MB | 0.5% | 1 |
| react-native-gpui | another renderer | 58 MB | 87 ms | 122 MB | 0.0% | 1 |
| react-native-gpu-desktop | another renderer | 15 MB | 47 ms | 80 MB | 0.0% | 1 |

#### Stress

| Host | Group | views: callbacks/s | views: slowest 1% | views: CPU | text: callbacks/s | text: slowest 1% | text: CPU | scroll: callbacks/s | scroll: slowest 1% | scroll: CPU | layers: callbacks/s | layers: slowest 1% | layers: CPU | Memory | CPU static |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| electron | browser-based | 62 | 17 ms | 46% | 62 | 17 ms | 39% | 61 | 17 ms | 18% | 62 | 16 ms | 116% | 1075 MB | 0.1% |
| tauri | browser-based | 60 | 18 ms | 61% | 60 | 19 ms | 54% | 60 | 18 ms | 44% | 60 | 19 ms | 122% | 549 MB | 0.1% |
| electrobun | browser-based | 60 | 18 ms | 59% | 60 | 19 ms | 55% | 60 | 18 ms | 47% | 60 | 18 ms | 123% | 599 MB | 0.8% |
| react-native-linux | another renderer | 61 | 17 ms | 80% | 62 | 17 ms | 85% | 36 | 40 ms | 132% | 62 | 16 ms | 73% | 310 MB | 0.5% |
| react-native-gpui | another renderer | 62 | 17 ms | 73% | 62 | 17 ms | 68% | 62 | 16 ms | 123% | 62 | 17 ms | 28% | 411 MB | 0.0% |
| react-native-gpu-desktop | another renderer | 62 | 16 ms | 59% | 62 | 16 ms | 54% | 62 | 17 ms | 25% | 61 | 17 ms | 18% | 188 MB | 0.0% |

### Windows

The [Windows 11 VM](../bench/results/2026-12-27-windows-amd64.json) had four virtual Ryzen 7 8845HS processors, 6 GB and a 64 Hz display. Only react-native-windows uses the [28 December run](../bench/results/2026-12-28-windows-amd64.json) with the shared SDK. [Tauri launches](../bench/results/2026-12-27-windows-amd64-load.md) ranged from 0.4 to 5.7 seconds.

#### Dashboard

| Host | Group | On disk | Startup | Memory | Frames/s | CPU animating | CPU per 100 frames | CPU static | Processes |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| electron | browser-based | 358 MB | 304 ms | 98 MB | 64 | 11.1% | 17.4% | 0.1% | 4 |
| tauri | browser-based | 8 MB | 3840 ms | 104 MB | 64 | 11.8% | 18.4% | 0.1% | 7 |
| electrobun | browser-based | 120 MB | 468 ms | 279 MB | 64 | 12.2% | 19.0% | 0.7% | 9 |
| react-native-windows | native-based | 51 MB | 102 ms | 63 MB | 64 (2240 callbacks) | 126.6% | 197.8% | 0.0% | 1 |
| react-native-gpui | another renderer | 36 MB | 138 ms | 46 MB | 32 | 181.2% | 568.1% | 0.0% | 1 |
| react-native-gpu-desktop | another renderer | 11 MB | 151 ms | 53 MB | 62 | 72.1% | 116.3% | 0.0% | 1 |
| gpui | not React | 10 MB | 60 ms | 22 MB | 61 | 15.3% | 25.1% | 0.7% | 1 |

All three browser hosts had unexplained launches of 2 to 6 seconds. Their fastest dashboard launches took 231 ms for Electron, 399 ms for Tauri and 449 ms for Electrobun.

Browser hosts redraw only changed regions. This host redraws the whole window, making its box shader expensive in software.

#### React Native template

| Host | Group | On disk | Startup | Memory | CPU static | Processes |
|---|---|---:|---:|---:|---:|---:|
| electron | browser-based | 358 MB | 270 ms | 95 MB | 0.2% | 4 |
| tauri | browser-based | 8 MB | 428 ms | 103 MB | 0.2% | 7 |
| electrobun | browser-based | 120 MB | 484 ms | 276 MB | 1.0% | 9 |
| react-native-windows | native-based | 51 MB | 119 ms | 54 MB | 0.0% | 1 |
| react-native-gpui | another renderer | 36 MB | 127 ms | 55 MB | 0.0% | 1 |
| react-native-gpu-desktop | another renderer | 11 MB | 164 ms | 57 MB | 0.0% | 1 |

#### Expo template

| Host | Group | On disk | Startup | Memory | CPU static | Processes |
|---|---|---:|---:|---:|---:|---:|
| electron | browser-based | 358 MB | 227 ms | 87 MB | 0.2% | 4 |
| tauri | browser-based | 8 MB | 875 ms | 94 MB | 0.2% | 7 |
| electrobun | browser-based | 120 MB | 1506 ms | 267 MB | 0.8% | 9 |
| react-native-windows | native-based | 51 MB | 97 ms | 36 MB | 0.0% | 1 |
| react-native-gpui | another renderer | 36 MB | 130 ms | 39 MB | 0.0% | 1 |
| react-native-gpu-desktop | another renderer | 11 MB | 140 ms | 48 MB | 0.0% | 1 |

#### Stress

| Host | Group | views: callbacks/s | views: slowest 1% | views: CPU | text: callbacks/s | text: slowest 1% | text: CPU | scroll: callbacks/s | scroll: slowest 1% | scroll: CPU | layers: callbacks/s | layers: slowest 1% | layers: CPU | Memory | CPU static |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| electron | browser-based | 64 | 16 ms | 64% | 64 | 16 ms | 47% | 64 | 16 ms | 25% | 33 | 47 ms | 205% | 197 MB | 0.2% |
| tauri | browser-based | 64 | 16 ms | 66% | 64 | 16 ms | 54% | 64 | 16 ms | 26% | 32 | 47 ms | 205% | 199 MB | 0.2% |
| electrobun | browser-based | 64 | 16 ms | 66% | 64 | 16 ms | 55% | 64 | 16 ms | 25% | 33 | 47 ms | 206% | 366 MB | 0.7% |
| react-native-windows | native-based | 67 | 21 ms | 210% | 64 (78 callbacks) | 23 ms | 177% | 64 (680 callbacks) | 6 ms | 144% | 64 (427 callbacks) | 5 ms | 207% | 460 MB | 0.0% |
| react-native-gpui | another renderer | 32 | 36 ms | 204% | 32 | 39 ms | 220% | 31 | 47 ms | 196% | 32 | 42 ms | 354% | 248 MB | 0.0% |
| react-native-gpu-desktop | another renderer | 64 | 29 ms | 170% | 36 | 47 ms | 229% | 62 | 31 ms | 197% | 21 | 63 ms | 322% | 198 MB | 0.0% |

Translucent layers require repeated blending across most of the window. Missing two refreshes leaves this host waiting for the third, limiting updates to 21 per second.

## Where the cost is, and what was traded

**Animation.** React and the Hermes interpreter take about 60% of CPU time per dashboard frame on macOS. V8 and JavaScriptCore compile JavaScript, while Hermes trades more work per frame for faster startup and lower memory use. `Animated` with `useNativeDriver` avoids per-frame JavaScript.

**Size.** These apps omit networking, `Intl`, SVG, SQLite, the keychain and the JavaScript compiler. Enabling [all optional features](configuration.md#desktop-in-an-apps-packagejson) grows the macOS dashboard from 9.4 to 17 MB.

**Memory and latency.** At 800 × 600 on Retina, each screen buffer takes 7.3 MB. This host uses two from the second frame onward, explaining most of the gap with react-native-macos. Larger windows need more memory. Preparing the next frame while the GPU draws can sustain throughput at the cost of one frame of latency.
