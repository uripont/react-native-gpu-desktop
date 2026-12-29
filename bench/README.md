# Benchmark

The same four React apps on every way to bring React to the desktop, and the runner that measures them. The method and the fairness rules are in [docs/benchmarks.md](../docs/benchmarks.md).

What is here:

- `WORKLOAD.md`: the four apps, the lines they write, and what a host has to provide.
- `apps/`: the apps (`react-native-template`, `expo-template`, `dashboard`, `stress`). They belong to the benchmark only: the npm package does not contain them.
- `hosts/`: a folder for each host, with a `build.sh <app> <out>`.
- `web/`: the web build of the apps, for the browser-based hosts.
- `run.sh` and `run.py`: build every app on every host, and measure each one.
- `compare.py`: prints one table per metric, with the results of every system side by side.
- `measure.py`: launches one packaged app and samples it. `system_*.py` hold what differs between macOS, Linux and Windows.
- `screen_frames.swift`: counts the frames of an app that reach the screen, on macOS.
- `results/`: the output of `run.sh`, as `<date>-<model>.json` and `.md`, and the frames counted on the screen.

Run the whole comparison, on an otherwise idle machine:

```sh
bench/run.sh
```

Check first that everything builds and starts, which needs no idle machine:

```sh
bench/run.sh --build-only
```

Other options: `--hosts react-native-gpu-desktop,electron`, `--apps dashboard`, `--runs N`, `--skip-build`.

`measure.py` measures any packaged app that writes a line when it is ready:

```sh
python3 bench/measure.py [flags] path/to/App.app [app args...]
```

- `--window NAME=START:END`: sample from START to END seconds after the ready line. Repeatable. Default: `animating=5:25 static=35:55`.
- `--marker REGEX`: the ready line to wait for. Default: `bench-ready`.
- `--timeout SECONDS`: how long to wait for it. Default 30. `run.sh` uses 60.
- `--log PATH`: keep the app's output.
- `--foreground`: activate the app before sampling (macOS). `run.sh` always does this.

It also works on the sample app (`dev/build-desktop-macos.sh`, then `dist/macos/RNGpuDesktop.app`), with `--marker first-frame-ready`. That app opens on the GPU viewport tab, so its numbers are not comparable with those in [docs/benchmarks.md](../docs/benchmarks.md).
