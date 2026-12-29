#!/usr/bin/env python3
"""Print an overview of all apps, then one table per metric, with a row for each host and a column for each system.

    bench/compare.py                    the newest results of each system in bench/results
    bench/compare.py a.json b.json      these files

Numbers compare down a column. The systems ran on different computers, so they do
not compare across one. A host measured while its machine was busy ("busy" in the
file) shows only what that hardly affects, size and memory, unless the hosts
took turns: then the load fell on all of them, and the numbers rank them.
"""

import json
import statistics
import sys
from pathlib import Path

import run

NAMES = {"macos": "macOS", "windows": "Windows", "linux": "Linux"}


def newest():
    found = {}
    for file in sorted((run.HERE / "results").glob("*.json")):
        data = json.loads(file.read_text())
        if "apps" not in data:  # one from before the four apps, or the frames on the screen
            continue
        system = data["machine"]["system"]
        if "only" in data:  # a later run that replaces just these hosts, because their build changed
            for app, hosts in data["results"].items():
                found[system]["results"][app].update({host: hosts[host] for host in data["only"] if host in hosts})
        else:
            found[system] = data
    return found


def screen_frames():
    """{system: {host: {scene: frames per second on the screen}}}, the medians of the newest counts."""
    file = sorted((run.HERE / "results").glob("*-screen-frames.json"))[-1]
    out = {}
    for system, launches in json.loads(file.read_text())["launches"].items():
        for host in {launch["host"] for launch in launches}:
            scenes = [launch["scenes"] for launch in launches if launch["host"] == host]
            out.setdefault(system, {})[host] = {
                name: statistics.median(s[name]["screen"] for s in scenes if name in s) for name in run.SCENES}
    return out


def startup(r):
    return f"{r['startup_ms']:.0f} ms"


def busy(r):
    return r.get("animating", r["static"])


def metrics(hz):
    """(title, app, value) of each table; `hz` is the display's rate on that system."""
    return [
        ("App size (dashboard)", "dashboard", lambda r: run.mb(r["bytes_on_disk"])),
        ("Startup (dashboard)", "dashboard", startup),
        ("Memory (Expo template)", "expo-template", lambda r: run.mb(busy(r)["footprint_bytes"])),
        ("Memory (React Native template)", "react-native-template", lambda r: run.mb(busy(r)["footprint_bytes"])),
        ("Memory (dashboard)", "dashboard", lambda r: run.mb(busy(r)["footprint_bytes"])),
        ("Memory (stress)", "stress", lambda r: run.mb(max(r[name]["footprint_bytes"] for name in run.SCENES))),
        ("Frames/s (dashboard)", "dashboard", lambda r: run.rate(r.get("fps_while_running"), hz)),
        ("CPU animating (dashboard)", "dashboard", lambda r: f"{busy(r)['cpu_percent_of_one_core']:.0f}%"),
        ("Callbacks/s (stress: views / text / scroll / layers)", "stress",
         lambda r: " / ".join(f"{run.shown(r['scenes'][name]['fps'], hz):.0f}" for name in run.SCENES)),
        ("CPU (stress: views / text / scroll / layers)", "stress",
         lambda r: " / ".join(f"{r[name]['cpu_percent_of_one_core']:.0f}%" for name in run.SCENES)),
    ]


def memory(app, r):
    return max(r[name]["footprint_bytes"] for name in run.SCENES) if app == "stress" else busy(r)["footprint_bytes"]


def overview(data):
    """{metric: {system: {host: value}}} for the hosts that ran every app.

    Size, startup and memory are the geometric mean over the apps, in which each app counts the same.
    The slowest scene is counted on the screen, in launches of their own. Where that was only possible on
    a busy machine (Linux), it is the app's callbacks.
    """
    screen = screen_frames()
    out = {"Size": {}, "Startup": {}, "Memory": {}, "Slowest scene": {}}
    for name, one in data.items():
        hz = one["machine"].get("display_hz")
        for host, *_ in run.HOSTS:
            apps = {app: hosts.get(host) for app, hosts in one["results"].items()}
            if not all(apps.values()):
                continue
            shown = screen[name][host] if name in screen else {
                scene: apps["stress"]["scenes"][scene]["fps"] for scene in run.SCENES}
            mean = lambda value: statistics.geometric_mean(value(app, r) for app, r in apps.items())
            for title, value in (
                ("Size", mean(lambda _, r: r["bytes_on_disk"]) / 2**20),
                ("Startup", mean(lambda _, r: r["startup_ms"])),
                ("Memory", mean(memory) / 2**20),
                ("Slowest scene", min(run.shown(fps, hz) for fps in shown.values())),
            ):
                out[title].setdefault(name, {})[host] = value
    return out


def print_overview(data):
    values, units = overview(data), {"Size": " MB", "Startup": " ms", "Memory": " MB", "Slowest scene": " fps"}
    for titles in (("Size", "Startup"), ("Memory", "Slowest scene")):
        print("**All apps: " + " and ".join(titles).lower() + "**\n\n| Host | Group | " + " | ".join(
            f"{title}, {NAMES[name]}" for title in titles for name in data) + " |")
        print("|---|---|" + "---:|" * len(titles) * len(data))
        for host, group, _, _ in run.HOSTS:
            cells = [values[title].get(name, {}).get(host) for title in titles for name in data]
            if any(cells):
                print(f"| {host} | {group} | " + " | ".join(
                    "–" if v is None else f"{v + 1e-9:.0f}{units[title]}"
                    for v, title in zip(cells, [t for t in titles for _ in data])) + " |")
        print()


def print_screen(systems):
    screen = screen_frames()
    print("**Frames/s on the screen (stress: views / text / scroll / layers)**\n\n| Host | Group | "
          + " | ".join(NAMES[name] for name in systems) + " |")
    print("|---|---|" + "---:|" * len(systems))
    for host, group, _, _ in run.HOSTS:
        cells = [screen.get(name, {}).get(host) for name in systems]
        if any(cells):
            print(f"| {host} | {group} | " + " | ".join(
                "–" if not c else " / ".join(f"{c[scene] + 1e-9:.0f}" for scene in run.SCENES) for c in cells) + " |")
    print()


def main():
    data = ({d["machine"]["system"]: d for d in (json.loads(Path(name).read_text()) for name in sys.argv[1:])}
            or newest())
    systems = [name for name in NAMES if name in data]
    columns = {name: metrics(data[name]["machine"].get("display_hz")) for name in systems}
    print_overview({name: data[name] for name in systems})
    print_screen(systems)
    for i, (title, app, _) in enumerate(columns[systems[0]]):
        timed = not title.startswith(("App size", "Memory"))
        print(f"**{title}**\n\n| Host | Group | " + " | ".join(NAMES[name] for name in systems) + " |")
        print("|---|---|" + "---:|" * len(systems))
        for host, group, _, _ in run.HOSTS:
            results = [data[name]["results"].get(app, {}).get(host) for name in systems]
            if any(results):
                cells = ["–" if not r else "busy" if timed and "busy" in data[name]["machine"] and "in_turns" not in r else columns[name][i][2](r)
                         for name, r in zip(systems, results)]
                print(f"| {host} | {group} | " + " | ".join(cells) + " |")
        print()


if __name__ == "__main__":
    main()
