#!/usr/bin/env python3
"""Measure a packaged desktop app that logs a line when its first frame is up."""

import argparse
import json
import os
import re
import signal
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path


# system_macos.py, system_linux.py and system_windows.py each find an app's
# executable and processes, and read what the processes use.
if sys.platform == "darwin":
    import system_macos as system
elif sys.platform == "win32":
    import system_windows as system
else:
    import system_linux as system


# Written once by the app when it pauses itself (WORKLOAD.md).
FRAMES = re.compile(rb"bench-paused frames=(\d+)")
# Written by the stress app after each of its scenes.
SCENE = re.compile(rb"bench-scene (\w+) frames=(\d+) ms=(\d+) p99=([\d.]+)")


def sampled(before, after, elapsed):
    if before.keys() != after.keys():
        raise RuntimeError("The process tree changed during a sample window. Start the window later.")
    return system.difference(before, after, elapsed) | {
        "sample_seconds": round(elapsed, 2), "processes": len(after)}


def stop(child):
    if sys.platform == "win32":
        subprocess.run(["taskkill", "/T", "/F", "/PID", str(child.pid)], capture_output=True)
        child.wait()
        return
    try:
        os.killpg(child.pid, signal.SIGTERM)
        child.wait(timeout=5)
    except ProcessLookupError:
        child.wait()
    except subprocess.TimeoutExpired:
        os.killpg(child.pid, signal.SIGKILL)
        child.wait()


def log_so_far(log):
    # Through a second handle, so that the app's write offset never changes.
    with open(log.name, "rb") as reader:
        return reader.read()


def size_on_disk(app):
    if sys.platform == "win32":
        return sum(file.stat().st_size for file in app.rglob("*") if file.is_file())
    return int(subprocess.check_output(["du", "-sk", app]).split()[0]) * 1024


def bring_to_front(child, done):
    """Activate the app as soon as it can be, without holding up the clock."""
    while not done.is_set() and child.poll() is None and not system.activate(child.pid):
        done.wait(0.02)


def measure(app, marker, windows, timeout, app_args, log=None, foreground=False):
    """Launch the app, time the marker, then sample each (name, start, end) window.

    Window times are seconds after the marker line appeared.
    """
    binary = system.executable(app)
    samples = {}
    paused, scenes = None, []
    preexisting = system.helper_pids()
    # On Windows a helper process can hold the log a moment longer than the app lives.
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as scratch, (log or Path(scratch) / "log").open("wb") as output:
        launched = time.monotonic()
        child = subprocess.Popen([binary, *app_args], stdout=output, stderr=output,
                                 start_new_session=True)
        started = threading.Event()
        if foreground:
            threading.Thread(target=bring_to_front, args=(child, started), daemon=True).start()
        try:
            while True:
                captured = log_so_far(output)
                if marker.search(captured):
                    ready = time.monotonic()
                    startup_ms = (ready - launched) * 1_000
                    break
                if child.poll() is not None or time.monotonic() - launched >= timeout:
                    raise RuntimeError(captured[-2_000:].decode(errors="replace") or "No startup marker")
                time.sleep(0.005)

            started.set()
            if foreground and not system.activate(child.pid):
                raise RuntimeError("Unable to activate the benchmark window.")
            for name, start, end in windows:
                time.sleep(max(0.0, ready + start - time.monotonic()))
                before = system.snapshot(child.pid, preexisting)
                began = time.monotonic()
                time.sleep(max(0.0, ready + end - began))
                after = system.snapshot(child.pid, preexisting)
                samples[name] = sampled(before, after, time.monotonic() - began)
                if child.poll() is not None:
                    raise RuntimeError("The application exited during the sample.")
                if foreground and not system.in_front(child.pid):
                    raise RuntimeError("Another application came to the front during the sample.")
            captured = log_so_far(output)
            paused = FRAMES.search(captured)
            scenes = SCENE.findall(captured)
        finally:
            started.set()
            stop(child)

    result = {
        "bytes_on_disk": size_on_disk(app),
        "startup_ms": round(startup_ms, 1),
        **samples,
    }
    if paused:
        # WORKLOAD.md: the app pauses itself 30 s after its first frame.
        result["frames_while_running"] = int(paused.group(1))
        result["fps_while_running"] = round(int(paused.group(1)) / 30, 1)
    if scenes:
        result["scenes"] = {
            name.decode(): {"fps": round(int(frames) / int(ms) * 1000, 1), "p99_ms": float(p99)}
            for name, frames, ms, p99 in scenes}
    return result


def window(text):
    name, _, span = text.partition("=")
    start, _, end = span.partition(":")
    try:
        start, end = float(start), float(end)
    except ValueError:
        raise argparse.ArgumentTypeError(f"expected name=start:end, got {text!r}")
    if not name or start < 0 or end <= start:
        raise argparse.ArgumentTypeError(f"expected name=start:end with 0 <= start < end, got {text!r}")
    return name, start, end


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--marker", default=r"(?m)bench-ready\r?$")
    parser.add_argument("--window", type=window, action="append", metavar="NAME=START:END",
                        help="Sample seconds START to END after the marker (repeatable). "
                             "Default: animating=5:25 static=35:55, the WORKLOAD.md timeline.")
    parser.add_argument("--timeout", type=float, default=30)
    parser.add_argument("--log", type=Path, help="Keep the application's captured output")
    parser.add_argument("--foreground", action="store_true", help="Activate the app before the settled sample")
    parser.add_argument("app", type=Path, help="an .app, or an app folder on Linux and Windows")
    parser.add_argument("app_args", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    windows = args.window or [("animating", 5.0, 25.0), ("static", 35.0, 55.0)]
    if args.timeout <= 0:
        parser.error("Use a positive timeout.")
    try:
        result = measure(args.app.resolve(), re.compile(args.marker.encode()),
                         windows, args.timeout, args.app_args, args.log, args.foreground)
    except (OSError, RuntimeError, subprocess.SubprocessError) as error:
        parser.exit(1, f"{error}\n")
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
