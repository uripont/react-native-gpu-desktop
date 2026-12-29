#!/usr/bin/env python3
"""Build every app on every host, measure each pair the same way, write the results.

    bench/run.sh                             everything this system can run
    bench/run.sh --build-only                build, and check that each app starts
    bench/run.sh --skip-build                reuse bench/build
    bench/run.sh --hosts react-native-gpu-desktop,tauri --apps dashboard --runs 3

Results go to bench/results/<date>-<machine>.json and .md. Medians are reported
per metric over the measured launches; the warm-up launch is discarded so every
app is measured with a warm disk cache. The hosts of an app launch in turns.
"""

import argparse
import datetime
import json
import platform
import re
import shutil
import statistics
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import measure  # noqa: E402

APPS = {
    "dashboard": "the dashboard of WORKLOAD.md: animates for 30 s, then rests",
    "react-native-template": "the React Native CLI's starter app",
    "expo-template": "Expo's blank starter app",
    "stress": "the scenes of WORKLOAD.md: views, text, scrolling and layers, each pushed for 10 s",
}
# name (a folder under bench/hosts), group, systems it runs on, one-line description
BROWSER, NATIVE, RENDERER, REFERENCE = "browser-based", "native-based", "another renderer", "not React"
ANYWHERE = ("macos", "windows", "linux")
HOSTS = [
    ("electron", BROWSER, ANYWHERE, "react-native-web in Electron (Chromium)"),
    ("tauri", BROWSER, ANYWHERE, "react-native-web in Tauri (the system's webview)"),
    ("electrobun", BROWSER, ANYWHERE, "react-native-web in Electrobun (the system's webview)"),
    ("react-native-macos", NATIVE, ("macos",), "Microsoft's react-native-macos (AppKit views)"),
    ("react-native-windows", NATIVE, ("windows",), "Microsoft's react-native-windows (Windows composition)"),
    ("react-native-linux", RENDERER, ("linux",), "react-native-linux (Skia on Vulkan)"),
    ("react-native-gpui", RENDERER, ANYWHERE, "react-native-gpui (GPUI)"),
    ("react-native-gpu-desktop", RENDERER, ANYWHERE, "this repository's host (wgpu)"),
    ("swiftui", REFERENCE, ("macos",), "the dashboard written in SwiftUI"),
    ("gpui", REFERENCE, ANYWHERE, "the dashboard written in Rust with GPUI"),
]
SYSTEM = {"darwin": "macos", "win32": "windows"}.get(sys.platform, "linux")
# Seconds after the ready line. The templates never move, so one window is enough.
SCENES = ["views", "text", "scroll", "layers"]
WINDOWS = {
    "dashboard": [("animating", 5.0, 25.0), ("static", 35.0, 55.0)],
    # Each scene lasts 10 s. Then nothing moves.
    "stress": [(name, i * 10 + 2.0, i * 10 + 8.0) for i, name in enumerate(SCENES)] + [("static", 45.0, 55.0)],
}
TEMPLATE_WINDOWS = [("static", 5.0, 15.0)]
MARKER = re.compile(rb"(?m)bench-ready\r?$")
METRICS = ["footprint_bytes", "process_bytes", "gpu_bytes", "cpu_percent_of_one_core", "cycles_per_sec", "instructions_per_sec",
           "cpu_milliwatts", "performance_core_percent", "wakeups_per_sec"]


def machine():
    info = {"system": SYSTEM, "release": platform.platform(), "chip": platform.processor(), "model": platform.node()}
    if SYSTEM == "macos":
        def sysctl(key):
            return subprocess.check_output(["sysctl", "-n", key], text=True).strip()

        info |= {"release": f"macOS {platform.mac_ver()[0]}", "model": sysctl("hw.model"),
                 "chip": sysctl("machdep.cpu.brand_string"),
                 "memory_gb": round(int(sysctl("hw.memsize")) / 2**30),
                 "display_hz": int(subprocess.check_output(
                     ["/usr/bin/osascript", "-l", "JavaScript", "-e",
                      "ObjC.import('AppKit'); $.NSScreen.mainScreen.maximumFramesPerSecond"], text=True))}
    elif SYSTEM == "linux":
        fields = dict(line.split(":", 1) for line in Path("/proc/meminfo").read_text().splitlines())
        info["memory_gb"] = round(int(fields["MemTotal"].split()[0]) / 2**20)
        names = [line for line in Path("/proc/cpuinfo").read_text().splitlines() if line.startswith("model name")]
        info["chip"] = names[0].split(":", 1)[1].strip() if names else platform.machine()
        info["model"] = f"linux-{platform.machine()}"  # never the computer's own name
        hz = measure.system.refresh_rate()
        if hz:
            info["display_hz"] = hz
    else:
        info["model"] = f"windows-{platform.machine().lower()}"
        hz = windows_refresh_rate()
        if hz:
            info["display_hz"] = hz
    return info


def windows_refresh_rate():
    """The primary display's rate, or None where Windows does not say (no desktop)."""
    import ctypes
    from ctypes import wintypes

    user, gdi = ctypes.WinDLL("user32"), ctypes.WinDLL("gdi32")
    user.GetDC.argtypes, user.GetDC.restype = [wintypes.HWND], wintypes.HDC
    user.ReleaseDC.argtypes = [wintypes.HWND, wintypes.HDC]
    gdi.GetDeviceCaps.argtypes = [wintypes.HDC, ctypes.c_int]
    screen = user.GetDC(None)
    hz = gdi.GetDeviceCaps(screen, 116)  # VREFRESH; 0 and 1 mean "the hardware's default"
    user.ReleaseDC(None, screen)
    return hz if hz > 1 else None


def packaged(build, host, app):
    return build / (f"{host}-{app}.app" if SYSTEM == "macos" else f"{host}-{app}")


def bash():
    if SYSTEM == "windows":  # `bash` alone can be WSL's
        git = Path(r"C:\Program Files\Git\bin\bash.exe")
        return str(git) if git.exists() else "bash"
    return shutil.which("bash") or "bash"


def median_of(runs):
    out = {"bytes_on_disk": runs[0]["bytes_on_disk"],
           "startup_ms": round(statistics.median(r["startup_ms"] for r in runs), 1)}
    fps = [r["fps_while_running"] for r in runs if "fps_while_running" in r]
    if fps:
        out["fps_while_running"] = round(statistics.median(fps), 1)
    for name in ("animating", *SCENES, "static"):
        if name in runs[0]:
            # Linux and Windows measure fewer things than macOS.
            out[name] = {m: round(statistics.median(r[name][m] for r in runs), 2)
                         for m in METRICS if m in runs[0][name]}
            out[name]["processes"] = max(r[name]["processes"] for r in runs)
    if "scenes" in runs[0]:
        out["scenes"] = {name: {key: round(statistics.median(r["scenes"][name][key] for r in runs), 1)
                                for key in ("fps", "p99_ms")} for name in SCENES}
    return out


def mb(n):
    return f"{n / 2**20:.0f} MB" if n >= 2**20 else f"{n / 2**10:.0f} KB"


def cell(value, form="{}"):
    return "n/a" if value is None else form.format(value)


def shown(fps, hz):
    """Frames that can have reached the display. React Native's own requestAnimationFrame is a timer of 0 ms."""
    return min(fps, hz) if fps and hz else fps


def rate(fps, hz):
    if fps is None:
        return "n/a"
    # 5% more than the display's rate is only the timing of the count.
    return f"{fps:.0f}" if shown(fps, hz) * 1.05 >= fps else f"{hz} ({fps:.0f} callbacks)"


def stress_table(results, hz):
    groups = {name: group for name, group, _, _ in HOSTS}
    text = scenes_table(results, hz, groups)
    # What CPU percentages cannot say, where the system counts it.
    if any(r[name].get("instructions_per_sec") for r in results.values() for name in SCENES):
        text += "\n\n" + work_table(results, hz, groups)
    return text


def work_table(results, hz, groups):
    head = ["Host", "Group", *(f"{name}: {what}" for name in SCENES for what in ("instructions per frame", "CPU power"))]
    rows = ["| " + " | ".join(head) + " |", "|---|---|" + "---:|" * (len(head) - 2)]
    for host, r in results.items():
        cells = [host, groups[host]]
        for name in SCENES:
            frames = shown(r["scenes"][name]["fps"], hz)
            cells += [f"{r[name]['instructions_per_sec'] / frames / 1e6:.0f} M", f"{r[name]['cpu_milliwatts'] / 1000:.1f} W"]
        rows.append("| " + " | ".join(cells) + " |")
    return "\n".join(rows)


def scenes_table(results, hz, groups):
    head = ["Host", "Group", *(f"{name}: {what}" for name in SCENES for what in ("frames/s", "slowest 1%", "CPU")),
            "Memory", "CPU static"]
    rows = ["| " + " | ".join(head) + " |", "|---|---|" + "---:|" * (len(head) - 2)]
    for host, r in results.items():
        cells = [host, groups[host]]
        for name in SCENES:
            scene = r["scenes"][name]
            cells += [rate(scene["fps"], hz), f"{scene['p99_ms']:.0f} ms", f"{r[name]['cpu_percent_of_one_core']:.0f}%"]
        cells += [mb(max(r[name]["footprint_bytes"] for name in SCENES)), f"{r['static']['cpu_percent_of_one_core']:.1f}%"]
        rows.append("| " + " | ".join(cells) + " |")
    return "\n".join(rows)


def table(app, results, hz):
    if app == "stress":
        return stress_table(results, hz)
    animated = app == "dashboard"
    columns = ["Host", "Group", "On disk", "Startup", "Memory"]
    if animated:
        columns += ["Frames/s", "CPU animating", "CPU per 100 frames", "Instructions per frame",
                    "On performance cores", "CPU power animating"]
    columns += ["CPU static", "Wakeups/s static", "Processes"]
    rows = ["| " + " | ".join(columns) + " |", "|---|---|" + "---:|" * (len(columns) - 2)]
    groups = {name: group for name, group, _, _ in HOSTS}
    for host, r in results.items():
        busy, rest = r.get("animating", r["static"]), r["static"]
        cells = [host, groups[host], mb(r["bytes_on_disk"]), f"{r['startup_ms']:.0f} ms", mb(busy["footprint_bytes"])]
        if animated:
            fps = shown(r.get("fps_while_running"), hz)
            cpu, instructions = busy["cpu_percent_of_one_core"], busy.get("instructions_per_sec")
            cells += [rate(r.get("fps_while_running"), hz), f"{cpu:.1f}%", cell(cpu / fps * 100 if fps else None, "{:.1f}%"),
                      cell(instructions / fps / 1e6 if fps and instructions else None, "{:.1f} M"),
                      cell(busy.get("performance_core_percent"), "{:.0f}%"), cell(busy.get("cpu_milliwatts"), "{:.0f} mW")]
        cells += [f"{rest['cpu_percent_of_one_core']:.1f}%", cell(rest.get("wakeups_per_sec"), "{:.0f}"),
                  str(busy["processes"])]
        rows.append("| " + " | ".join(cells) + " |")
    return "\n".join(rows)


def names(text, known, parser):
    chosen = text.split(",") if text else list(known)
    if unknown := [name for name in chosen if name not in known]:
        parser.error(f"unknown on {SYSTEM}: {', '.join(unknown)}. There is {', '.join(known)}.")
    return chosen


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--runs", type=int, default=5)
    here = [host[0] for host in HOSTS if SYSTEM in host[2]]
    parser.add_argument("--hosts", help="comma-separated: " + ",".join(here))
    parser.add_argument("--apps", help="comma-separated: " + ",".join(APPS))
    parser.add_argument("--build-only", action="store_true", help="build, start each app once, measure nothing")
    parser.add_argument("--skip-build", action="store_true")
    args = parser.parse_args()
    hosts, apps = names(args.hosts, here, parser), names(args.apps, APPS, parser)
    references = {host[0] for host in HOSTS if host[1] == REFERENCE}
    pairs = [(app, host) for app in apps for host in hosts if app == "dashboard" or host not in references]
    build = HERE / "build"

    # A host that does not build, or an app that does not start, is reported
    # at the end, and the others are still measured.
    problems = []
    if not args.skip_build:
        for app, host in sorted(pairs, key=lambda pair: here.index(pair[1])):
            print(f"== build {host} {app}", flush=True)
            script = HERE / "hosts" / host / "build.sh"
            if subprocess.run([bash(), script.as_posix(), app, build.as_posix()]).returncode != 0:
                problems.append(f"{host} {app}: did not build")
    pairs = [pair for pair in pairs if f"{pair[1]} {pair[0]}: did not build" not in problems]
    for app, host in list(pairs):
        if not packaged(build, host, app).exists():
            problems.append(f"{host} {app}: {packaged(build, host, app)} is missing")
            pairs.remove((app, host))

    if SYSTEM == "linux":
        measure.system.float_windows()
    if args.build_only:
        for app, host in pairs:
            try:
                measure.measure(packaged(build, host, app), MARKER, [], timeout=60, app_args=[],
                                foreground=True)  # a webview draws nothing while covered
                print(f"   {host} {app}: starts", flush=True)
            except RuntimeError as error:
                problems.append(f"{host} {app}: did not start: {str(error)[-300:]}")
    else:
        measure_all(pairs, build, args.runs, problems)
    if problems:
        sys.exit("Problems:\n  " + "\n  ".join(problems))


def measure_all(pairs, build, wanted, problems):
    info = machine()
    stamp = datetime.date.today().isoformat()
    out = HERE / "results"
    out.mkdir(exist_ok=True)
    base = out / f"{stamp}-{info['model'].replace(',', '-')}"
    # Results from an earlier run today on this machine are kept, so a run
    # with --hosts or --apps adds to them or replaces some.
    previous = json.loads(base.with_suffix(".json").read_text()) if base.with_suffix(".json").exists() else {}
    results = previous.get("results", {}) if "apps" in previous else {}

    for app in dict.fromkeys(app for app, _ in pairs):
        windows = WINDOWS.get(app, TEMPLATE_WINDOWS)
        hosts = [host for other, host in pairs if other == app]
        print(f"== measure {app} on {', '.join(hosts)}: warm-up + {wanted} rounds, "
              f"~{windows[-1][2] + 5:.0f} s a launch", flush=True)
        for host in hosts:
            attempt(packaged(build, host, app), windows, f"{host} warm-up")
        # The hosts take turns, so that what else the computer does in the
        # meantime falls on all of them.
        runs, retries = {host: [] for host in hosts}, dict.fromkeys(hosts, 0)
        while turn := [host for host in hosts if len(runs[host]) < wanted and retries[host] <= 2]:
            for host in turn:
                result = attempt(packaged(build, host, app), windows, f"{host} run {len(runs[host]) + 1}")
                if result is None:
                    retries[host] += 1
                    continue
                if app == "stress" and set(result.get("scenes", {})) != set(SCENES):
                    retries[host] += 1
                    print(f"   {host} reported only {list(result.get('scenes', {}))}, retrying", flush=True)
                    continue
                runs[host].append(result)
                print(f"   {host} run {len(runs[host])}: startup {result['startup_ms']} ms, "
                      f"{result.get('fps_while_running', 'n/a')} frames/s, "
                      f"cpu {' / '.join(str(result[w[0]]['cpu_percent_of_one_core']) + '%' for w in windows)}", flush=True)
        for host in hosts:
            if len(runs[host]) < wanted:
                problems.append(f"{host} {app}: three launches failed; not reported")
                continue
            results.setdefault(app, {})[host] = median_of(runs[host]) | {
                "failed_launches": retries[host], "in_turns": True, "runs": runs[host]}
        write(base, stamp, info, wanted, results)


def attempt(app, windows, label):
    try:
        return measure.measure(app, MARKER, windows, timeout=60, app_args=[], foreground=True)
    except RuntimeError as error:
        print(f"   {label} failed, retrying: {str(error)[-300:]}", flush=True)
        return None
    finally:
        time.sleep(3)  # let the previous launch's helper processes exit


def write(base, stamp, info, runs, results):
    order = [host[0] for host in HOSTS]
    results = {app: dict(sorted(results[app].items(), key=lambda item: order.index(item[0])))
               for app in APPS if app in results}
    payload = {"date": stamp, "machine": info, "runs_per_app": runs, "apps": APPS,
               "hosts": {name: {"group": group, "description": text} for name, group, _, text in HOSTS},
               "results": results}
    base.with_suffix(".json").write_text(json.dumps(payload, indent=2) + "\n")
    tables = "\n\n".join(f"## {app}\n\n{table(app, rows, info.get('display_hz'))}" for app, rows in results.items())
    base.with_suffix(".md").write_text(
        f"# Benchmark results, {stamp}\n\n{info['chip']}, {info.get('memory_gb', '?')} GB, {info['release']} "
        f"({info['model']}). Medians of {runs} launches after one warm-up. docs/benchmarks.md says "
        f"what each column measures.\n\n{info['busy'] + chr(10) * 2 if 'busy' in info else ''}{tables}\n")
    print("\n" + tables + f"\n\nwrote {base}.json and .md", flush=True)


if __name__ == "__main__":
    main()
